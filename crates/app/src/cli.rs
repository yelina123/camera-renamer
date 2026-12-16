//! 命令行入口（`ccr.exe`）：给脚本、批处理、以及不想开界面的人用。
//!
//! 界面上能做的事这里都能做一遍，逻辑复用 `ccr-core`，所以行为一致。

use std::io::Write;
use std::path::{Path, PathBuf};

use ccr_core::camera::scan_cameras;
use ccr_core::importer::{collect_images, copy_into, plan_names, Conflict};
use ccr_core::naming::{sort_items, FileItem, Rule, SortKey};
use ccr_core::quick::{plan_quick, quick_message, run_quick};

pub fn serve(https_port: u16, http_port: u16) -> ! {
    let running = ccr_service::start(ccr_service::Config {
        https_port,
        http_port,
    });
    println!("相机照片工具 · 本地服务");
    if let Some(p) = running.https_port {
        println!("  插件页面  https://127.0.0.1:{p}/taskpane.html");
        println!("  插件清单  https://127.0.0.1:{p}/manifest.xml");
    }
    if let Some(p) = running.http_port {
        println!("  API      http://127.0.0.1:{p}/api/health");
    }
    for e in &running.errors {
        println!("  ! {e}");
    }
    println!("\nCtrl+C 结束。");
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}

pub fn scan(as_json: bool) {
    let cams = scan_cameras(None);
    if as_json {
        let arr: Vec<serde_json::Value> = cams
            .iter()
            .map(|c| {
                serde_json::json!({
                    "target": c.target(),
                    "root": c.root.to_string_lossy(),
                    "prefix": c.prefix,
                    "digits": c.digits,
                    "count": c.count,
                    "lastNum": c.last_num,
                    "nextName": c.next_name(),
                    "overflow": c.overflow(),
                })
            })
            .collect();
        println!("{}", serde_json::json!({ "cameras": arr }));
        return;
    }
    if cams.is_empty() {
        println!("没有识别到相机存储卡（DCIM/xxxMEDIA）。");
        for root in ccr_core::camera::drive_roots(None) {
            println!("  扫描过：{}", root.display());
        }
        return;
    }
    for c in &cams {
        println!("{}", c.summary());
        println!("  下一张：{}", c.next_name());
        if c.overflow() {
            println!("  ⚠ 编号会超出 {} 位", c.digits);
        }
    }
}

pub fn import(paths: &[String], yes: bool) -> i32 {
    let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    if paths.is_empty() {
        eprintln!("用法：ccr import <文件或文件夹> [--yes]");
        return 2;
    }
    let plan = match plan_quick(&paths) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{}", e.message());
            return 1;
        }
    };
    println!("{}", quick_message(&plan));
    if !yes && !confirm("确认导入？[y/N] ") {
        println!("已取消。");
        return 1;
    }
    let rep = run_quick(&plan, Conflict::Skip);
    println!("{}", rep.summary());
    if rep.failed > 0 {
        1
    } else {
        0
    }
}

pub fn rename(
    src: &[String],
    prefix: &str,
    start: u32,
    digits: usize,
    out: Option<&str>,
    in_place: bool,
    camera: bool,
    conflict: Conflict,
) -> i32 {
    let mut items: Vec<FileItem> = Vec::new();
    for s in src {
        let p = PathBuf::from(s);
        if p.is_dir() {
            let (files, _) = collect_images(&[p]);
            for f in files {
                items.push(FileItem::new(f));
            }
        } else {
            items.push(FileItem::new(p));
        }
    }
    if items.is_empty() {
        eprintln!("没有可处理的文件");
        return 2;
    }
    sort_items(&mut items, SortKey::Name, true);

    let (dest, to_camera) = if camera {
        match scan_cameras(None).into_iter().next() {
            Some(c) => {
                let rule = Rule {
                    prefix: c.prefix.clone(),
                    start: c.next_num(),
                    end: 0,
                    zfill: true,
                    digits: c.digits,
                    fsuffix: String::new(),
                    forcext: c.ext.clone(),
                };
                let names = plan_names(&items, &rule);
                let rep = copy_into(&items, &names, &c.root, conflict, &mut |_, _| {});
                println!("{}", rep.summary());
                return if rep.failed > 0 { 1 } else { 0 };
            }
            None => {
                eprintln!("未检测到相机存储卡");
                return 1;
            }
        }
    } else if in_place {
        let rule = Rule {
            prefix: prefix.to_string(),
            start,
            end: 0,
            zfill: true,
            digits,
            fsuffix: String::new(),
            forcext: String::new(),
        };
        let names = plan_names(&items, &rule);
        let rep = ccr_core::importer::rename_in_place(&items, &names, &mut |_, _| {});
        println!("{}", rep.summary());
        return if rep.failed > 0 { 1 } else { 0 };
    } else {
        let Some(dir) = out else {
            eprintln!("复制模式需要 --out 目录（或加 --inplace / --camera）");
            return 2;
        };
        (PathBuf::from(dir), false)
    };

    let rule = Rule {
        prefix: prefix.to_string(),
        start,
        end: 0,
        zfill: true,
        digits,
        fsuffix: String::new(),
        forcext: String::new(),
    };
    let names = plan_names(&items, &rule);
    let rep = copy_into(&items, &names, &dest, conflict, &mut |_, _| {});
    println!("{} → {}", rep.summary(), dest.display());
    let _ = to_camera;
    if rep.failed > 0 {
        1
    } else {
        0
    }
}

