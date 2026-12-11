#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
//! GUI 入口：双击打开界面；把文件 / 文件夹拖到 exe 图标上则直接走「一键导入」。
//!
//! 拖拽启动时 Windows 会把路径作为参数传进来。这里用 `args_os` 逐个校验，
//! 并把解析结果写到 `%TEMP%\camera-renamer-args.log`，出问题时可以直接看日志。

use std::ffi::OsString;
use std::path::PathBuf;

fn main() {
    let raw: Vec<OsString> = std::env::args_os().skip(1).collect();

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

    // 从 PowerPoint 面板拉起时：如果程序已经在跑（服务在 8765 上应答），
    // 就不再开第二个窗口，直接退出，让面板继续用现有实例。
    let from_addin = raw.iter().any(|a| a.to_string_lossy().starts_with("ccr://"));
    if from_addin && service_alive() {
        return;
    }

    let preload = if paths.is_empty() { None } else { Some(paths) };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960.0, 680.0])
            .with_min_inner_size([760.0, 520.0])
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

/// 通过 http 端口探一下本地服务是否已经在跑
fn service_alive() -> bool {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream};
    use std::time::Duration;

    let addr: SocketAddr = match "127.0.0.1:8765".parse() {
        Ok(a) => a,
        Err(_) => return false,
    };
    let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_millis(300)) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(600)));
    if stream
        .write_all(b"GET /api/health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .is_err()
    {
        return false;
    }
    let mut buf = [0u8; 256];
    match stream.read(&mut buf) {
        Ok(n) => String::from_utf8_lossy(&buf[..n]).contains("200"),
        Err(_) => false,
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
