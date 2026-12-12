//! 后台常驻服务。
//!
//! 三种身份共用一个 exe：
//! * 双击图标 → GUI（有窗口，按需自己开服务）
//! * `--background` → 只跑本地服务、不建窗口，开机启动就用它
//! * `ccr://start` → 注册表里映射到 `--background`，Panel 连不上时用它兜底
//!
//! 后台模式刻意不初始化 egui：只挂一个 tiny_http 线程，内存十几个 MB、
//! CPU 基本是 0，开机自启也不会有什么存在感。

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

use ccr_core::settings::load as load_settings;
use ccr_service::{Config, Running};

const LOG_NAME: &str = "camera-renamer-daemon.log";

fn log_path() -> PathBuf {
    std::env::temp_dir().join(LOG_NAME)
}

fn write_log(text: &str) {
    let _ = std::fs::write(log_path(), text);
}

/// 打一枪 `/api/health`，看看本地服务（不管是谁起的）是否活着。
pub fn probe(port: u16) -> bool {
    let addr: SocketAddr = match format!("127.0.0.1:{port}").parse() {
        Ok(a) => a,
        Err(_) => return false,
    };
    let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_millis(250)) {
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
    let mut buf = [0u8; 512];
    match stream.read(&mut buf) {
        Ok(n) => {
            let head = String::from_utf8_lossy(&buf[..n]);
            head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200")
        }
        Err(_) => false,
    }
}

/// 后台服务是否已经在跑（用设置里的 http 端口探）
pub fn alive() -> bool {
    probe(load_settings().addin.http_port)
}

/// GUI 启动时调用：后台已经在跑就直接附着，别再去抢端口。
pub fn attach() -> Option<Running> {
    let s = load_settings();
    if !probe(s.addin.http_port) {
        return None;
    }
    Some(Running {
        https_port: Some(s.addin.https_port),
        http_port: Some(s.addin.http_port),
        cert_path: Some(ccr_service::cert::cert_path()),
        errors: Vec::new(),
    })
}

/// 让后台服务自己退出（面板 / 设置页用）。先回响应，200ms 后再退。
pub fn request_shutdown(http_port: u16) -> bool {
    let addr: SocketAddr = match format!("127.0.0.1:{http_port}").parse() {
        Ok(a) => a,
        Err(_) => return false,
    };
    let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_millis(400)) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    let req = "POST /api/shutdown HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    stream.write_all(req.as_bytes()).is_ok()
}

/// 拉起一个独立的 `--background` 进程。GUI 自己不监听端口，
/// 服务永远放在守护进程里，这样关窗口不会把 PowerPoint 面板掐断。
pub fn spawn_background() -> bool {
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(_) => return false,
    };
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--background");

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    }
    #[cfg(not(windows))]
    {
        use std::process::Stdio;
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
    }

    cmd.spawn().is_ok()
}

/// `--background` 入口：起服务，然后什么都不做，一直待着。
pub fn run_background() -> ! {
    let s = load_settings();
    let cfg = Config {
        https_port: s.addin.https_port,
        http_port: s.addin.http_port,
    };

    // 已经有一个在跑（比如开机启动和面板同时拉起），直接退，别打架
    if probe(cfg.http_port) {
        std::process::exit(0);
    }

    let running = ccr_service::start(cfg.clone());
    if !running.ok() {
        write_log(&format!(
            "{} v{}\n后台服务启动失败：\n{}\n",
            ccr_core::APP_NAME,
            ccr_core::APP_VERSION,
            running.errors.join("\n")
        ));
        std::process::exit(1);
    }
    write_log(&format!(
        "{} v{}\n后台服务已启动：HTTPS {} / HTTP {}\n日志时间：{:?}\n",
        ccr_core::APP_NAME,
        ccr_core::APP_VERSION,
        cfg.https_port,
        cfg.http_port,
        std::time::SystemTime::now()
    ));

    // 不建窗口、不碰 egui。等系统关机 / 设置页点「停止」。
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}

// ---------------------------------------------------------------------------
// 开机启动（HKCU，不需要管理员）
// ---------------------------------------------------------------------------

#[cfg(windows)]
const RUN_KEY: &str = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
#[cfg(windows)]
const RUN_VALUE: &str = "CameraRenamer";

#[cfg(windows)]
fn reg(args: &[&str]) -> Result<std::process::Output, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("reg")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("调用 reg 失败：{e}"))
}

#[cfg(windows)]
pub fn set_autostart(enable: bool) -> Result<(), String> {
    if enable {
        let exe = std::env::current_exe().map_err(|e| format!("找不到程序路径：{e}"))?;
        let cmd = format!("\"{}\" --background", exe.display());
        let out = reg(&[
            "add", RUN_KEY, "/v", RUN_VALUE, "/t", "REG_SZ", "/d", &cmd, "/f",
        ])?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    } else {
        // 值本来就不存在时 reg 会返回失败，这里当成功处理
        let out = reg(&["delete", RUN_KEY, "/v", RUN_VALUE, "/f"])?;
        if out.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            if err.contains("unable to find") || err.contains("找不到") {
                Ok(())
            } else {
                Err(err.trim().to_string())
            }
        }
    }
}

#[cfg(windows)]
pub fn autostart_enabled() -> bool {
    match reg(&["query", RUN_KEY, "/v", RUN_VALUE]) {
        Ok(out) => out.status.success(),
        Err(_) => false,
    }
}

#[cfg(not(windows))]
pub fn set_autostart(_enable: bool) -> Result<(), String> {
    Err("开机启动只支持 Windows".into())
}

#[cfg(not(windows))]
pub fn autostart_enabled() -> bool {
    false
}
