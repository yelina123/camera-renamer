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

/// 独立选项卡 COM 加载项的标识（与 `addin-com/CameraRenamerAddIn.c` 保持一致）。
pub const COM_PROG_ID: &str = "CameraRenamer.AddIn";
pub const COM_CLSID: &str = "{A3E5C0D4-7B61-4E8A-9F42-6D2B1C8E5A90}";

/// 原生 COM DLL（x64 / x86 各一份），由 build.rs 从 `assets/` 复制进来；本地未编 DLL 时为空。
#[cfg(windows)]
const COM_DLL64_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/addin_dll64.bin"));
#[cfg(windows)]
const COM_DLL32_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/addin_dll32.bin"));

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
        Ok(_) => {
            Some("检测到清单缺失或指向旧位置，已重写并重新登记（重启 PowerPoint 生效）".into())
        }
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

/// 当前进程是否处于高完整性（管理员）。Windows 规定高完整性进程会忽略
/// HKCU 下的 COM 登记，只认 HKLM —— 诊断里提示这一条，避免误判。
#[cfg(windows)]
pub fn is_elevated_process() -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    match std::process::Command::new("whoami")
        .args(["/groups"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(o) => {
            let s = String::from_utf8_lossy(&o.stdout);
            s.contains("S-1-16-12288") || s.contains("S-1-16-16384")
        }
        Err(_) => false,
    }
}

/// 收集现场信息，一条条排掉可能的原因。写不成文件就只在界面上显示。
#[cfg(windows)]
pub fn diagnose(port: u16) -> String {
    let mut lines: Vec<String> = Vec::new();

    // Office 版本 / 位数：加载项命令要求 2016 16.0.4266+，2021 / 365 都没问题
    let c2r = "HKLM\\SOFTWARE\\Microsoft\\Office\\ClickToRun\\Configuration";
    let ver =
        reg_query(c2r, "VersionToReport").unwrap_or_else(|| "读不到（可能不是 C2R 安装）".into());
    let plat = reg_query(c2r, "Platform").unwrap_or_else(|| "未知".into());
    lines.push(format!("Office：{ver}（{plat}）"));

    // 独立选项卡 COM 加载项
    lines.push(format!(
        "COM 插件：{}",
        if com_installed() {
            "已安装（功能区独立选项卡）"
        } else {
            "未安装"
        }
    ));
    if let Some((dll64, dll32)) = com_dll_paths() {
        for (label, p) in [("COM 文件 64", &dll64), ("COM 文件 32", &dll32)] {
            lines.push(format!(
                "{label}：{} {}",
                p.display(),
                if p.exists() {
                    "（存在）"
                } else {
                    "（不存在）"
                }
            ));
        }
    }
    let lb = reg_query_any(COM_ADDIN_KEY, "LoadBehavior").unwrap_or_else(|| "无".into());
    lines.push(format!(
        "COM LoadBehavior：{lb}（3 为自动加载；2 表示被 PowerPoint 禁用过）"
    ));
    let c2r_lb = COM_C2R_ADDIN_KEYS
        .iter()
        .find_map(|k| reg_query_any(k, "LoadBehavior"));
    lines.push(format!(
        "C2R 虚拟登记：{}",
        match &c2r_lb {
            Some(v) if parse_dword(v) == 3 =>
                "有（ClickToRun\\REGISTRY\\MACHINE，即点即用 Office 读这条）".to_string(),
            Some(v) => format!("有，但 LoadBehavior={v}（应为 3）"),
            None => "没有（即点即用 Office 只认这条，请以管理员身份重装）".to_string(),
        }
    ));
    let resil = "HKCU\\Software\\Microsoft\\Office\\16.0\\PowerPoint\\Resiliency";
    let disabled_count = reg_value_count(&format!("{resil}\\DisabledItems"))
        + reg_value_count(&format!("{resil}\\CrashingAddinList"));
    lines.push(format!(
        "禁用/崩溃记录：{}",
        if disabled_count > 0 {
            format!("{disabled_count} 条（重装插件会自动清除）")
        } else {
            "无".to_string()
        }
    ));
    let restrict_list = reg_query_any(
        "HKCU\\Software\\Policies\\Microsoft\\Office\\16.0\\PowerPoint\\Resiliency",
        "RestrictToList",
    )
    .map(|v| parse_dword(&v) == 1)
    .unwrap_or(false);
    let restrict_cu = reg_query_any(
        "HKCU\\Software\\Policies\\Microsoft\\Office\\16.0\\Common\\Security",
        "RestrictCUComAddin",
    )
    .map(|v| parse_dword(&v) == 1)
    .unwrap_or(false);
    lines.push(format!(
        "COM 加载项策略：{}",
        if restrict_list || restrict_cu {
            "有限制（RestrictToList / RestrictCUComAddin）".to_string()
        } else {
            "无限制".to_string()
        }
    ));
    let leftover = reg_query_any(COM_ADDIN_WRONG_KEY, "LoadBehavior").is_some()
        || reg_query_any(COM_ADDIN_WRONG_KEY_MACHINE, "LoadBehavior").is_some();
    lines.push(format!(
        "旧版误写登记：{}",
        if leftover {
            "还在（16.0\\PowerPoint\\Addins，会被当成 PowerPoint 原生加载项；重装/修复即可清掉）"
        } else {
            "无"
        }
    ));
    lines.push(format!(
        "COM 本机登记：{}",
        if com_machine_installed() {
            "有（HKLM：管理员/高完整性环境也能加载）"
        } else if com_user_installed() {
            "没有（只有当前用户登记；PowerPoint 以管理员身份运行会忽略它）"
        } else {
            "没有"
        }
    ));
    lines.push(format!(
        "当前进程：{}",
        if is_elevated_process() {
            "高完整性（管理员）"
        } else {
            "普通用户"
        }
    ));
    lines.push(format!("COM 激活自检：{}", com_activate_test()));
    lines.push(format!(
        "PowerPoint 进程：{}",
        if powerpoint_running() {
            "正在运行（安装/重装前请先完全退出）"
        } else {
            "未运行"
        }
    ));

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
        if blocked {
            "被组策略禁止（BlockSideloadedAddIns）"
        } else {
            "无限制"
        }
    ));

    // 后台服务
    let up = crate::daemon::alive();
    lines.push(format!(
        "后台服务：{}（面板地址 https://127.0.0.1:{port}）",
        if up { "运行中" } else { "没在跑" }
    ));

    lines.push(String::new());
    lines.push("判读：".into());
    lines.push("· 独立选项卡：COM 插件已安装 + 文件存在 + LoadBehavior 3 + 激活自检成功 → 重启 PowerPoint 应出现选项卡".into());
    lines.push("· 激活自检失败 0x80070002：COM 登记没被读到；管理员运行时还会写 HKLM，请重新点一次「更新 / 修复插件」".into());
    lines.push("· 选项卡没出现且「COM 本机登记：没有」：PowerPoint 若以管理员身份运行（或系统关闭了 UAC），只认本机登记 —— 以管理员身份点一次安装/修复即可".into());
    lines.push(
        "· 旧版网页插件：侧载登记有 + Wef 缓存没有子目录 → Office 没读这份清单（多半是缓存或策略）"
            .into(),
    );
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

    let exe = gui_exe_path().ok_or_else(|| "找不到程序路径".to_string())?;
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

