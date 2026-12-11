//! `ccr` —— 命令行版。给批处理、脚本、以及调试用。
//!
//! 与界面共用 `ccr-core`，所以「同一批文件、同样的规则」出来的结果一致。

use ccr_core::importer::Conflict;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = run(&args);
    std::process::exit(code);
}

fn run(args: &[String]) -> i32 {
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        camera_renamer::cli::help();
        return 0;
    };
    let rest = &args[1..];

    match cmd {
        "scan" => {
            camera_renamer::cli::scan(flag(rest, "--json"));
            0
        }
        "import" => camera_renamer::cli::import(&positional(rest), flag(rest, "--yes")),
        "rename" => {
            let src = positional(rest);
            let prefix = value(rest, "--prefix").unwrap_or_default();
            let start: u32 = value(rest, "--start")
                .and_then(|v| v.parse().ok())
                .unwrap_or(1);
            let digits: usize = value(rest, "--digits")
                .and_then(|v| v.parse().ok())
                .unwrap_or(3);
            let out = value(rest, "--out");
            let conflict = match value(rest, "--conflict").as_deref() {
                Some("overwrite") => Conflict::Overwrite,
                Some("abort") => Conflict::Abort,
                _ => Conflict::Skip,
            };
            camera_renamer::cli::rename(
                &src,
                &prefix,
                start,
                digits,
                out.as_deref(),
                flag(rest, "--inplace"),
                flag(rest, "--camera"),
                conflict,
            )
        }
        "import-ppt" => {
            let Some(file) = positional(rest).into_iter().next() else {
                eprintln!("用法：ccr import-ppt <文件.pptx> [--width 1920] [--out 目录] [--yes]");
                return 2;
            };
            let width: u32 = value(rest, "--width")
                .and_then(|v| v.parse().ok())
                .unwrap_or(1920);
            let out = value(rest, "--out");
            let conflict = match value(rest, "--conflict").as_deref() {
                Some("overwrite") => Conflict::Overwrite,
                Some("abort") => Conflict::Abort,
                _ => Conflict::Skip,
            };
            camera_renamer::cli::import_ppt(
                &file,
                width,
                out.as_deref(),
                flag(rest, "--yes"),
                conflict,
            )
        }
        "serve" => {
            let https: u16 = value(rest, "--https")
                .and_then(|v| v.parse().ok())
                .unwrap_or(8766);
            let http: u16 = value(rest, "--http")
                .and_then(|v| v.parse().ok())
                .unwrap_or(8765);
            camera_renamer::cli::serve(https, http)
        }
        "addin" => {
            let port: u16 = value(rest, "--port")
                .and_then(|v| v.parse().ok())
                .unwrap_or(8766);
            camera_renamer::cli::addin(rest.first().map(|s| s.as_str()), port)
        }
        "help" | "--help" | "-h" => {
            camera_renamer::cli::help();
            0
        }
        "--version" | "-V" => {
            println!("{}", ccr_core::APP_VERSION);
            0
        }
        other => {
            eprintln!("未知命令：{other}\n");
            camera_renamer::cli::help();
            2
        }
    }
}

fn flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn value(args: &[String], name: &str) -> Option<String> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == name {
            return it.next().cloned();
        }
        if let Some(rest) = a.strip_prefix(&format!("{name}=")) {
            return Some(rest.to_string());
        }
    }
    None
}

fn positional(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut skip_next = false;
    for a in args {
        if skip_next {
            skip_next = false;
            continue;
        }
        if a.starts_with("--") {
            // 带值的开关要把值一起跳过
            if matches!(
                a.as_str(),
                "--prefix"
                    | "--start"
                    | "--digits"
                    | "--out"
                    | "--conflict"
                    | "--width"
                    | "--https"
                    | "--http"
                    | "--port"
            ) {
                skip_next = true;
            }
            continue;
        }
        out.push(a.clone());
    }
    out
}
