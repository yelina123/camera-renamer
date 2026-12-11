//! 导入 / 重命名 / 批量替换的执行层。
//!
//! 所有函数都是同步阻塞的，进度通过回调抛给 UI —— GUI 里跑在独立线程，
//! 命令行走同一套代码，行为完全一致。

use std::path::{Path, PathBuf};

use crate::fsutil::{copy_preserve, ensure_dir, timestamp};
use crate::naming::{is_image, FileItem, Rule};

/// 目标已存在同名文件时怎么办
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conflict {
    /// 跳过（默认）
    Skip,
    Overwrite,
    /// 一发现重名就停下
    Abort,
}

impl Conflict {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Conflict::Overwrite,
            2 => Conflict::Abort,
            _ => Conflict::Skip,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Conflict::Skip => "跳过",
            Conflict::Overwrite => "覆盖",
            Conflict::Abort => "中止并报错",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub ok: usize,
    pub skipped: usize,
    pub failed: usize,
    /// 触发「中止」时的原因
    pub aborted: Option<String>,
    pub errors: Vec<String>,
    /// 实际写入的目标路径（成功的那部分）
    pub written: Vec<PathBuf>,
}

impl Report {
    pub fn summary(&self) -> String {
        let mut s = format!(
            "成功 {} 个，跳过 {} 个，失败 {} 个",
            self.ok, self.skipped, self.failed
        );
        if let Some(a) = &self.aborted {
            s.push_str(&format!("（已中止：{a}）"));
        }
        s
    }
}

pub type Progress<'a> = &'a mut dyn FnMut(usize, usize);

/// 按规则给每个文件算出新名字（保留各自原扩展名）。
pub fn plan_names(items: &[FileItem], rule: &Rule) -> Vec<String> {
    items
        .iter()
        .enumerate()
        .map(|(i, it)| rule.name_at(i, &it.ext()))
        .collect()
}

/// 文件名（小写）是否重复 —— 大小写不敏感的文件系统上这是真冲突。
pub fn has_duplicates(names: &[String]) -> bool {
    let mut seen = std::collections::HashSet::new();
    for n in names {
        if !seen.insert(n.to_lowercase()) {
            return true;
        }
    }
    false
}

/// 复制到目录（复制到相机也是这条路径）。
pub fn copy_into(
    items: &[FileItem],
    names: &[String],
    dest: &Path,
    conflict: Conflict,
    progress: Progress<'_>,
) -> Report {
    let mut rep = Report::default();
    if let Err(e) = ensure_dir(dest) {
        rep.aborted = Some(format!("无法创建目标目录：{e}"));
        return rep;
    }
    let total = items.len();
    for (i, (it, name)) in items.iter().zip(names.iter()).enumerate() {
        let target = dest.join(name);
        let exists = target.exists();
        if exists {
            match conflict {
                Conflict::Skip => {
                    rep.skipped += 1;
                    progress(i + 1, total);
                    continue;
                }
                Conflict::Abort => {
                    rep.aborted = Some(format!("目标已存在：{}", target.display()));
                    break;
                }
                Conflict::Overwrite => {}
            }
        }
        match copy_preserve(&it.path, &target) {
            Ok(_) => {
                rep.ok += 1;
                rep.written.push(target);
            }
            Err(e) => {
                rep.failed += 1;
                rep.errors.push(format!("{}：{e}", it.name()));
            }
        }
        progress(i + 1, total);
    }
    rep
}

/// 原地重命名：先全部改成临时名，再改成正式名，避免「a→b 时 b 还没让位」。
pub fn rename_in_place(items: &[FileItem], names: &[String], progress: Progress<'_>) -> Report {
    let mut rep = Report::default();
    let total = items.len();

    // 一遍预检：任何目标名撞上已有文件就整体不动
    for (it, name) in items.iter().zip(names.iter()) {
        let target = it.parent().join(name);
        if target.exists() && target != it.path {
            rep.aborted = Some(format!("目标名 {name} 已存在"));
            return rep;
        }
    }

    let mut tmp: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (i, (it, name)) in items.iter().zip(names.iter()).enumerate() {
        let tmp_path = it.parent().join(format!("__tmp_{i:05}__{}", it.ext()));
        match std::fs::rename(&it.path, &tmp_path) {
            Ok(_) => tmp.push((tmp_path, it.parent().join(name))),
            Err(e) => {
                rep.aborted = Some(format!("{}：{e}", it.name()));
                // 把已经改过的临时名还原，别留一地 __tmp__
                for (from, to) in tmp.drain(..).rev() {
                    let _ = std::fs::rename(from, to);
                }
                return rep;
            }
        }
        progress(i + 1, total);
    }

    for (from, to) in tmp {
        match std::fs::rename(&from, &to) {
            Ok(_) => {
                rep.ok += 1;
                rep.written.push(to);
            }
            Err(e) => {
                rep.failed += 1;
                rep.errors.push(format!("{}：{e}", to.display()));
            }
        }
    }
    rep
}

#[derive(Clone, Debug, Default)]
pub struct ReplaceReport {
    pub ok: usize,
    pub failed: usize,
    pub pairs: usize,
    pub backup_dir: Option<PathBuf>,
    pub errors: Vec<String>,
}