// ---------------------------------------------------------------------------
// 独立选项卡：COM 加载项（addin-com，原生 C 编译的 COM DLL）
// ---------------------------------------------------------------------------

/// COM 加载项的登记位置：**不带版本号**，Office 所有版本都读这里。
/// 带版本号的 `...\Office\16.0\PowerPoint\Addins\<名字>` 是 PowerPoint 原生加载项
/// （.ppa / .ppam）的位置，写在那儿会被当成「PowerPoint 加载项」而不是 COM 加载项，
/// 文件→选项→加载项里显示成「非活动 / 位置空白」，而 COM 加载项对话框里看不到它。
#[cfg(windows)]
const COM_ADDIN_KEY: &str =
    "HKCU\\Software\\Microsoft\\Office\\PowerPoint\\Addins\\CameraRenamer.AddIn";
/// v2.3.0 / v2.3.1 误写的位置（PowerPoint 原生加载项），安装时清掉
#[cfg(windows)]
const COM_ADDIN_WRONG_KEY: &str =
    "HKCU\\Software\\Microsoft\\Office\\16.0\\PowerPoint\\Addins\\CameraRenamer.AddIn";
/// 本机登记：管理员环境（或 UAC 关闭、或 PowerPoint 以管理员身份运行）只认 HKLM 的 COM 配置。
#[cfg(windows)]
const COM_ADDIN_KEY_MACHINE: &str =
    "HKLM\\Software\\Microsoft\\Office\\PowerPoint\\Addins\\CameraRenamer.AddIn";
#[cfg(windows)]
const COM_ADDIN_WRONG_KEY_MACHINE: &str =
    "HKLM\\Software\\Microsoft\\Office\\16.0\\PowerPoint\\Addins\\CameraRenamer.AddIn";

