//! 命名规则、自然排序、扩展名判定。
//!
//! 这一层是纯函数，不碰 GUI、不碰网络，方便单测。

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::path::Path;

/// 认得的图片扩展名（小写、不含点）。相机只认其中一部分，但改名阶段不挑。
pub const IMAGE_EXTS: &[&str] = &[
    "jpg", "jpeg", "jpe", "png", "heic", "heif", "tif", "tiff", "bmp", "gif", "webp", "cr2", "cr3",
    "nef", "arw", "dng", "raf", "orf", "rw2", "pef", "srw",
];

/// 小写、不含点的扩展名。
pub fn ext_lower(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default()
}

/// 小写、带点的扩展名（保留 `.` 前缀，方便直接拼名字）。
pub fn ext_with_dot(path: &Path) -> String {
    let e = ext_lower(path);
    if e.is_empty() {
        String::new()
    } else {
        format!(".{e}")
    }
}

/// 认得的 PowerPoint 文件扩展名（小写、不含点）。
pub const PPT_EXTS: &[&str] = &["ppt", "pptx", "pptm", "pps", "ppsx"];

pub fn is_image(path: &Path) -> bool {
    let e = ext_lower(path);
    !e.is_empty() && IMAGE_EXTS.contains(&e.as_str())
}

/// 判断路径是不是 PowerPoint 文件（拖到快捷方式上时直接走 PPT 导入）。
pub fn is_ppt(path: &Path) -> bool {
    let e = ext_lower(path);
    !e.is_empty() && PPT_EXTS.contains(&e.as_str())
}

/// 判断一个带点扩展名（大小写不限）是不是图片。
pub fn is_image_ext(ext: &str) -> bool {
    let e = ext.trim_start_matches('.').to_ascii_lowercase();
    !e.is_empty() && IMAGE_EXTS.contains(&e.as_str())
}

// ---------------------------------------------------------------------------
// 自然排序：`幻灯片 2` 排在 `幻灯片 10` 前面
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq, Eq)]
enum Seg {
    Num(String),
    Text(String),
}

impl Ord for Seg {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            // 纯数字段按数值比，不解析成整数，几十位长也不会溢出
            (Seg::Num(a), Seg::Num(b)) => {
                let ta = a.trim_start_matches('0');
                let tb = b.trim_start_matches('0');
                ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb))
            }
            // 与原实现一致：数字段整体排在文本段之前
            (Seg::Num(_), Seg::Text(_)) => Ordering::Less,
            (Seg::Text(_), Seg::Num(_)) => Ordering::Greater,
            (Seg::Text(a), Seg::Text(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for Seg {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn segments(lower: &str) -> Vec<Seg> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut in_num = false;
    for ch in lower.chars() {
        let is_num = ch.is_ascii_digit();
        if is_num != in_num && !buf.is_empty() {
            out.push(if in_num {
                Seg::Num(std::mem::take(&mut buf))
            } else {
                Seg::Text(std::mem::take(&mut buf))
            });
        }
        in_num = is_num;
        buf.push(ch);
    }
    if !buf.is_empty() {
        out.push(if in_num {
            Seg::Num(buf)
        } else {
            Seg::Text(buf)
        });
    }
    out
}

/// 自然排序比较：数字段按大小，其余按字典序。
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let la = a.to_lowercase();
    let lb = b.to_lowercase();
    let sa = segments(&la);
    let sb = segments(&lb);
    for (x, y) in sa.iter().zip(sb.iter()) {
        let o = x.cmp(y);
        if o != Ordering::Equal {
            return o;
        }
    }
    // 一个是另一个的前缀时，短的在前；完全等值时用原串兜底，保证顺序稳定
    sa.len()
        .cmp(&sb.len())
        .then_with(|| la.cmp(&lb))
        .then_with(|| a.cmp(b))
}

// ---------------------------------------------------------------------------
// 文件项
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct FileItem {
    pub path: std::path::PathBuf,
}

impl FileItem {
    pub fn new(path: impl Into<std::path::PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default()
    }

    /// 带点的扩展名，保留原大小写（与原 Python 实现一致）
    pub fn ext(&self) -> String {
        self.path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| format!(".{s}"))
            .unwrap_or_default()
    }

    pub fn size(&self) -> u64 {
        std::fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0)
    }

    pub fn mtime(&self) -> std::time::SystemTime {
        std::fs::metadata(&self.path)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH)
    }

    pub fn parent(&self) -> std::path::PathBuf {
        self.path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_default()
    }
}

