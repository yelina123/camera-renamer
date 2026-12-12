//! 把 PowerPoint 插件装到本机。
//!
//! 三件事：
//! 1. 清单（manifest）放进 Office 的侧载目录 —— Office 启动时会扫这个目录
//! 2. 自签名证书装进「当前用户 → 受信任的根证书颁发机构」—— 插件页面走 https://127.0.0.1
//! 3. 写 HKCU 的 Run 键让后台服务随 Windows 启动 —— 面板任何时候打开都有人应答
//!
//! 都只动当前用户，不需要管理员权限。

use std::path::PathBuf;

const MANIFEST: &str = include_str!("../../../addin/manifest.xml");

pub fn manifest_xml(port: u16) -> String {
    MANIFEST.replace("__PORT__", &port.to_string())
}

/// Office 侧载目录（16.0 适合 2016 / 2019 / 2021 / 365）
#[cfg(windows)]
fn wef_dir() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    Some(
        local
            .join("Microsoft")
            .join("Office")
            .join("16.0")
            .join("Wef"),
    )
}

#[cfg(windows)]
pub fn install(port: u16, cert: Option<&std::path::Path>) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let dir =
        wef_dir().ok_or_else(|| "找不到 %LOCALAPPDATA%，无法定位 Office 侧载目录".to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建 {}：{e}", dir.display()))?;

    let target = dir.join("camera-renamer-addin.xml");
    std::fs::write(&target, manifest_xml(port)).map_err(|e| format!("写清单失败：{e}"))?;

    let mut notes = vec![format!("清单已放到 {}", target.display())];

    if let Some(cert_path) = cert {
        // certutil 认 .crt / .cer，先复制一份改后缀
        let crt = std::env::temp_dir().join("camera-renamer-local.crt");
        std::fs::copy(cert_path, &crt).map_err(|e| format!("复制证书失败：{e}"))?;
        let out = std::process::Command::new("certutil")
            .args(["-user", "-addstore", "Root"])
            .arg(&crt)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("调用 certutil 失败：{e}"))?;
        let _ = std::fs::remove_file(&crt);
        if out.status.success() {
            notes.push("本地证书已装进「当前用户 → 受信任的根证书」".into());
        } else {
            let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
            notes.push(format!(
                "证书安装没成功（{}）。可以手动双击证书 → 安装到「受信任的根证书颁发机构」",
                if msg.is_empty() {
                    "certutil 返回失败"
                } else {
                    &msg
                }
            ));
        }
    } else {
        notes.push("没有找到证书文件，跳过信任步骤".into());
    }

    match register_protocol() {
        Ok(()) => notes.push("已注册 ccr:// 协议：面板可以在服务没起来时把它拉起来".into()),
        Err(e) => notes.push(format!(
            "ccr:// 协议没注册成功（{e}），面板将只能提示手动启动"
        )),
    }

    match crate::daemon::set_autostart(true) {
        Ok(()) => notes.push("已加入开机启动：登录后后台服务自动待命（任务栏不会有窗口）".into()),
        Err(e) => notes.push(format!(
            "开机启动没写成功（{e}），下次重启电脑前需要先双击一次程序"
        )),
    }

    notes.push("完全退出 PowerPoint 再打开，开始选项卡会出现「相机照片工具」".into());
    Ok(notes.join("\n"))
}

/// 注册 `ccr://` 协议：Panel 在服务没起来时可以拉起后台服务
#[cfg(windows)]
pub fn register_protocol() -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let exe = std::env::current_exe().map_err(|e| format!("找不到程序路径：{e}"))?;
    // 拉起的是后台模式：只要服务，不开窗口
    let command = format!("\"{}\" --background \"%1\"", exe.display());
    let key = "HKCU\\Software\\Classes\\ccr";

    let run = |args: &[&str]| -> Result<(), String> {
        let out = std::process::Command::new("reg")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("调用 reg 失败：{e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    };

    run(&["add", key, "/ve", "/d", "URL:ccr", "/f"])?;
    run(&["add", key, "/v", "URL Protocol", "/d", "", "/f"])?;
    run(&[
        "add",
        &format!("{key}\\shell\\open\\command"),
        "/ve",
        "/d",
        &command,
        "/f",
    ])?;
    Ok(())
}

#[cfg(not(windows))]
pub fn register_protocol() -> Result<(), String> {
    Err("只有 Windows 需要注册 ccr:// 协议".into())
}

#[cfg(not(windows))]
pub fn install(_port: u16, _cert: Option<&std::path::Path>) -> Result<String, String> {
    Err("自动安装只支持 Windows 上的 PowerPoint 桌面版；其他平台请把 manifest.xml 手动侧载".into())
}

/// 给命令行用：只导出清单文件
pub fn write_manifest(port: u16, out: &std::path::Path) -> Result<PathBuf, String> {
    std::fs::write(out, manifest_xml(port)).map_err(|e| format!("写清单失败：{e}"))?;
    Ok(out.to_path_buf())
}
