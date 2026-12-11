//! 「拖到图标就一键导入」的编排逻辑：收集 → 排序 → 接续相机编号 → 生成确认文案。
//! GUI 负责弹框，命令行加 `--yes` 直接过。

use std::path::PathBuf;

use crate::camera::{scan_cameras, CameraInfo};
use crate::importer::{collect_images, plan_names, Report};
use crate::naming::{sort_items, FileItem, Rule, SortKey};

#[derive(Clone, Debug)]
pub struct QuickPlan {
    pub items: Vec<FileItem>,
    pub names: Vec<String>,
    pub camera: CameraInfo,
    pub skipped: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuickError {
    NoImages,
    NoCamera,
}

impl QuickError {
    pub fn message(&self) -> &'static str {
        match self {
            QuickError::NoImages => "拖入的内容里没有找到图片文件。\n只支持 jpg / png / heic / raw 等常见图片格式。",
            QuickError::NoCamera => {
                "没有识别到相机存储卡（DCIM/xxxMEDIA）。\n接下来会打开主界面，这些文件已经帮你加好了。"
            }
        }
    }
}

/// 按相机现有编号接续生成目标文件名。
pub fn plan_quick(paths: &[PathBuf]) -> Result<QuickPlan, QuickError> {
    let (files, skipped) = collect_images(paths);
    if files.is_empty() {
        return Err(QuickError::NoImages);
    }
    let cams = scan_cameras(None);
    let camera = cams.into_iter().next().ok_or(QuickError::NoCamera)?;

    let mut items: Vec<FileItem> = files.into_iter().map(FileItem::new).collect();
    sort_items(&mut items, SortKey::Name, true);

    // 前缀 / 位数 / 扩展名全部沿用卡里最后一张
    let rule = Rule {
        prefix: camera.prefix.clone(),
        start: camera.next_num(),
        end: 0,
        zfill: true,
        digits: camera.digits,
        fsuffix: String::new(),
        forcext: camera.ext.clone(),
    };
    let names = plan_names(&items, &rule);

    Ok(QuickPlan {
        items,
        names,
        camera,
        skipped,
    })
}

/// 确认框正文：目标目录、已有张数、首尾文件名、编号是否会溢出。
pub fn quick_message(plan: &QuickPlan) -> String {
    let cam = &plan.camera;
    let mut msg = format!(
        "已识别相机：{}\n相机里已有 {} 张，最后一张 {}\n\n将按名称排序导入 {} 个文件：\n  {}  …  {}\n同名文件跳过，原文件不动。",
        cam.target(),
        cam.count,
        cam.last_file,
        plan.items.len(),
        plan.names.first().cloned().unwrap_or_default(),
        plan.names.last().cloned().unwrap_or_default(),
    );
    if plan.skipped > 0 {
        msg.push_str(&format!("\n（已跳过 {} 个非图片文件）", plan.skipped));
    }
    if cam.overflow() || rule_overflows(plan) {
        msg.push_str(&format!(
            "\n⚠ 末尾编号会超出 {} 位，相机可能不认",
            cam.digits
        ));
    }
    msg
}

fn rule_overflows(plan: &QuickPlan) -> bool {
    let last = plan.camera.next_num() as u64 + plan.items.len() as u64 - 1;
    last >= 10u64.pow(plan.camera.digits.max(1) as u32)
}

/// 执行导入（默认跳过同名）。
pub fn run_quick(plan: &QuickPlan, conflict: crate::importer::Conflict) -> Report {
    crate::importer::copy_into(
        &plan.items,
        &plan.names,
        &plan.camera.root,
        conflict,
        &mut |_, _| {},
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn mkcam(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "ccr_quick_{tag}_{}_{}",
            std::process::id(),
            crate::fsutil::timestamp()
        ));
        let _ = fs::remove_dir_all(&root);
        let media = root.join("DCIM").join("100MEDIA");
        fs::create_dir_all(&media).unwrap();
        for i in [120, 121, 128] {
            fs::write(media.join(format!("100_{i:04}.jpeg")), b"x").unwrap();
        }
        root
    }

    #[test]
    fn plans_after_last_number() {
        let root = mkcam("plan");
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        for n in ["幻灯片 10.jpg", "幻灯片 1.jpg", "幻灯片 2.jpg"] {
            fs::write(src.join(n), b"img").unwrap();
        }
        fs::write(src.join("说明.txt"), b"x").unwrap();

        let prev = std::env::var("CAMERA_TEST_ROOT").ok();
        std::env::set_var("CAMERA_TEST_ROOT", &root);
        let plan = plan_quick(&[src.clone()]).unwrap();
        match prev {
            Some(v) => std::env::set_var("CAMERA_TEST_ROOT", v),
            None => std::env::remove_var("CAMERA_TEST_ROOT"),
        }

        assert_eq!(plan.items.len(), 3);
        assert_eq!(plan.skipped, 1);
        assert_eq!(plan.names[0], "100_0129.jpeg");
        assert_eq!(plan.names[2], "100_0131.jpeg");
        assert!(quick_message(&plan).contains("100_0129.jpeg"));
        let _ = fs::remove_dir_all(&root);
    }
}