/// 追加文件路径（去重、忽略不存在的），返回实际新增数量。
pub fn add_paths(items: &mut Vec<FileItem>, paths: &[std::path::PathBuf]) -> usize {
    let mut added = 0;
    for p in paths {
        let abs = absolutize(p);
        if !abs.is_file() || items.iter().any(|it| it.path == abs) {
            continue;
        }
        items.push(FileItem::new(abs));
        added += 1;
    }
    added
}

/// 尽力转成绝对路径（不要求文件存在）。
pub fn absolutize(p: &Path) -> std::path::PathBuf {
    if p.is_absolute() {
        return p.to_path_buf();
    }
    std::env::current_dir()
        .map(|c| c.join(p))
        .unwrap_or_else(|_| p.to_path_buf())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Mtime,
    Size,
}

/// 排序：主键 + 名称自然序兜底；`asc=false` 时整体反向（与原实现一致）。
pub fn sort_items(items: &mut [FileItem], key: SortKey, asc: bool) {
    items.sort_by(|a, b| {
        let primary = match key {
            SortKey::Name => natural_cmp(&a.name(), &b.name()),
            SortKey::Mtime => a.mtime().cmp(&b.mtime()),
            SortKey::Size => a.size().cmp(&b.size()),
        };
        let o = primary.then_with(|| natural_cmp(&a.name(), &b.name()));
        if asc {
            o
        } else {
            o.reverse()
        }
    });
}

// ---------------------------------------------------------------------------
// 命名规则
// ---------------------------------------------------------------------------

/// 命名规则：前缀 + 编号 + 固定后缀 + 扩展名
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    /// 前缀，分隔符直接写进来：`DSC_`、`100_`、`IMG-`
    pub prefix: String,
    pub start: u32,
    /// 0 表示不限制
    pub end: u32,
    pub zfill: bool,
    pub digits: usize,
    /// 编号后面的固定后缀
    pub fsuffix: String,
    /// 强制扩展名，空表示沿用原扩展名
    pub forcext: String,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            prefix: String::new(),
            start: 1,
            end: 0,
            zfill: true,
            digits: 3,
            fsuffix: String::new(),
            forcext: String::new(),
        }
    }
}

impl Rule {
    /// 第 `index` 个文件（从 0 开始）的新名字。
    pub fn name_at(&self, index: usize, ext: &str) -> String {
        let n = self.start.saturating_add(index as u32);
        let num = if self.zfill {
            format!("{n:0width$}", width = self.digits.max(1))
        } else {
            n.to_string()
        };
        let prefix = self.prefix.trim();
        let mut name = format!("{prefix}{num}");
        let fs = self.fsuffix.trim();
        if !fs.is_empty() {
            name.push_str(fs);
        }
        let fe = self.forcext.trim();
        if fe.is_empty() {
            name.push_str(ext);
        } else if fe.starts_with('.') {
            name.push_str(fe);
        } else {
            name.push('.');
            name.push_str(fe);
        }
        name
    }

    /// 号段合法性校验（对应原实现里「起始号不能大于终止号 / 号段不足」）。
    pub fn check(&self, count: usize) -> Result<(), String> {
        if self.end > 0 {
            if self.start > self.end {
                return Err("起始号不能大于终止号".into());
            }
            let cap = (self.end - self.start) as usize + 1;
            if count > cap {
                return Err(format!(
                    "需要 {count} 个编号，但 {}~{} 只有 {cap} 个",
                    self.start, self.end
                ));
            }
        }
        Ok(())
    }

    /// 按本规则生成的最后一个编号是否会撑破位数。
    pub fn overflows(&self, count: usize) -> bool {
        if !self.zfill || count == 0 {
            return false;
        }
        let last = self.start as u64 + count as u64 - 1;
        last >= 10u64.pow(self.digits.max(1) as u32)
    }

    pub fn last_number(&self, count: usize) -> u32 {
        self.start.saturating_add(count.saturating_sub(1) as u32)
    }

    /// 预览用：第一支新名字。
    pub fn preview(&self, ext: &str) -> String {
        self.name_at(0, ext)
    }
}

