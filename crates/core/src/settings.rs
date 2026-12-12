//! 设置持久化。文件位置与旧版兼容：`~/.camera_renamer_settings.json`，
//! 老用户升级后前缀、目录、备份开关都还在。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::importer::Conflict;
use crate::naming::Rule;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutMode {
    /// 复制到新目录
    Copy,
    /// 原地重命名
    InPlace,
    /// 直接导入相机
    Camera,
}

impl OutMode {
    pub fn as_str(self) -> &'static str {
        match self {
            OutMode::Copy => "copy",
            OutMode::InPlace => "inplace",
            OutMode::Camera => "camera",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "camera" => OutMode::Camera,
            "inplace" => OutMode::InPlace,
            _ => OutMode::Copy,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            OutMode::Copy => "复制到新目录",
            OutMode::InPlace => "原地重命名",
            OutMode::Camera => "直接导入相机",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OutSettings {
    pub mode: String,
    pub dir: String,
    pub conflict: u8,
}

impl Default for OutSettings {
    fn default() -> Self {
        Self {
            mode: "copy".into(),
            dir: String::new(),
            conflict: 0,
        }
    }
}

impl OutSettings {
    pub fn mode(&self) -> OutMode {
        OutMode::from_str(&self.mode)
    }
    pub fn conflict_policy(&self) -> Conflict {
        Conflict::from_u8(self.conflict)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ReplaceSettings {
    pub backup: bool,
    pub backup_dir: String,
}

impl Default for ReplaceSettings {
    fn default() -> Self {
        Self {
            backup: false,
            backup_dir: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSettings {
    pub w: u32,
    pub h: u32,
    pub max: bool,
}

/// PPT 插件（本地服务）相关设置
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AddinSettings {
    /// GUI 启动时顺带开本地服务
    pub enabled: bool,
    /// https 端口，插件页面 + API 都走这里
    pub https_port: u16,
    /// 纯 http 端口，给命令行 / 调试用
    pub http_port: u16,
    /// 随 Windows 启动后台服务（安装插件时自动打开）
    pub autostart: bool,
}

impl Default for AddinSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            https_port: 8766,
            http_port: 8765,
            autostart: false,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub rename: Rule,
    pub rename_out: OutSettings,
    pub replace: ReplaceSettings,
    pub window: WindowSettings,
    pub addin: AddinSettings,
}

pub fn settings_path() -> PathBuf {
    #[cfg(windows)]
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME").map(PathBuf::from);

    home.or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".camera_renamer_settings.json")
}

/// 读设置：文件不存在 / 解析失败都退回默认值，绝不因为设置坏了打不开程序。
pub fn load() -> Settings {
    load_from(&settings_path())
}

pub fn load_from(path: &std::path::Path) -> Settings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
        .map(|mut s| {
            // 端口被别人占过之后用户可能手改成 0，兜一下
            if s.addin.https_port == 0 {
                s.addin.https_port = 8766;
            }
            if s.addin.http_port == 0 {
                s.addin.http_port = 8765;
            }
            s
        })
        .unwrap_or_default()
}

impl Settings {
    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&settings_path())
    }

    pub fn save_to(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text = serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into());
        std::fs::write(path, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut s = Settings::default();
        s.rename.prefix = "DSC_".into();
        s.rename_out.dir = "D:\\out".into();
        s.rename_out.mode = "camera".into();
        s.replace.backup = true;
        let text = serde_json::to_string_pretty(&s).unwrap();
        let back: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(back.rename.prefix, "DSC_");
        assert_eq!(back.rename_out.mode(), OutMode::Camera);
        assert!(back.replace.backup);
        assert_eq!(back.addin.https_port, 8766);
    }

    #[test]
    fn tolerates_missing_and_broken() {
        let d = std::env::temp_dir().join(format!("ccr_cfg_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("x.json");
        assert_eq!(load_from(&p).rename.start, 1);

        std::fs::write(&p, "{ not json").unwrap();
        assert_eq!(load_from(&p).rename.digits, 3);

        // 只写一部分字段也要能读
        std::fs::write(&p, r#"{"rename":{"prefix":"100_"}}"#).unwrap();
        let s = load_from(&p);
        assert_eq!(s.rename.prefix, "100_");
        assert!(s.rename.zfill);
        let _ = std::fs::remove_dir_all(&d);
    }
}