/// 即点即用（Click-to-Run，Office 365 / 2021 默认安装方式）的**虚拟注册表**。
///
/// C2R 版 Office 进程看到的 `HKLM\Software\...` 实际映射到
/// `HKLM\Software\Microsoft\Office\ClickToRun\REGISTRY\MACHINE\Software\...`。
/// 普通安装程序只写真实 HKLM/HKCU 时，Office 2021 x64（C2R）的「COM 加载项」对话框里
/// 根本看不到这一项；必须在这里也登记一份。
/// 三条分别对应：x64 Office、x86 Office（内层 WOW6432Node）、x86 Office（外层 WOW6432Node）。
#[cfg(windows)]
const COM_C2R_ADDIN_KEYS: &[&str] = &[
    "HKLM\\Software\\Microsoft\\Office\\ClickToRun\\REGISTRY\\MACHINE\\Software\\Microsoft\\Office\\PowerPoint\\Addins\\CameraRenamer.AddIn",
    "HKLM\\Software\\Microsoft\\Office\\ClickToRun\\REGISTRY\\MACHINE\\Software\\WOW6432Node\\Microsoft\\Office\\PowerPoint\\Addins\\CameraRenamer.AddIn",
    "HKLM\\Software\\WOW6432Node\\Microsoft\\Office\\ClickToRun\\REGISTRY\\MACHINE\\Software\\Microsoft\\Office\\PowerPoint\\Addins\\CameraRenamer.AddIn",
];

/// COM 加载项 DLL 的落地位置（64 位 / 32 位各一份）：
/// `%LOCALAPPDATA%\camera-renamer\addin\CameraRenamerAddIn{64,32}.dll`
#[cfg(windows)]
pub fn com_dll_paths() -> Option<(PathBuf, PathBuf)> {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    let dir = local.join("camera-renamer").join("addin");
    Some((
        dir.join("CameraRenamerAddIn64.dll"),
        dir.join("CameraRenamerAddIn32.dll"),
    ))
}

/// 当前 GUI 程序的路径（`ccr.exe` 调用时自动换成旁边的 `camera-renamer.exe`）。
#[cfg(windows)]
pub fn gui_exe_path() -> Option<PathBuf> {
    let cur = std::env::current_exe().ok()?;
    let name = cur
        .file_name()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if name == "ccr.exe" || name == "ccr" {
        let sibling = cur.with_file_name("camera-renamer.exe");
        if sibling.exists() {
            return Some(sibling);
        }
    }
    Some(cur)
}

#[cfg(windows)]
fn reg_cmd(args: &[&str]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let out = std::process::Command::new("reg")
        .args(args)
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

/// 写注册表，同时覆盖 64 位与 32 位视图（AnyCPU DLL 两个位数的 Office 都能载入）。
#[cfg(windows)]
fn reg_add_both(key: &str, value: Option<&str>, ty: &str, data: &str) -> Result<(), String> {
    let mut ok = 0usize;
    let mut last_err = String::new();
    for view in ["/reg:64", "/reg:32"] {
        let mut args = vec!["add", key];
        match value {
            Some(v) => args.extend(["/v", v]),
            None => args.push("/ve"),
        }
        args.extend(["/t", ty, "/d", data, "/f", view]);
        match reg_cmd(&args) {
            Ok(()) => ok += 1,
            Err(e) => last_err = e,
        }
    }
    if ok > 0 {
        Ok(())
    } else {
        Err(last_err)
    }
}

#[cfg(windows)]
fn reg_query_any(key: &str, name: &str) -> Option<String> {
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
    for line in text.lines() {
        let t = line.trim();
        if !t.starts_with(name) {
            continue;
        }
        let rest = t[name.len()..].trim_start();
        let mut parts = rest.split_whitespace();
        let _ty = parts.next()?;
        let val = parts.collect::<Vec<_>>().join(" ");
        if !val.is_empty() {
            return Some(val);
        }
    }
    None
}

/// 统计某个注册表键下有多少个值（`reg query` 输出里带 REG_ 的行）。
#[cfg(windows)]
fn reg_value_count(key: &str) -> usize {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    match std::process::Command::new("reg")
        .args(["query", key])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter(|l| l.contains("REG_"))
            .count(),
        _ => 0,
    }
}

#[cfg(windows)]
fn parse_dword(s: &str) -> u32 {
    let t = s.trim();
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u32::from_str_radix(h, 16).unwrap_or(0)
    } else {
        t.parse().unwrap_or(0)
    }
}