/// 从示例文件名反解 `(前缀, 数字串)`：`100_0128.jpeg` → `("100_", "0128")`
pub fn detect_from_filename(name: &str) -> Option<(String, String)> {
    let stem = Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let bytes: Vec<char> = stem.chars().collect();
    let mut i = bytes.len();
    while i > 0 && bytes[i - 1].is_ascii_digit() {
        i -= 1;
    }
    let digits: String = bytes[i..].iter().collect();
    if digits.is_empty() {
        return None;
    }
    let prefix: String = bytes[..i].iter().collect();
    Some((prefix, digits))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(mut v: Vec<&str>) -> Vec<String> {
        v.sort_by(|a, b| natural_cmp(a, b));
        v.into_iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn natural_sort_slides() {
        let got = sorted(vec![
            "幻灯片 10.jpg",
            "幻灯片 1.jpg",
            "幻灯片 11.jpg",
            "幻灯片 2.jpg",
            "幻灯片 3.jpg",
        ]);
        assert_eq!(
            got,
            vec![
                "幻灯片 1.jpg",
                "幻灯片 2.jpg",
                "幻灯片 3.jpg",
                "幻灯片 10.jpg",
                "幻灯片 11.jpg"
            ]
        );
    }

    #[test]
    fn natural_sort_camera_names() {
        let got = sorted(vec!["DSC_0123.JPG", "DSC_99.JPG", "DSC_100.JPG"]);
        assert_eq!(got, vec!["DSC_99.JPG", "DSC_100.JPG", "DSC_0123.JPG"]);
    }

    #[test]
    fn natural_sort_multi_segment() {
        let got = sorted(vec!["a10b10.jpg", "a10b2.jpg"]);
        assert_eq!(got, vec!["a10b2.jpg", "a10b10.jpg"]);
    }

    #[test]
    fn natural_sort_leading_zeros_are_numeric() {
        assert_eq!(natural_cmp("DSC_0099.JPG", "DSC_0100.JPG"), Ordering::Less);
        assert_eq!(natural_cmp("DSC_0100.JPG", "DSC_100.JPG"), Ordering::Less);
    }

    #[test]
    fn rule_names() {
        let r = Rule {
            prefix: "DSC_".into(),
            start: 1,
            digits: 3,
            ..Default::default()
        };
        assert_eq!(r.name_at(0, ".jpg"), "DSC_001.jpg");
        assert_eq!(r.name_at(9, ".JPG"), "DSC_010.JPG");

        let r2 = Rule {
            prefix: "100_".into(),
            start: 129,
            digits: 4,
            forcext: "jpeg".into(),
            fsuffix: "_v2".into(),
            ..Default::default()
        };
        assert_eq!(r2.name_at(0, ".cr2"), "100_0129_v2.jpeg");

        let r3 = Rule {
            zfill: false,
            digits: 3,
            ..Default::default()
        };
        assert_eq!(r3.name_at(4, ".png"), "5.png");
    }

    #[test]
    fn rule_checks() {
        let r = Rule {
            start: 10,
            end: 5,
            ..Default::default()
        };
        assert!(r.check(1).is_err());

        let r = Rule {
            start: 10,
            end: 12,
            ..Default::default()
        };
        assert!(r.check(3).is_ok());
        assert!(r.check(4).is_err());

        let r = Rule {
            start: 9998,
            digits: 4,
            ..Default::default()
        };
        assert!(!r.overflows(2));
        assert!(r.overflows(3));
    }

    #[test]
    fn detect_prefix() {
        assert_eq!(
            detect_from_filename("100_0128.jpeg"),
            Some(("100_".to_string(), "0128".to_string()))
        );
        assert_eq!(
            detect_from_filename("DSC0001.JPG"),
            Some(("DSC".to_string(), "0001".to_string()))
        );
        assert_eq!(detect_from_filename("照片.jpg"), None);
    }

    #[test]
    fn image_extensions() {
        assert!(is_image(Path::new("/tmp/a.JPEG")));
        assert!(is_image(Path::new("a.cr3")));
        assert!(!is_image(Path::new("a.txt")));
        assert!(!is_image(Path::new("a")));
    }

    #[test]
    fn ppt_extensions() {
        assert!(is_ppt(Path::new("D:\\课件\\幻灯片.PPTX")));
        assert!(is_ppt(Path::new("a.ppt")));
        assert!(is_ppt(Path::new("a.ppsx")));
        assert!(!is_ppt(Path::new("a.jpg")));
        assert!(!is_ppt(Path::new("pptx")));
    }
}
