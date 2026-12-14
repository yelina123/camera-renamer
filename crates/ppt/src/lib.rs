//! 把 `.pptx` 拆成一张张图片。
//!
//! 两条路，按可用性自动挑：
//! 1. **本机 PowerPoint**（Windows，COM 自动化）→ 保真度最高，用的是你正在用的那份 Office
//! 2. **LibreOffice**（装了 soffice + pdftoppm 就行）→ 跨平台兜底
//!
//! 插件正常走的是第三条、也是最快的一条：PowerPoint 自己把每页渲染成 PNG 传过来，
//! 这个 crate 只是「没装插件 / 老版本 Office」时的退路。

use std::path::{Path, PathBuf};
use std::process::Command;

use ccr_core::naming::natural_cmp;

#[derive(Clone, Debug)]
pub struct Converted {
    pub dir: PathBuf,
    /// 按幻灯片顺序排好的图片
    pub files: Vec<PathBuf>,
    pub engine: &'static str,
}

/// 转换并返回图片列表（已按页序排好）。
pub fn convert(pptx: &Path, out_dir: &Path, width: u32) -> Result<Converted, String> {
    if !pptx.is_file() {
        return Err(format!("找不到文件：{}", pptx.display()));
    }
    std::fs::create_dir_all(out_dir).map_err(|e| format!("无法创建临时目录：{e}"))?;

    let mut errors: Vec<String> = Vec::new();

    #[cfg(windows)]
    {
        match convert_powerpoint(pptx, out_dir, width) {
            Ok(_) => {
                let files = collect(out_dir);
                if !files.is_empty() {
                    return Ok(Converted {
                        dir: out_dir.to_path_buf(),
                        files,
                        engine: "PowerPoint",
                    });
                }
                errors.push("PowerPoint 导出后没有找到图片".into());
            }
            Err(e) => errors.push(format!("PowerPoint：{e}")),
        }
    }

    match convert_libreoffice(pptx, out_dir, width) {
        Ok(_) => {
            let files = collect(out_dir);
            if !files.is_empty() {
                return Ok(Converted {
                    dir: out_dir.to_path_buf(),
                    files,
                    engine: "LibreOffice",
                });
            }
            errors.push("LibreOffice 导出后没有找到图片".into());
        }
        Err(e) => errors.push(format!("LibreOffice：{e}")),
    }

    Err(errors.join("\n"))
}

fn collect(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .map(|e| {
                            let e = e.to_ascii_lowercase();
                            e == "jpg" || e == "jpeg" || e == "png"
                        })
                        .unwrap_or(false)
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort_by(|a, b| {
        natural_cmp(
            &a.file_name().unwrap_or_default().to_string_lossy(),
            &b.file_name().unwrap_or_default().to_string_lossy(),
        )
    });
    files
}

// ---------------------------------------------------------------------------
// PowerPoint COM
// ---------------------------------------------------------------------------

#[cfg(windows)]
const PS_SCRIPT: &str = r#"param(
  [Parameter(Mandatory=$true)][string]$Pptx,
  [Parameter(Mandatory=$true)][string]$Out,
  [int]$Width = 1920
)
$ErrorActionPreference = 'Stop'
# PowerPoint 只允许一个实例：如果用户正开着 PowerPoint，这里会连到那个实例上。
# 这种情况下只关掉临时演示文稿，绝不调用 Quit——否则会把用户正在编辑的 PPT 关掉。
$had = @(Get-Process POWERPNT -ErrorAction SilentlyContinue).Count -gt 0
$app = $null
$pres = $null
try {
  if (-not (Test-Path -LiteralPath $Out)) { New-Item -ItemType Directory -Path $Out | Out-Null }
  $app = New-Object -ComObject PowerPoint.Application
  $pres = $app.Presentations.Open($Pptx, $true, $false, $false)
  $pres.Export($Out, "JPG", $Width, 0)
  Write-Output "OK"
}
finally {
  if ($pres -ne $null) { try { $pres.Close() } catch { } }
  if (-not $had -and $app -ne $null) { try { $app.Quit() } catch { } }
  if ($app -ne $null) { try { [System.Runtime.InteropServices.Marshal]::ReleaseComObject($app) | Out-Null } catch { } }
}
"#;