/// 让 COM 加载项始终能找到主程序（程序目录被挪动后，启动一次就会自动更新）。
#[cfg(windows)]
pub fn sync_com_exe_path() -> Result<(), String> {
    let exe = gui_exe_path().ok_or_else(|| "找不到程序路径".to_string())?;
    let s = exe.to_string_lossy().to_string();
    reg_add_both(
        "HKCU\\Software\\CameraRenamer",
        Some("ExePath"),
        "REG_SZ",
        &s,
    )?;
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let dir = PathBuf::from(local).join("camera-renamer").join("addin");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("exe-path.txt"), &s);
    }
    Ok(())
}

#[cfg(windows)]
pub fn com_user_installed() -> bool {
    let loaded = |key: &str| {
        reg_query_any(key, "LoadBehavior")
            .map(|v| parse_dword(&v) == 3)
            .unwrap_or(false)
    };
    loaded(COM_ADDIN_KEY)
}

#[cfg(windows)]
pub fn com_machine_installed() -> bool {
    let loaded = |key: &str| {
        reg_query_any(key, "LoadBehavior")
            .map(|v| parse_dword(&v) == 3)
            .unwrap_or(false)
    };
    loaded(COM_ADDIN_KEY_MACHINE)
}

#[cfg(windows)]
pub fn com_installed() -> bool {
    let Some((dll64, dll32)) = com_dll_paths() else {
        return false;
    };
    let ok = |p: &std::path::Path| {
        std::fs::metadata(p)
            .map(|m| m.len() > 4096)
            .unwrap_or(false)
    };
    if !ok(&dll64) || !ok(&dll32) {
        return false;
    }
    com_user_installed() || com_machine_installed()
}

/// 写单个注册表视图（`/reg:64` 或 `/reg:32`）
#[cfg(windows)]
fn reg_add_view(
    key: &str,
    value: Option<&str>,
    ty: &str,
    data: &str,
    view: &str,
) -> Result<(), String> {
    let mut args = vec!["add", key];
    match value {
        Some(v) => args.extend(["/v", v]),
        None => args.push("/ve"),
    }
    args.extend(["/t", ty, "/d", data, "/f", view]);
    reg_cmd(&args)
}

/// 在指定根键（`HKCU` / `HKLM`）与位数视图下写原生 COM 登记。
///
/// 原生 DLL 只需要 `InprocServer32 = DLL 绝对路径`，64 位视图指向 x64 DLL，
/// 32 位视图指向 x86 DLL；这里先删掉旧键，避免 .NET 时代残留的
/// `Class/Assembly/CodeBase` 值混在里面。
#[cfg(windows)]
fn write_com_class_at(
    clsid_key: &str,
    prog_key: &str,
    dll: &str,
    view: &str,
) -> Result<(), String> {
    let inproc_key = format!("{clsid_key}\\InprocServer32");

    let _ = reg_cmd(&["delete", clsid_key, "/f", view]);
    let _ = reg_cmd(&["delete", prog_key, "/f", view]);

    reg_add_view(
        prog_key,
        None,
        "REG_SZ",
        "相机照片工具 PowerPoint 加载项",
        view,
    )?;
    reg_add_view(prog_key, Some("CLSID"), "REG_SZ", COM_CLSID, view)?;
    reg_add_view(clsid_key, None, "REG_SZ", COM_PROG_ID, view)?;
    reg_add_view(clsid_key, Some("ProgId"), "REG_SZ", COM_PROG_ID, view)?;
    reg_add_view(&inproc_key, None, "REG_SZ", dll, view)?;
    reg_add_view(&inproc_key, Some("ThreadingModel"), "REG_SZ", "Both", view)?;
    Ok(())
}

#[cfg(windows)]
fn write_com_class(root: &str, dll: &str, view: &str) -> Result<(), String> {
    let clsid_key = format!("{root}\\Software\\Classes\\CLSID\\{COM_CLSID}");
    let prog_key = format!("{root}\\Software\\Classes\\{COM_PROG_ID}");
    write_com_class_at(&clsid_key, &prog_key, dll, view)
}

