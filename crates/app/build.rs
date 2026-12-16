use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    // COM 加载项 DLL 由 CI（dotnet build addin-com）先编译后放到 assets/。
    // 本地普通构建没有它时写一个空占位，Linux 上测试不受影响；Windows 发布包必须带上。
    let dll = manifest.join("assets").join("CameraRenamer.AddIn.dll");
    println!("cargo:rerun-if-changed={}", dll.display());
    let bytes = std::fs::read(&dll).unwrap_or_default();
    #[cfg(windows)]
    if bytes.is_empty() {
        println!(
            "cargo:warning=未找到 {}；先 dotnet build addin-com 并把 DLL 复制到 crates/app/assets/",
            dll.display()
        );
    }
    std::fs::write(out.join("addin_dll.bin"), bytes).unwrap();

    // 给 Windows exe 嵌入图标资源（资源管理器 / 任务栏 / 快捷方式默认图标）
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/app.ico");
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.compile().expect("嵌入 exe 图标失败");
    }
}
