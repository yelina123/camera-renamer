use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    // 原生 COM 加载项 DLL（x64 / x86）由 CI（addin-com/build.sh）编译后放到 assets/。
    // 本地普通构建没有它时写空占位，Linux 上测试不受影响；Windows 发布包必须带上。
    for (file, bin) in [
        ("CameraRenamerAddIn64.dll", "addin_dll64.bin"),
        ("CameraRenamerAddIn32.dll", "addin_dll32.bin"),
    ] {
        let dll = manifest.join("assets").join(file);
        println!("cargo:rerun-if-changed={}", dll.display());
        let bytes = std::fs::read(&dll).unwrap_or_default();
        #[cfg(windows)]
        if bytes.is_empty() {
            println!(
                "cargo:warning=未找到 {}；先执行 addin-com/build.sh 并把 DLL 复制到 crates/app/assets/",
                dll.display()
            );
        }
        std::fs::write(out.join(bin), bytes).unwrap();
    }

    // 给 Windows exe 嵌入图标资源（资源管理器 / 任务栏 / 快捷方式默认图标）
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/app.ico");
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.compile().expect("嵌入 exe 图标失败");
    }
}