/// C2R 虚拟注册表里的 COM 类登记：Office 进程内看到的 `HKLM\Software\Classes`
/// 可能被映射到 `...\ClickToRun\REGISTRY\MACHINE\Software\Classes`，
/// 顺手写一份 x64/x86 的 InprocServer32，保证 PowerPoint 内部 CoCreateInstance 能命中。
#[cfg(windows)]
fn write_c2r_classes(dll64: &str, dll32: &str) -> Result<(), String> {
    let base = "HKLM\\Software\\Microsoft\\Office\\ClickToRun\\REGISTRY\\MACHINE\\Software";
    let variants = [
        (
            format!("{base}\\Classes\\CLSID\\{COM_CLSID}"),
            format!("{base}\\Classes\\{COM_PROG_ID}"),
            dll64,
        ),
        (
            format!("{base}\\Classes\\WOW6432Node\\CLSID\\{COM_CLSID}"),
            format!("{base}\\Classes\\WOW6432Node\\{COM_PROG_ID}"),
            dll32,
        ),
        (
            format!("{base}\\WOW6432Node\\Classes\\CLSID\\{COM_CLSID}"),
            format!("{base}\\WOW6432Node\\Classes\\{COM_PROG_ID}"),
            dll32,
        ),
    ];
    let mut last_err = String::new();
    for (clsid_key, prog_key, dll) in &variants {
        if let Err(e) = write_com_class_at(clsid_key, prog_key, dll, "/reg:64") {
            last_err = e;
        }
    }
    if last_err.is_empty() {
        Ok(())
    } else {
        Err(last_err)
    }
}

/// PowerShell 里实际实例化一次 COM 类，确认登记能被系统读到。
/// 失败通常会给出 0x80070002（找不到文件/登记不可见）或 0x80040154（类未注册）。
#[cfg(windows)]
pub fn com_activate_test() -> String {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let cls = COM_CLSID.trim_matches(|c| c == '{' || c == '}');
    let script = format!(
        "$ErrorActionPreference='Stop'; try {{ $t=[type]::GetTypeFromCLSID([guid]'{cls}'); $o=[Activator]::CreateInstance($t); Write-Output ('OK ' + $o.GetType().FullName) }} catch {{ Write-Output ('ERR 0x{{0:X8}}' -f $_.Exception.HResult) }}"
    );
    match std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(o) => {
            let s = String::from_utf8_lossy(&o.stdout);
            if let Some(l) = s.lines().find(|l| l.trim_start().starts_with("OK")) {
                format!("成功（{}）", l.trim_start().trim_start_matches("OK").trim())
            } else if let Some(l) = s.lines().find(|l| l.trim_start().starts_with("ERR")) {
                format!(
                    "失败（{}）",
                    l.trim_start().trim_start_matches("ERR").trim()
                )
            } else if o.status.success() {
                "成功".into()
            } else {
                format!("未返回结果（退出码 {:?}）", o.status.code())
            }
        }
        Err(e) => format!("无法执行自检：{e}"),
    }
}

#[cfg(windows)]
pub fn powerpoint_running() -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    match std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq POWERPNT.EXE", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(o) => String::from_utf8_lossy(&o.stdout)
            .to_ascii_uppercase()
            .contains("POWERPNT"),
        Err(_) => false,
    }
}

