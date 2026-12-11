#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
//! GUI 入口：双击打开界面；把文件 / 文件夹拖到 exe 图标上则直接走「一键导入」。

use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    // 拖拽启动时 Windows 会把路径当参数传进来；只认真实存在的路径
    let mut paths: Vec<PathBuf> = Vec::new();
    for a in &args {
        if a.starts_with('-') {
            continue;
        }
        let p = PathBuf::from(a);
        if p.exists() {
            paths.push(p);
        }
    }
    let preload = if paths.is_empty() { None } else { Some(paths) };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1040.0, 720.0])
            .with_min_inner_size([820.0, 560.0])
            .with_title(format!("{} v{}", ccr_core::APP_NAME, ccr_core::APP_VERSION)),
        ..Default::default()
    };

    let result = eframe::run_native(
        "camera-renamer",
        options,
        Box::new(move |cc| Ok(Box::new(camera_renamer::ui::App::new(cc, preload.clone())))),
    );

    if let Err(e) = result {
        let log = std::env::temp_dir().join("camera-renamer-crash.log");
        let _ = std::fs::write(&log, format!("启动失败：{e}\n"));
    }
}