pub fn import_ppt(pptx: &str, width: u32, out: Option<&str>, yes: bool, conflict: Conflict) -> i32 {
    let path = PathBuf::from(pptx);
    let work = std::env::temp_dir().join(format!("ccr_ppt_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);

    println!("正在把 {} 拆成图片…", path.display());
    let conv = match ccr_ppt::convert(&path, &work, width) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("转换失败：\n{e}");
            return 1;
        }
    };
    println!(
        "{} 导出了 {} 张（引擎：{}）",
        path.display(),
        conv.files.len(),
        conv.engine
    );

    let mut items: Vec<FileItem> = conv.files.iter().map(|p| FileItem::new(p)).collect();
    sort_items(&mut items, SortKey::Name, true);

    let result = if let Some(dir) = out {
        let rule = Rule {
            prefix: String::new(),
            start: 1,
            digits: 3,
            forcext: ".jpg".into(),
            ..Default::default()
        };
        let names = plan_names(&items, &rule);
        let dest = PathBuf::from(dir);
        let rep = copy_into(&items, &names, &dest, conflict, &mut |_, _| {});
        println!("{} → {}", rep.summary(), dest.display());
        rep
    } else {
        match scan_cameras(None).into_iter().next() {
            Some(cam) => {
                let rule = Rule {
                    prefix: cam.prefix.clone(),
                    start: cam.next_num(),
                    end: 0,
                    zfill: true,
                    digits: cam.digits,
                    fsuffix: String::new(),
                    forcext: ".jpg".into(),
                };
                let names = plan_names(&items, &rule);
                println!(
                    "将写入 {}：{} 张，{} … {}",
                    cam.target(),
                    names.len(),
                    names.first().cloned().unwrap_or_default(),
                    names.last().cloned().unwrap_or_default()
                );
                if !yes && !confirm("确认导入？[y/N] ") {
                    let _ = std::fs::remove_dir_all(&conv.dir);
                    println!("已取消。");
                    return 1;
                }
                let rep = copy_into(&items, &names, &cam.root, conflict, &mut |_, _| {});
                println!("{}", rep.summary());
                rep
            }
            None => {
                eprintln!("未检测到相机；可以加 --out <目录> 先导到文件夹");
                return 1;
            }
        }
    };

    let _ = std::fs::remove_dir_all(&conv.dir);
    if result.failed > 0 {
        1
    } else {
        0
    }
}

pub fn addin(sub: Option<&str>, port: u16) -> i32 {
    match sub {
        Some("com-install") => match crate::addin::install_com() {
            Ok(msg) => {
                println!("{msg}");
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        },
        Some("com-uninstall") => match crate::addin::uninstall_com() {
            Ok(msg) => {
                println!("{msg}");
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        },
        Some("com-status") => {
            println!(
                "COM 加载项：{}",
                if crate::addin::com_installed() {
                    "已安装"
                } else {
                    "未安装"
                }
            );
            0
        }
        Some("install") => match crate::addin::install(port, Some(&ccr_service::cert::cert_path()))
        {
            Ok(msg) => {
                println!("{msg}");
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        },
        Some("manifest") => {
            let out = Path::new("camera-renamer-addin.xml");
            match crate::addin::write_manifest(port, out) {
                Ok(p) => {
                    println!("已写出 {}", p.display());
                    0
                }
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
        _ => {
            println!("用法：ccr addin com-install|com-uninstall|com-status|install|manifest");
            2
        }
    }
}

fn confirm(prompt: &str) -> bool {
    print!("{prompt}");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() {
        return false;
    }
    matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

pub fn help() {
    println!(
        r#"相机照片工具 v{}

用法：
  camera-renamer.exe                     打开界面
  camera-renamer.exe <文件夹> [更多路径]   拖拽启动：排序 → 改名 → 导入相机（弹确认框）

  ccr scan [--json]                     列出识别到的相机
  ccr import <路径…> [--yes]            一键导入（同拖拽启动）
  ccr rename <路径…> [--prefix DSC_] [--start 1] [--digits 3]
             (--out 目录 | --inplace | --camera) [--conflict skip|overwrite|abort]
  ccr import-ppt <文件.pptx> [--width 1920] [--out 目录] [--yes]
  ccr serve [--https 8766] [--http 8765]  只跑本地服务（PPT 插件用）
  ccr addin com-install|com-uninstall|com-status  装/卸独立选项卡 COM 插件
  ccr addin install|manifest            旧版网页面板：侧载 / 导出清单

界面里能做的事，命令行都能做；逻辑是同一份。"#,
        ccr_core::APP_VERSION
    );
}