/// COM 加载项在 Addins 键下的 4 个标准值。
#[cfg(windows)]
fn addin_values() -> [(&'static str, &'static str, &'static str); 4] {
    [
        ("FriendlyName", "REG_SZ", "相机照片工具"),
        (
            "Description",
            "REG_SZ",
            "相机照片工具 PowerPoint 加载项：在功能区提供常驻的「相机照片工具」选项卡。",
        ),
        ("LoadBehavior", "REG_DWORD", "3"),
        ("CommandLineSafe", "REG_DWORD", "0"),
    ]
}

#[cfg(windows)]
fn write_addin_values_both(key: &str) -> Result<(), String> {
    let mut last_err = String::new();
    for (name, ty, data) in addin_values() {
        if let Err(e) = reg_add_both(key, Some(name), ty, data) {
            last_err = e;
        }
    }
    if last_err.is_empty() {
        Ok(())
    } else {
        Err(last_err)
    }
}

#[cfg(windows)]
fn write_addin_values_native(key: &str) -> Result<(), String> {
    let mut last_err = String::new();
    for (name, ty, data) in addin_values() {
        if let Err(e) = reg_add_view(key, Some(name), ty, data, "/reg:64") {
            last_err = e;
        }
    }
    if last_err.is_empty() {
        Ok(())
    } else {
        Err(last_err)
    }
}

/// 在指定根键下写 PowerPoint 的 Addins 键（LoadBehavior=3：启动时自动加载）。
#[cfg(windows)]
fn write_com_office_keys(root: &str) -> Result<(), String> {
    let key = format!("{root}\\Software\\Microsoft\\Office\\PowerPoint\\Addins\\{COM_PROG_ID}");

    // 清掉旧版误写到「PowerPoint 原生加载项」位置的键，否则「PowerPoint 加载项」对话框里
    // 会留一个位置空白的假条目，也容易被当成两套加载项。
    for wrong in [COM_ADDIN_WRONG_KEY, COM_ADDIN_WRONG_KEY_MACHINE] {
        let _ = reg_cmd(&["delete", wrong, "/f", "/reg:64"]);
        let _ = reg_cmd(&["delete", wrong, "/f", "/reg:32"]);
    }

    write_addin_values_both(&key)
}

/// 写 C2R（即点即用）虚拟注册表里的 Addins 登记。
/// 这是 Office 365 / 2021 真正读取 COM 加载项列表的位置。
#[cfg(windows)]
fn write_c2r_office_keys() -> Result<(), String> {
    let mut last_err = String::new();
    for key in COM_C2R_ADDIN_KEYS {
        if let Err(e) = write_addin_values_native(key) {
            last_err = e;
        }
    }
    if last_err.is_empty() {
        Ok(())
    } else {
        Err(last_err)
    }
}

/// 是否已在 C2R 虚拟注册表登记（LoadBehavior=3）。
#[cfg(windows)]
pub fn com_c2r_addin_installed() -> bool {
    COM_C2R_ADDIN_KEYS.iter().any(|key| {
        reg_query_any(key, "LoadBehavior")
            .map(|v| parse_dword(&v) == 3)
            .unwrap_or(false)
    })
}

/// 清掉 PowerPoint 可能留下的加载项禁用/崩溃记录。
/// 只要加载项曾失败过一次，PowerPoint 会把它记进 Resiliency 并从「COM 加载项」列表里隐藏；
/// 注册修好后这些记录不会自动消失，必须删掉才会重新加载。
#[cfg(windows)]
fn clear_powerpoint_resiliency() -> bool {
    let base = "HKCU\\Software\\Microsoft\\Office\\16.0\\PowerPoint\\Resiliency";
    let mut cleared = false;
    for sub in [
        "DisabledItems",
        "CrashingAddinList",
        "NotificationReminderAddinData",
        "AddInLoadTimes",
    ] {
        let key = format!("{base}\\{sub}");
        if reg_cmd(&["delete", &key, "/f"]).is_ok() {
            cleared = true;
        }
    }
    cleared
}

#[cfg(windows)]
fn write_dll(dll: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = dll.with_extension("dll.new");
    std::fs::write(&tmp, bytes).map_err(|e| format!("写插件 DLL 失败：{e}"))?;
    if dll.exists() {
        if let Err(e) = std::fs::remove_file(dll) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("无法覆盖插件 DLL（请先完全退出 PowerPoint）：{e}"));
        }
    }
    if let Err(e) = std::fs::rename(&tmp, dll) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("放置插件 DLL 失败：{e}"));
    }
    Ok(())
}