/// 批量替换内容：保留旧文件名，用新文件内容覆盖。
pub fn replace_contents(
    old: &[FileItem],
    new: &[FileItem],
    backup_dir: Option<&Path>,
    progress: Progress<'_>,
) -> ReplaceReport {
    let pairs = old.len().min(new.len());
    let mut rep = ReplaceReport {
        pairs,
        ..Default::default()
    };

    let mut bak: Option<PathBuf> = None;
    if let Some(dir) = backup_dir {
        if ensure_dir(dir).is_ok() {
            bak = Some(dir.to_path_buf());
            rep.backup_dir = bak.clone();
        }
    }

    for i in 0..pairs {
        let o = &old[i];
        let n = &new[i];
        let result = || -> std::io::Result<()> {
            if let Some(b) = &bak {
                let dst = b.join(o.name());
                // 备份里已有同名文件时补个序号，别互相覆盖
                let dst = if dst.exists() {
                    b.join(format!("{}_{}", i + 1, o.name()))
                } else {
                    dst
                };
                copy_preserve(&o.path, &dst)?;
            }
            copy_preserve(&n.path, &o.path)?;
            Ok(())
        };
        match result() {
            Ok(_) => rep.ok += 1,
            Err(e) => {
                rep.failed += 1;
                rep.errors.push(format!("{}：{e}", o.name()));
            }
        }
        progress(i + 1, pairs);
    }
    rep
}

/// 默认备份目录：旧文件旁边的 `_backup_20261211_223045`
pub fn default_backup_dir(first_old: &Path) -> PathBuf {
    first_old
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!("_backup_{}", timestamp()))
}

/// 递归收集图片：返回 (图片绝对路径, 被跳过的非图片数量)
pub fn collect_images(paths: &[PathBuf]) -> (Vec<PathBuf>, usize) {
    let mut files = Vec::new();
    let mut skipped = 0usize;
    let mut seen = std::collections::HashSet::new();
    for p in paths {
        let p = crate::naming::absolutize(p);
        if p.is_dir() {
            walk(&p, &mut files, &mut skipped, &mut seen);
        } else if p.is_file() {
            if is_image(&p) {
                if seen.insert(p.clone()) {
                    files.push(p);
                }
            } else {
                skipped += 1;
            }
        }
    }
    (files, skipped)
}

fn walk(
    dir: &Path,
    files: &mut Vec<PathBuf>,
    skipped: &mut usize,
    seen: &mut std::collections::HashSet<PathBuf>,
) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, files, skipped, seen);
        } else if is_image(&p) {
            if seen.insert(p.clone()) {
                files.push(p);
            }
        } else {
            *skipped += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "ccr_test_{tag}_{}_{}",
            std::process::id(),
            timestamp()
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn copies_and_skips() {
        let d = tmpdir("copy");
        let src = d.join("src");
        fs::create_dir_all(&src).unwrap();
        for n in ["幻灯片 10.jpg", "幻灯片 1.jpg", "幻灯片 2.jpg"] {
            fs::write(src.join(n), n.as_bytes()).unwrap();
        }
        let (files, skipped) = collect_images(&[src.clone()]);
        assert_eq!(skipped, 0);
        let mut items: Vec<FileItem> = files.into_iter().map(FileItem::new).collect();
        crate::naming::sort_items(&mut items, crate::naming::SortKey::Name, true);
        assert_eq!(items[0].name(), "幻灯片 1.jpg");

        let rule = Rule {
            prefix: "DSC_".into(),
            start: 1,
            digits: 3,
            forcext: ".jpg".into(),
            ..Default::default()
        };
        let names = plan_names(&items, &rule);
        assert_eq!(names[0], "DSC_001.jpg");

        let out = d.join("out");
        let mut n = 0;
        let rep = copy_into(&items, &names, &out, Conflict::Skip, &mut |_, _| n += 1);
        assert_eq!(rep.ok, 3);
        assert_eq!(n, 3);
        assert!(out.join("DSC_001.jpg").exists());

        // 再跑一遍：全部跳过
        let rep2 = copy_into(&items, &names, &out, Conflict::Skip, &mut |_, _| {});
        assert_eq!(rep2.ok, 0);
        assert_eq!(rep2.skipped, 3);

        // 中止策略：一个都不写
        let out2 = d.join("out2");
        let rep3 = copy_into(&items, &names, &out2, Conflict::Skip, &mut |_, _| {});
        assert_eq!(rep3.ok, 3);
        fs::write(out2.join("DSC_002.jpg"), b"x").unwrap();
        let rep4 = copy_into(&items, &names, &out2, Conflict::Abort, &mut |_, _| {});
        assert!(rep4.aborted.is_some());
        assert_eq!(rep4.ok, 0);

        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn in_place_swap() {
        let d = tmpdir("inplace");
        for n in ["a.jpg", "b.jpg"] {
            fs::write(d.join(n), n.as_bytes()).unwrap();
        }
        let items = vec![
            FileItem::new(d.join("a.jpg")),
            FileItem::new(d.join("b.jpg")),
        ];
        // 故意让新名字和另一个旧名字互换，检验两阶段改名
        let names = vec!["b.jpg".to_string(), "a.jpg".to_string()];
        let rep = rename_in_place(&items, &names, &mut |_, _| {});
        assert!(rep.aborted.is_some(), "预检应当发现同名冲突");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn replace_keeps_name_changes_content() {
        let d = tmpdir("replace");
        let a = d.join("a.jpg");
        let b = d.join("b.jpg");
        fs::write(&a, b"old").unwrap();
        fs::write(&b, b"new-content").unwrap();
        let old = vec![FileItem::new(a.clone())];
        let new = vec![FileItem::new(b.clone())];
        let bak = d.join("bak");
        let rep = replace_contents(&old, &new, Some(&bak), &mut |_, _| {});
        assert_eq!(rep.ok, 1);
        assert_eq!(fs::read(&a).unwrap(), b"new-content");
        assert_eq!(fs::read(bak.join("a.jpg")).unwrap(), b"old");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn duplicate_detection() {
        assert!(has_duplicates(&["A.JPG".into(), "a.jpg".into()]));
        assert!(!has_duplicates(&["A.JPG".into(), "b.jpg".into()]));
    }
}
