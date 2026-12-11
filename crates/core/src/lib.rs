//! 相机照片工具的核心逻辑层。
//!
//! 与界面完全解耦：GUI、命令行、PPT 插件服务都调用这里，保证三条入口行为一致。
//!
//! ```
//! use ccr_core::{camera, naming::{Rule, SortKey}};
//!
//! // 扫描相机卡
//! for cam in camera::scan_cameras(None) {
//!     println!("{} → 下一张 {}", cam.summary(), cam.next_name());
//! }
//!
//! // 生成命名规则下的新名字
//! let rule = Rule { prefix: "DSC_".into(), start: 1, ..Default::default() };
//! assert_eq!(rule.name_at(0, ".jpg"), "DSC_001.jpg");
//! ```

pub mod camera;
pub mod fsutil;
pub mod importer;
pub mod naming;
pub mod quick;
pub mod settings;

pub use camera::CameraInfo;
pub use importer::{Conflict, Report};
pub use naming::{FileItem, Rule, SortKey};

/// 应用名（窗口标题、插件提示共用）
pub const APP_NAME: &str = "相机照片工具";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_URL: &str = "https://github.com/yelina123/camera-renamer";
