//! 相机存储卡识别。
//!
//! 典型结构：`E:\DCIM\100MEDIA\100_0128.jpeg`
//! 也兼容 `100CANON` / `100MSDCF` / `100APPLE` 这类写法。

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::naming::{ext_lower, is_image, is_image_ext};

/// 识别到的相机媒体目录。
#[derive(Clone, Debug)]
pub struct CameraInfo {
    /// 媒体目录，如 `E:\DCIM\100MEDIA`
    pub root: PathBuf,
    /// 盘符 / 挂载点，如 `E:\`
    pub drive: String,
    /// 目录名，如 `100MEDIA`
    pub folder: String,
    /// 文件名前缀，如 `100_`
    pub prefix: String,
    /// 编号位数，如 4
    pub digits: usize,
    /// 卡里已有的最大编号
    pub last_num: u32,
    /// 该目录里的图片数量
    pub count: usize,
    /// 最后一支文件名
    pub last_file: String,
    /// 该目录使用的扩展名（带点，原大小写）
    pub ext: String,
    /// 目录修改时间，用于在多个子目录里挑「最近在用的那个」
    pub mtime: SystemTime,
}

impl CameraInfo {
    pub fn next_num(&self) -> u32 {
        self.last_num.saturating_add(1)
    }

    /// 下一号是否撑破位数（相机多半会拒收）
    pub fn overflow(&self) -> bool {
        (self.next_num() as u64) >= 10u64.pow(self.digits.max(1) as u32)
    }

    pub fn next_name(&self) -> String {
        format!(
            "{}{:0width$}{}",
            self.prefix,
            self.next_num(),
            self.ext,
            width = self.digits.max(1)
        )
    }

    /// `E:\DCIM\100MEDIA`
    pub fn target(&self) -> String {
        format!(
            "{}{}DCIM{}{}",
            self.drive,
            std::path::MAIN_SEPARATOR,
            std::path::MAIN_SEPARATOR,
            self.folder
        )
    }

    /// 一行摘要，给 UI 用
    pub fn summary(&self) -> String {
        format!(
            "{}  ·  DCIM\\{}  ·  已有 {} 张，最后一张 {}",
            self.drive, self.folder, self.count, self.last_file
        )
    }
}

/// `100MEDIA` / `101CANON`：3 位数字 + 若干字母
pub fn is_media_dir(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() >= 4
        && b[..3].iter().all(|c| c.is_ascii_digit())
        && b[3..].iter().all(|c| c.is_ascii_alphabetic())
}

/// 拆相机文件名：`100_0128.jpeg` → (前缀 `100_`, 数字串 `0128`, 编号 128, 扩展名 `.jpeg`)
pub fn split_cam_name(name: &str) -> Option<(String, String, u32, String)> {
    let path = Path::new(name);
    let ext = path.extension().and_then(|e| e.to_str())?;
    if ext.is_empty() || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    let chars: Vec<char> = stem.chars().collect();
    let mut i = chars.len();
    while i > 0 && chars[i - 1].is_ascii_digit() {
        i -= 1;
    }
    if i == chars.len() {
        return None; // 结尾没数字，不是相机起的名字
    }
    let digits: String = chars[i..].iter().collect();
    let prefix: String = chars[..i].iter().collect();
    let num: u32 = digits.parse().ok()?;
    Some((prefix, digits, num, format!(".{ext}")))
}