#[cfg(windows)]
fn convert_powerpoint(pptx: &Path, out_dir: &Path, width: u32) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let script = std::env::temp_dir().join("ccr_export_slides.ps1");
    // PowerShell 5.1 把无 BOM 的 UTF-8 当 ANSI 读，脚本本身是纯 ASCII，
    // 所有路径都从命令行参数进来，绕开编码坑
    let body = PS_SCRIPT.replace('\n', "\r\n");
    std::fs::write(&script, body).map_err(|e| e.to_string())?;

    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script)
        .arg("-Pptx")
        .arg(pptx)
        .arg("-Out")
        .arg(out_dir)
        .arg("-Width")
        .arg(width.to_string())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("调用 PowerShell 失败：{e}"))?;

    let _ = std::fs::remove_file(&script);
    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        Err(stderr
            .lines()
            .chain(stdout.lines())
            .find(|l| !l.trim().is_empty())
            .unwrap_or("未知错误（本机可能没装 PowerPoint）")
            .to_string())
    }
}

// ---------------------------------------------------------------------------
// LibreOffice
// ---------------------------------------------------------------------------

fn soffice_path() -> Option<PathBuf> {
    for cand in [
        "soffice",
        "soffice.exe",
        "C:\\Program Files\\LibreOffice\\program\\soffice.exe",
        "C:\\Program Files (x86)\\LibreOffice\\program\\soffice.exe",
        "/Applications/LibreOffice.app/Contents/MacOS/soffice",
        "/usr/bin/soffice",
        "/usr/local/bin/soffice",
    ] {
        let p = PathBuf::from(cand);
        if p.is_absolute() {
            if p.is_file() {
                return Some(p);
            }
        } else if Command::new(cand).arg("--version").output().is_ok() {
            return Some(p);
        }
    }
    None
}

fn convert_libreoffice(pptx: &Path, out_dir: &Path, width: u32) -> Result<(), String> {
    let Some(soffice) = soffice_path() else {
        return Err("没找到 soffice（装个 LibreOffice，或直接用插件导出）".into());
    };

    let work = out_dir.join("_pdf");
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;

    let out = Command::new(&soffice)
        .args([
            "--headless",
            "--norestore",
            "--convert-to",
            "pdf",
            "--outdir",
        ])
        .arg(&work)
        .arg(pptx)
        .output()
        .map_err(|e| format!("启动 LibreOffice 失败：{e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).to_string());
    }

    let pdf = std::fs::read_dir(&work)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.extension()
                .map(|x| x.eq_ignore_ascii_case("pdf"))
                .unwrap_or(false)
        })
        .ok_or_else(|| "LibreOffice 没有产出 PDF".to_string())?;

    let res = Command::new("pdftoppm")
        .args(["-jpeg", "-r", "150", "-scale-to-x"])
        .arg(width.to_string())
        .args(["-scale-to-y", "-1"])
        .arg(&pdf)
        .arg(out_dir.join("slide"))
        .output();

    let _ = std::fs::remove_dir_all(&work);

    match res {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(format!(
            "pdftoppm 失败：{}",
            String::from_utf8_lossy(&o.stderr)
        )),
        Err(_) => Err("没找到 pdftoppm（poppler-utils）".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_missing_file() {
        let r = convert(
            Path::new("/nope/none.pptx"),
            Path::new("/tmp/ccr_ppt_test"),
            1920,
        );
        assert!(r.is_err());
        let e = r.unwrap_err();
        assert!(e.contains("找不到文件"), "{e}");
    }

    #[test]
    fn natural_order_picks_slide10_after_slide9() {
        let d = std::env::temp_dir().join(format!("ccr_ppt_order_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for n in ["Slide1.JPG", "Slide10.JPG", "Slide2.JPG"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        let names: Vec<String> = collect(&d)
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, vec!["Slide1.JPG", "Slide2.JPG", "Slide10.JPG"]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
