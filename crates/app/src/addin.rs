//! 把 PowerPoint 插件装到本机。
//!
//! 三件事：
//! 1. 清单写到 `%LOCALAPPDATA%\camera-renamer\addin\manifest.xml`，
//!    再在 `HKCU\...\Wef\Developer` 登记「Id → 清单路径」—— Office 只认这条登记，
//!    光把 xml 放进某个目录没用
//! 2. 自签名证书装进「当前用户 → 受信任的根证书颁发机构」—— 插件页面走 https://127.0.0.1
//! 3. 写 HKCU 的 Run 键让后台服务随 Windows 启动 —— 面板任何时候打开都有人应答
//!
//! 都只动当前用户，不需要管理员权限。

use std::path::PathBuf;

const MANIFEST: &str = include_str!("../../../addin/manifest.xml");

/// 清单里的 `<Id>`。Office 的侧载表用这个 GUID 做值名，必须与 manifest 一致。
pub const ADDIN_ID: &str = "e69d1d50-db33-422b-8c17-4068e4178220";

pub fn manifest_xml(port: u16) -> String {
    MANIFEST.replace("__PORT__", &port.to_string())
}

/// Office 的开发者侧载表。值名 = 清单 Id，值 = 清单绝对路径。
#[cfg(windows)]
const DEVELOPER_KEY: &str = "HKCU\\Software\\Microsoft\\Office\\16.0\\Wef\\Developer";

/// Office 的 Web 加载项缓存目录。
///
/// 注意：清单**不能**放在这里。Office 会清理、重建这个目录，
/// 出现「登记还在、文件没了」，加载项就被静默跳过。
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

/// 清单自己的家：`%LOCALAPPDATA%\camera-renamer\addin\manifest.xml`
#[cfg(windows)]
pub fn manifest_path() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    Some(
        local
            .join("camera-renamer")
            .join("addin")
            .join("manifest.xml"),
    )
}

/// 读注册表里某个值（`reg query` 的文本输出，够用了）
#[cfg(windows)]
fn reg_query(key: &str, name: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let out = std::process::Command::new("reg")
        .args(["query", key, "/v", name])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .find(|l| l.trim_start().starts_with(name))
        .and_then(|l| l.split("REG_SZ").nth(1))
        .map(|v| v.trim().to_string())
}

/// 当前侧载表里记的清单路径
#[cfg(windows)]
pub fn registered_manifest() -> Option<String> {
    reg_query(DEVELOPER_KEY, ADDIN_ID)
}

/// 写清单文件并登记到 Office 的开发者侧载表。返回清单路径。
///
/// 光把 xml 放进目录 Office 不会认——它只认注册表里的登记项。
#[cfg(windows)]
fn write_and_register(port: u16) -> Result<PathBuf, String> {
    let target =
        manifest_path().ok_or_else(|| "找不到 %LOCALAPPDATA%，无法定位清单目录".to_string())?;
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("无法创建 {}：{e}", dir.display()))?;
    }
    std::fs::write(&target, manifest_xml(port)).map_err(|e| format!("写清单失败：{e}"))?;

    // v2.1.1 及更早把清单放在 Wef 里，清掉免得两份打架
    if let Some(wef) = wef_dir() {
        let legacy = wef.join("camera-renamer-addin.xml");
        if legacy.exists() {
            let _ = std::fs::remove_file(legacy);
        }
    }

    register_manifest(&target)?;
    Ok(target)
}

/// 侧载表里是否已经有这条记录（且指向我们期望的位置）
#[cfg(windows)]
pub fn manifest_registered() -> bool {
    match (registered_manifest(), manifest_path()) {
        (Some(cur), Some(want)) => {
            let want = want.to_string_lossy().to_string();
            cur.eq_ignore_ascii_case(&want) && std::path::Path::new(&cur).exists()
        }
        _ => false,
    }
}

/// 升级后自愈：登记在但文件被清了、或登记指向老位置，都重写一遍。
#[cfg(windows)]
pub fn repair_if_needed(port: u16) -> Option<String> {
    if manifest_registered() {
        return None;
    }
    match write_and_register(port) {
        Ok(_) => Some("检测到清单缺失或指向旧位置，已重写并重新登记（重启 PowerPoint 生效）".into()),
        Err(e) => Some(format!("自动补登记失败：{e}")),
    }
}

#[cfg(not(windows))]
pub fn manifest_registered() -> bool {
    false
}

#[cfg(not(windows))]
pub fn repair_if_needed(_port: u16) -> Option<String> {
    None
}

#[cfg(not(windows))]
pub fn registered_manifest() -> Option<String> {
    None
}

/// 清空 Office 的 Web 加载项缓存（微软支持文档里给的修复步骤）。
///
/// 只删缓存目录，不动任何用户文件；Office 下次启动会自己重建。
/// 一旦缓存里记下「这个加载项加载失败」，光改清单是不会生效的——症状就是
/// 改什么都没用、重启多少次都没用。
#[cfg(windows)]
pub fn clear_cache() -> Result<(), String> {
    let wef = wef_dir().ok_or_else(|| "找不到 %LOCALAPPDATA%".to_string())?;
    if !wef.exists() {
        return Ok(());
    }
    std::fs::remove_dir_all(&wef).map_err(|e| format!("清理失败（PowerPoint 可能还开着）：{e}"))
}

#[cfg(not(windows))]
pub fn clear_cache() -> Result<(), String> {
    Err("只有 Windows 版 Office 有这个东西".into())
}