/// 枚举候选根目录（盘符 / 挂载点）。
pub fn drive_roots(explicit: Option<&[PathBuf]>) -> Vec<PathBuf> {
    if let Some(list) = explicit {
        return list.to_vec();
    }
    let mut out = Vec::new();

    #[cfg(windows)]
    {
        // SAFETY: GetLogicalDrives 无参数、无副作用
        let mask = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
        for i in 0..26u32 {
            if mask & (1 << i) != 0 {
                let letter = (b'A' + i as u8) as char;
                out.push(PathBuf::from(format!("{letter}:\\")));
            }
        }
    }

    #[cfg(not(windows))]
    {
        // 测试与 macOS / Linux 用：显式环境变量优先
        if let Ok(p) = std::env::var("CAMERA_TEST_ROOT") {
            if !p.is_empty() {
                out.push(PathBuf::from(p));
            }
        }
        for base in ["/Volumes", "/media", "/run/media"] {
            if let Ok(rd) = std::fs::read_dir(base) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        out.push(p.clone());
                        // /media/<user>/<disk> 这种再下钻一层
                        if base != "/Volumes" {
                            if let Ok(rd2) = std::fs::read_dir(&p) {
                                for e2 in rd2.flatten() {
                                    if e2.path().is_dir() {
                                        out.push(e2.path());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    out
}

/// 找一个目录里的 DCIM 子目录（大小写不敏感）。
fn dcim_of(root: &Path) -> Option<PathBuf> {
    let rd = std::fs::read_dir(root).ok()?;
    for e in rd.flatten() {
        if e.file_name().to_string_lossy().eq_ignore_ascii_case("DCIM") && e.path().is_dir() {
            return Some(e.path());
        }
    }
    None
}

fn analyze_media_dir(path: &Path, drive: &str, folder: &str) -> Option<CameraInfo> {
    let rd = std::fs::read_dir(path).ok()?;
    let mut count = 0usize;
    let mut best: Option<(u32, String, usize, String, String)> = None;

    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !is_image(Path::new(&name)) {
            continue;
        }
        let Some((prefix, digits, num, ext)) = split_cam_name(&name) else {
            continue;
        };
        count += 1;
        let better = match &best {
            None => true,
            Some(b) => num > b.0,
        };
        if better {
            best = Some((num, prefix, digits.len(), ext, name));
        }
    }

    let (num, prefix, digits, ext, fname) = best?;
    let mtime = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);

    Some(CameraInfo {
        root: path.to_path_buf(),
        drive: drive.to_string(),
        folder: folder.to_string(),
        prefix,
        digits,
        last_num: num,
        count,
        last_file: fname,
        ext,
        mtime,
    })
}

/// 扫描所有盘符，返回识别到的相机媒体目录（每个盘符取最近使用的一个）。
pub fn scan_cameras(explicit: Option<&[PathBuf]>) -> Vec<CameraInfo> {
    let mut found = Vec::new();
    for drive in drive_roots(explicit) {
        let Some(dcim) = dcim_of(&drive) else {
            continue;
        };
        let Ok(rd) = std::fs::read_dir(&dcim) else {
            continue;
        };
        let mut subs: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_dir()
                    && p.file_name()
                        .map(|n| is_media_dir(&n.to_string_lossy()))
                        .unwrap_or(false)
            })
            .collect();
        subs.sort();

        let drive_str = drive.to_string_lossy().to_string();
        let mut best: Option<CameraInfo> = None;
        for sub in subs {
            let folder = sub.file_name().unwrap().to_string_lossy().to_string();
            let Some(info) = analyze_media_dir(&sub, &drive_str, &folder) else {
                continue;
            };
            let better = match &best {
                None => true,
                // 相机换号后会新建 101MEDIA：取最近改动 + 文件最多 + 编号最大的
                Some(b) => (info.mtime, info.count, info.last_num) > (b.mtime, b.count, b.last_num),
            };
            if better {
                best = Some(info);
            }
        }
        if let Some(b) = best {
            found.push(b);
        }
    }
    found
}

/// 把一个已经确定的目录尽量当成相机媒体目录解析（PPT 插件 / 手动指定目录导入时用）。
/// 若目录本身不是 `100MEDIA` 这种结构，则按目录里现有图片推断前缀与编号。
pub fn camera_from_dir(dir: &Path) -> Option<CameraInfo> {
    let folder = dir.file_name()?.to_string_lossy().to_string();
    let drive = dir
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default()
        + &std::path::MAIN_SEPARATOR.to_string();
    analyze_media_dir(dir, &drive, &folder)
}

/// 在空卡上补出 `DCIM\100MEDIA`（相机自己也会这么建）。
pub fn ensure_media_dir(root: &Path) -> std::io::Result<PathBuf> {
    let dcim = root.join("DCIM");
    std::fs::create_dir_all(&dcim)?;
    let media = dcim.join("100MEDIA");
    std::fs::create_dir_all(&media)?;
    Ok(media)
}

/// 目标目录是否可写（插了只读卡 / 写保护开关时提前报错）。
pub fn is_writable(dir: &Path) -> bool {
    let probe = dir.join(".ccr_write_test");
    match std::fs::write(&probe, b"1") {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// 剩余空间（字节），拿不到时返回 None。
#[cfg(windows)]
pub fn free_space(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut wide: Vec<u16> = dir.as_os_str().encode_wide().collect();
    wide.push(0);
    let mut free: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut free as *mut u64,
        )
    };
    if ok != 0 {
        Some(free)
    } else {
        None
    }
}

#[cfg(not(windows))]
pub fn free_space(_dir: &Path) -> Option<u64> {
    None
}

/// 判断扩展名是否属于「相机认得的图片」（给导入环节拦截非法文件）
pub fn is_importable(path: &Path) -> bool {
    let e = ext_lower(path);
    is_image_ext(&e)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_dir_names() {
        assert!(is_media_dir("100MEDIA"));
        assert!(is_media_dir("101CANON"));
        assert!(is_media_dir("100MSDCF"));
        assert!(
            is_media_dir("100MEDIAs"),
            "正则允许结尾多写字母，与原实现一致"
        );
        assert!(!is_media_dir("10MEDIA"));
        assert!(!is_media_dir("MEDIA"));
    }

    #[test]
    fn cam_names() {
        assert_eq!(
            split_cam_name("100_0128.jpeg"),
            Some(("100_".into(), "0128".into(), 128, ".jpeg".into()))
        );
        assert_eq!(
            split_cam_name("DSC00001.JPG"),
            Some(("DSC".into(), "00001".into(), 1, ".JPG".into()))
        );
        assert_eq!(
            split_cam_name("IMG_1234.JPG"),
            Some(("IMG_".into(), "1234".into(), 1234, ".JPG".into()))
        );
        assert_eq!(split_cam_name("readme.txt"), None);
        assert_eq!(split_cam_name("nophoto.jpg"), None);
    }
}