#[cfg(windows)]
pub fn install_com() -> Result<String, String> {
    if COM_DLL64_BYTES.is_empty() || COM_DLL32_BYTES.is_empty() {
        return Err("这个构建没有内置 COM 插件（请使用 Windows 发布包）".into());
    }
    let (dll64, dll32) =
        com_dll_paths().ok_or_else(|| "找不到 %LOCALAPPDATA%，无法定位安装目录".to_string())?;
    if let Some(dir) = dll64.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("无法创建 {}：{e}", dir.display()))?;
    }
    write_dll(&dll64, COM_DLL64_BYTES)?;
    write_dll(&dll32, COM_DLL32_BYTES)?;

    sync_com_exe_path()?;

    let s64 = dll64.to_string_lossy().to_string();
    let s32 = dll32.to_string_lossy().to_string();

    // 当前用户登记：普通权限就能写，普通权限运行的 PowerPoint 读这份。
    let user_ok = write_com_class("HKCU", &s64, "/reg:64").is_ok()
        && write_com_class("HKCU", &s32, "/reg:32").is_ok()
        && write_com_office_keys("HKCU").is_ok();

    // 本机登记：Windows 规定高完整性（管理员）进程会忽略 HKCU 的 COM 配置，只认 HKLM。
    // UAC 关闭的机器、或右键「以管理员身份运行」PowerPoint 时靠这一份；无权限时忽略。
    let machine_core_ok = write_com_class("HKLM", &s64, "/reg:64").is_ok()
        && write_com_class("HKLM", &s32, "/reg:32").is_ok()
        && write_com_office_keys("HKLM").is_ok();
    // C2R（即点即用）Office 的虚拟注册表是另一份 HKLM 视图，必须同时写：
    // Office 2021 x64 实际只从 `ClickToRun\REGISTRY\MACHINE\...` 读 COM 加载项列表。
    let c2r_ok =
        machine_core_ok && write_c2r_office_keys().is_ok() && write_c2r_classes(&s64, &s32).is_ok();
    let machine_ok = machine_core_ok && c2r_ok;

    if !user_ok && !machine_ok {
        return Err("写 COM 登记失败（HKCU 与 HKLM 都没写进去）".into());
    }

    // 之前加载失败过的记录会让 PowerPoint 把加载项直接隐藏，重装时一并清掉。
    let resiliency_cleared = clear_powerpoint_resiliency();

    // 清掉旧版 .NET 加载项留下的 DLL
    if let Some(dir) = dll64.parent() {
        let _ = std::fs::remove_file(dir.join("CameraRenamer.AddIn.dll"));
    }

    // 旧版 Web 加载项如果还登记着，会在「加载项」下拉里多出一个重复入口，顺手撤掉登记。
    // 清单文件本身保留，随时可以用 `ccr addin install` 装回来做退路。
    let _ = reg_cmd(&["delete", DEVELOPER_KEY, "/v", ADDIN_ID, "/f"]);
    if let Some(wef) = wef_dir() {
        let _ = std::fs::remove_dir_all(wef.join(ADDIN_ID));
    }

    let activation = com_activate_test();
    let dir = dll64
        .parent()
        .map(|d| d.display().to_string())
        .unwrap_or_default();
    let restart = if powerpoint_running() {
        "⚠ PowerPoint 正在运行：请完全退出（任务管理器确认 POWERPNT.EXE 已结束）再重新打开"
    } else {
        "完全退出 PowerPoint 再打开：功能区顶部会出现「相机照片工具」选项卡"
    };

    let mut msg = vec![
        format!("COM 加载项 DLL 已放到 {dir}（64/32 位各一份）"),
        if machine_ok {
            "已写入 PowerPoint 加载项登记（当前用户 + 本机 HKLM + 即点即用 C2R 虚拟登记，32/64 位视图）".into()
        } else if machine_core_ok {
            "已写入本机 HKLM 登记，但 C2R 虚拟登记写入失败；请以管理员身份重新运行一次安装".into()
        } else {
            "已写入 PowerPoint 加载项登记（仅当前用户，不需要管理员）".into()
        },
        format!("COM 激活自检：{activation}"),
        "已撤掉旧版网页面板的侧载登记，避免「加载项」菜单里出现重复入口".into(),
    ];
    if resiliency_cleared {
        msg.push("已清除 PowerPoint 旧的加载项禁用/崩溃记录".into());
    }
    msg.push(restart.into());
    Ok(msg.join("\n"))
}

