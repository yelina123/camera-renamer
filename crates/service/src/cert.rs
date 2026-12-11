//! 本地 HTTPS 用的自签名证书。
//!
//! Office 插件页面必须跑在 https 下，所以第一次启动时自己签一张
//! `CN=camera-renamer local`、SAN 含 `localhost` 与 `127.0.0.1` 的证书，
//! 存放在 `~/.camera_renamer/`，之后一直复用。

use std::net::IpAddr;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use rcgen::{CertificateParams, DistinguishedName, DnType, KeyPair, SanType};

/// 证书超过这个年龄就重签一张（浏览器对有效期越来越挑剔）
const MAX_AGE: Duration = Duration::from_secs(60 * 60 * 24 * 300);

pub fn cert_dir() -> PathBuf {
    #[cfg(windows)]
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME").map(PathBuf::from);

    home.or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".camera_renamer")
}

pub fn cert_path() -> PathBuf {
    cert_dir().join("cert.pem")
}

/// 返回 (证书文件路径, 证书 PEM, 私钥 PEM)
pub fn ensure_cert() -> Result<(PathBuf, Vec<u8>, Vec<u8>), String> {
    let dir = cert_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let cert_file = dir.join("cert.pem");
    let key_file = dir.join("key.pem");

    if let (Ok(cert), Ok(key)) = (std::fs::read(&cert_file), std::fs::read(&key_file)) {
        let fresh = std::fs::metadata(&cert_file)
            .and_then(|m| m.modified())
            .map(|t| {
                SystemTime::now()
                    .duration_since(t)
                    .map(|age| age < MAX_AGE)
                    .unwrap_or(false)
            })
            .unwrap_or(false);
        if fresh && !cert.is_empty() && !key.is_empty() {
            return Ok((cert_file, cert, key));
        }
    }

    let (cert_pem, key_pem) = generate()?;
    std::fs::write(&cert_file, &cert_pem).map_err(|e| e.to_string())?;
    std::fs::write(&key_file, &key_pem).map_err(|e| e.to_string())?;
    Ok((cert_file, cert_pem.into_bytes(), key_pem.into_bytes()))
}

fn generate() -> Result<(String, String), String> {
    let mut params =
        CertificateParams::new(vec!["localhost".to_string()]).map_err(|e| e.to_string())?;
    params
        .subject_alt_names
        .push(SanType::IpAddress(IpAddr::from([127, 0, 0, 1])));
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, "camera-renamer local");
    dn.push(DnType::OrganizationName, "camera-renamer");
    params.distinguished_name = dn;

    let key = KeyPair::generate().map_err(|e| e.to_string())?;
    let cert = params.self_signed(&key).map_err(|e| e.to_string())?;
    Ok((cert.pem(), key.serialize_pem()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn generates_pem() {
        let (cert, key) = super::generate().unwrap();
        assert!(cert.contains("BEGIN CERTIFICATE"));
        assert!(key.contains("PRIVATE KEY"));
    }
}