/// 收集现场信息，一条条排掉可能的原因。写不成文件就只在界面上显示。
#[cfg(windows)]
pub fn diagnose(port: u16) -> String {
    let mut lines: Vec<String> = Vec::new();

    // Office 版本 / 位数：加载项命令要求 2016 16.0.4266+，2021 / 365 都没问题
    let c2r = "HKLM\\SOFTWARE\\Microsoft\\Office\\ClickToRun\\Configuration";
    let ver = reg_query(c2r, "VersionToReport").unwrap_or_else(|| "读不到（可能不是 C2R 安装）".into());
    let plat = reg_query(c2r, "Platform").unwrap_or_else(|| "未知".into());
    lines.push(format!("Office：{ver}（{plat}）"));

    // 侧载登记
    match registered_manifest() {
        Some(p) if std::path::Path::new(&p).exists() => {
            lines.push(format!("侧载登记：有 → {p}"));
        }
        Some(p) => lines.push(format!("侧载登记：有，但文件不存在 → {p}")),
        None => lines.push("侧载登记：没有".into()),
    }

    // 清单
    match manifest_path() {
        Some(p) => lines.push(format!(
            "清单文件：{}{}",
            p.display(),
            if p.exists() { "" } else { "（不存在）" }
        )),
        None => lines.push("清单文件：定位失败".into()),
    }

    // Office 有没有真的解析过它：解析过会在 Wef 下建一个以 GUID 命名的子目录
    if let Some(wef) = wef_dir() {
        let cached = wef.join(ADDIN_ID).exists();
        lines.push(format!(
            "Wef 缓存：{}",
            if cached {
                "有本加载项的子目录（Office 解析过清单）"
            } else {
                "没有本加载项的子目录（Office 没解析过这份清单）"
            }
        ));
        let legacy = wef.join("camera-renamer-addin.xml");
        if legacy.exists() {
            lines.push("残留：Wef 目录里还有旧清单文件".into());
        }
    }

    // 组策略是否禁用了侧载
    let policy = "HKCU\\Software\\Policies\\Microsoft\\Office\\16.0\\PowerPoint\\Security";
    let blocked = reg_query(policy, "BlockSideloadedAddIns")
        .map(|v| v != "0")
        .unwrap_or(false);
    lines.push(format!(
        "侧载策略：{}",
        if blocked { "被组策略禁止（BlockSideloadedAddIns）" } else { "无限制" }
    ));

    // 后台服务
    let up = crate::daemon::alive();
    lines.push(format!(
        "后台服务：{}（面板地址 https://127.0.0.1:{port}）",
        if up { "运行中" } else { "没在跑" }
    ));

    lines.push(String::new());
    lines.push("判读：".into());
    lines.push("· 侧载登记有 + Wef 缓存没有子目录 → Office 没读这份清单（多半是缓存或策略）".into());
    lines.push("· 侧载登记有 + Wef 缓存有子目录，但没按钮 → 清单被读了，但命令被忽略".into());
    lines.push("· 两条都没有 → 登记没生效，重装一次插件".into());

    let report = lines.join("\r\n");
    if let Some(dir) = manifest_path().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        let _ = std::fs::write(dir.join("diagnose.txt"), &report);
    }
    report
}

#[cfg(not(windows))]
pub fn diagnose(_port: u16) -> String {
    "诊断只对 Windows 上的 PowerPoint 有意义。".into()
}

#[cfg(windows)]
pub fn install(port: u16, cert: Option<&std::path::Path>) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let target = write_and_register(port)?;
    let mut notes = vec![
        format!("清单已放到 {}", target.display()),
        "已在 Office 侧载表登记（HKCU\\...\\Wef\\Developer）".into(),
    ];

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

    notes.push("完全退出 PowerPoint 再打开，开始选项卡出现「相机照片工具」".into());
    notes.push("还是没出现？点旁边的「诊断」，把显示的几行发给我".into());
    Ok(notes.join("\n"))
}

/// 在 `HKCU\SOFTWARE\Microsoft\Office\16.0\Wef\Developer` 下登记清单。
///
/// 官方 `office-addin-dev-settings` 的 registerAddIn 做的就是这件事：
/// 值名 = 清单里的 Id，值 = 清单的绝对路径。只放文件不写这个值，Office 不会加载。
#[cfg(windows)]
pub fn register_manifest(manifest: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let out = std::process::Command::new("reg")
        .args([
            "add",
            "HKCU\\Software\\Microsoft\\Office\\16.0\\Wef\\Developer",
            "/v",
            ADDIN_ID,
            "/t",
            "REG_SZ",
            "/d",
            &manifest.to_string_lossy(),
            "/f",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("调用 reg 失败：{e}"))?;

    if out.status.success() {
        Ok(())
    } else {
        let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if msg.is_empty() {
            "reg 返回失败".into()
        } else {
            msg
        })
    }
}

#[cfg(not(windows))]
pub fn register_manifest(_manifest: &std::path::Path) -> Result<(), String> {
    Err("侧载表只存在于 Windows 版 Office".into())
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

#[cfg(test)]
mod tests {
    /// 侧载表的值名必须和清单里的 Id 一致，否则 Office 找不到这条登记。
    #[test]
    fn addin_id_matches_manifest() {
        let xml = super::manifest_xml(8766);
        assert!(
            xml.contains(&format!("<Id>{}</Id>", super::ADDIN_ID)),
            "manifest 的 <Id> 与 ADDIN_ID 常量不一致"
        );
    }

    #[test]
    fn manifest_points_to_local_panel() {
        let xml = super::manifest_xml(8766);
        assert!(xml.contains("https://127.0.0.1:8766/taskpane.html"));
        assert!(!xml.contains("__PORT__"));
    }
}