#[cfg(windows)]
pub fn uninstall_com() -> Result<String, String> {
    let mut notes: Vec<String> = Vec::new();
    for root in ["HKCU", "HKLM"] {
        for key in [
            format!("{root}\\Software\\Microsoft\\Office\\16.0\\PowerPoint\\Addins\\{COM_PROG_ID}"),
            format!("{root}\\Software\\Microsoft\\Office\\PowerPoint\\Addins\\{COM_PROG_ID}"),
        ] {
            let _ = reg_cmd(&["delete", key.as_str(), "/f", "/reg:64"]);
            let _ = reg_cmd(&["delete", key.as_str(), "/f", "/reg:32"]);
        }
        for view in ["/reg:64", "/reg:32"] {
            let clsid = format!("{root}\\Software\\Classes\\CLSID\\{COM_CLSID}");
            let prog = format!("{root}\\Software\\Classes\\{COM_PROG_ID}");
            let _ = reg_cmd(&["delete", clsid.as_str(), "/f", view]);
            let _ = reg_cmd(&["delete", prog.as_str(), "/f", view]);
        }
    }
    // C2R（即点即用）虚拟注册表里的 Addins 与 COM 类登记
    for key in COM_C2R_ADDIN_KEYS {
        let _ = reg_cmd(&["delete", key, "/f", "/reg:64"]);
    }
    let c2r_base = "HKLM\\Software\\Microsoft\\Office\\ClickToRun\\REGISTRY\\MACHINE\\Software";
    for key in [
        format!("{c2r_base}\\Classes\\CLSID\\{COM_CLSID}"),
        format!("{c2r_base}\\Classes\\{COM_PROG_ID}"),
        format!("{c2r_base}\\Classes\\WOW6432Node\\CLSID\\{COM_CLSID}"),
        format!("{c2r_base}\\Classes\\WOW6432Node\\{COM_PROG_ID}"),
        format!("{c2r_base}\\WOW6432Node\\Classes\\CLSID\\{COM_CLSID}"),
        format!("{c2r_base}\\WOW6432Node\\Classes\\{COM_PROG_ID}"),
    ] {
        let _ = reg_cmd(&["delete", key.as_str(), "/f", "/reg:64"]);
    }
    // 清掉安装时记下的主程序路径
    let _ = reg_cmd(&[
        "delete",
        "HKCU\\Software\\CameraRenamer",
        "/v",
        "ExePath",
        "/f",
    ]);
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let _ = std::fs::remove_file(
            PathBuf::from(local)
                .join("camera-renamer")
                .join("addin")
                .join("exe-path.txt"),
        );
    }
    if let Some((dll64, dll32)) = com_dll_paths() {
        let mut removed = false;
        let mut locked = false;
        for dll in [dll64, dll32] {
            if dll.exists() {
                match std::fs::remove_file(&dll) {
                    Ok(()) => removed = true,
                    Err(_) => locked = true,
                }
            }
        }
        if locked {
            notes.push("插件 DLL 正被 PowerPoint 占用，完全退出 PowerPoint 后会自动清理".into());
        } else if removed {
            notes.push("已删除插件 DLL".into());
        }
    }
    // 顺手清理旧版 .NET DLL
    if let Some(dir) = com_dll_paths().and_then(|(a, _)| a.parent().map(|d| d.to_path_buf())) {
        let _ = std::fs::remove_file(dir.join("CameraRenamer.AddIn.dll"));
    }
    notes.push("已卸载「相机照片工具」COM 加载项，重启 PowerPoint 生效".into());
    if com_machine_installed() {
        notes.push("本机登记（HKLM）还在：请以管理员身份再执行一次卸载".into());
    }
    Ok(notes.join("\n"))
}

/// 程序更新后，如果 COM 插件已安装，自动把新版 DLL 同步到磁盘（下次启动 PowerPoint 生效）。
#[cfg(windows)]
pub fn refresh_com_if_installed() -> Option<String> {
    if COM_DLL64_BYTES.is_empty() || COM_DLL32_BYTES.is_empty() || !com_installed() {
        return None;
    }
    let (dll64, dll32) = com_dll_paths()?;
    let stale =
        |p: &std::path::Path, bytes: &[u8]| std::fs::read(p).map(|b| b != bytes).unwrap_or(true);
    if !stale(&dll64, COM_DLL64_BYTES) && !stale(&dll32, COM_DLL32_BYTES) {
        return None;
    }
    if write_dll(&dll64, COM_DLL64_BYTES).is_ok() && write_dll(&dll32, COM_DLL32_BYTES).is_ok() {
        Some("已同步更新 PowerPoint 插件 DLL（重启 PowerPoint 生效）".into())
    } else {
        None
    }
}

#[cfg(not(windows))]
pub fn com_installed() -> bool {
    false
}

#[cfg(not(windows))]
pub fn install_com() -> Result<String, String> {
    Err("COM 加载项只支持 Windows 版 PowerPoint".into())
}

#[cfg(not(windows))]
pub fn uninstall_com() -> Result<String, String> {
    Err("COM 加载项只支持 Windows 版 PowerPoint".into())
}

#[cfg(not(windows))]
pub fn refresh_com_if_installed() -> Option<String> {
    None
}

#[cfg(not(windows))]
pub fn sync_com_exe_path() -> Result<(), String> {
    Ok(())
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

    #[test]
    fn com_ids_match_native_source() {
        let src = include_str!("../../../addin-com/CameraRenamerAddIn.c");
        assert!(
            src.contains("0xA3E5C0D4, 0x7B61, 0x4E8A"),
            "CameraRenamerAddIn.c 的 CLSID 与 COM_CLSID 不一致"
        );
        assert!(
            src.contains(super::COM_PROG_ID),
            "CameraRenamerAddIn.c 的 ProgId 与 COM_PROG_ID 不一致"
        );
    }

    #[test]
    fn com_ribbon_has_custom_tab() {
        let src = include_str!("../../../addin-com/CameraRenamerAddIn.c");
        assert!(src.contains("CameraRenamerTab"));
        assert!(src.contains("相机照片工具"));
        assert!(src.contains("OnImportPresentation"));
    }
}
