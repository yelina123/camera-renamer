#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
//! GUI 入口：双击打开界面；把文件 / 文件夹拖到 exe 图标上则直接走「一键导入」。
//!
//! 拖拽启动时 Windows 会把路径作为参数传进来。这里用 `args_os` 逐个校验，
//! 并把解析结果写到 `%TEMP%\camera-renamer-args.log`，出问题时可以直接看日志。
//!
//! 带 `--background` 时不开窗口，只跑本地服务并常驻（开机启动、`ccr://` 都走这里）。

use std::ffi::OsString;
use std::path::PathBuf;

fn main() {
    let raw: Vec<OsString> = std::env::args_os().skip(1).collect();
    let has = |flag: &str| raw.iter().any(|a| a.to_string_lossy() == flag);

    // 拖拽 / 快捷方式可能带引号或尾随反斜杠，统一交给 PathBuf 判断
    let mut paths: Vec<PathBuf> = Vec::new();
    for a in &raw {
        let s = a.to_string_lossy();
        if s.starts_with('-') {
            continue;
        }
        let p = PathBuf::from(a);
        if p.exists() {
            paths.push(p);
        }
    }

    // 有些启动器不会给带空格的路径加引号，参数会被拆成几段；这里兜底拼回去
    if paths.is_empty() && raw.len() > 1 {
        let joined = raw
            .iter()
            .map(|s| s.to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join(" ");
        let p = PathBuf::from(joined.trim_matches('"'));
        if p.exists() {
            paths.push(p);
        }
    }

    // 排错用：记录一次启动时收到的参数
    if !raw.is_empty() {
        let log = std::env::temp_dir().join("camera-renamer-args.log");
        let _ = std::fs::write(
            &log,
            format!("原始参数: {raw:?}\n识别到的路径: {paths:?}\n"),
        );
    }

    // CI / 排错用：只解析参数并写到指定文件，然后直接退出（不开窗口）
    if let Some(out) = std::env::var_os("CCR_PROBE_OUT") {
        let body = format!(
            "{{\"raw\":{},\"paths\":{}}}",
            json_array(&raw),
            json_paths(&paths)
        );
        let _ = std::fs::write(PathBuf::from(out), body);
        return;
    }

    // 后台守护：不建窗口，只跑服务。开机启动和 ccr:// 兜底都进来这里。
    if has("--background") {
        camera_renamer::daemon::run_background();
    }

    // 从 PowerPoint 拉起时如果服务已经在跑，不用再开一个窗口
    let from_addin = raw
        .iter()
        .any(|a| a.to_string_lossy().starts_with("ccr://"));
    if from_addin && camera_renamer::daemon::alive() {
        return;
    }

    let preload = if paths.is_empty() { None } else { Some(paths) };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960.0, 680.0])
            .with_min_inner_size([760.0, 520.0])
            .with_title(format!("{} v{}", ccr_core::APP_NAME, ccr_core::APP_VERSION))
            .with_icon(app_icon()),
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

fn app_icon() -> egui::IconData {
    const RGBA: &[u8] = include_bytes!("../assets/icon-64.rgba");
    egui::IconData {
        rgba: RGBA.to_vec(),
        width: 64,
        height: 64,
    }
}

fn json_array(items: &[OsString]) -> String {
    let list: Vec<String> = items
        .iter()
        .map(|s| format!("\"{}\"", escape_json(&s.to_string_lossy())))
        .collect();
    format!("[{}]", list.join(","))
}

fn json_paths(items: &[PathBuf]) -> String {
    let list: Vec<String> = items
        .iter()
        .map(|p| format!("\"{}\"", escape_json(&p.to_string_lossy())))
        .collect();
    format!("[{}]", list.join(","))
}

fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}
