//! 文件系统小工具：带 mtime 保留 + 写盘刷新的复制、体积格式化、时间戳。

use std::io;
use std::path::Path;

/// 复制文件，保留修改时间；Windows 上额外 `FlushFileBuffers`，
/// 避免用户看到「完成」就把卡拔掉、结果照片是半截的。
pub fn copy_preserve(src: &Path, dst: &Path) -> io::Result<u64> {
    let bytes = std::fs::copy(src, dst)?;
    if let Ok(meta) = std::fs::metadata(src) {
        if let Ok(mtime) = meta.modified() {
            let times = std::fs::FileTimes::new().set_modified(mtime);
            let _ = std::fs::set_times(dst, times);
        }
    }
    #[cfg(windows)]
    {
        if let Ok(f) = std::fs::OpenOptions::new().write(true).open(dst) {
            let _ = f.sync_all();
        }
    }
    Ok(bytes)
}

/// `12.3 KB` / `1.45 MB`，与原实现一致。
pub fn human_size(n: u64) -> String {
    let kb = n as f64 / 1024.0;
    if kb < 1024.0 {
        format!("{kb:.1} KB")
    } else {
        format!("{:.2} MB", kb / 1024.0)
    }
}

pub fn ensure_dir(p: &Path) -> io::Result<()> {
    if p.as_os_str().is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(p)
}

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// `20261211_223045`（本地时间，拿不到本地时间时退化成 UTC）
pub fn timestamp() -> String {
    let (y, mo, d, h, mi, s) = local_now();
    let _ = WEEKDAYS;
    format!("{y:04}{mo:02}{d:02}_{h:02}{mi:02}{s:02}")
}

#[cfg(windows)]
fn local_now() -> (i32, u32, u32, u32, u32, u32) {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut st) };
    (
        st.wYear as i32,
        st.wMonth as u32,
        st.wDay as u32,
        st.wHour as u32,
        st.wMinute as u32,
        st.wSecond as u32,
    )
}

#[cfg(not(windows))]
fn local_now() -> (i32, u32, u32, u32, u32, u32) {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Howard Hinnant 的 civil_from_days
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (
        y as i32,
        m as u32,
        d as u32,
        (rem / 3600) as u32,
        ((rem % 3600) / 60) as u32,
        (rem % 60) as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(human_size(2048), "2.0 KB");
        assert_eq!(human_size(5 * 1024 * 1024), "5.00 MB");
    }

    #[test]
    fn stamp_shape() {
        let s = timestamp();
        assert_eq!(s.len(), 15);
        assert!(s.chars().all(|c| c.is_ascii_digit() || c == '_'));
    }
}
