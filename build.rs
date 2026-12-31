//! The icon, what Windows shows about the program in its properties, and the libraries that wait
fn main() {
    println!("cargo:rerun-if-changed=assets/metal.ico");
    let mut about = winresource::WindowsResource::new();
    about.set_icon("assets/metal.ico").set("ProductName", "Metal").set("FileDescription", "Metal").set("LegalCopyright", "MIT, luquintas1").set("OriginalFilename", "metal.exe");
    about.compile().expect("the resource compiler of the Windows SDK");
    // Only the recorder uses these (`src/record.rs`). They are loaded when it starts: some editions
    // of Windows come without them, and Metal would not even open there
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        for name in ["mfplat", "mfreadwrite", "d3d11", "d3dcompiler_47"] {
            println!("cargo:rustc-link-arg=/DELAYLOAD:{name}.dll");
        }
        println!("cargo:rustc-link-arg=delayimp.lib");
        // Something else may already load one of them by itself
        println!("cargo:rustc-link-arg=/IGNORE:4199");
    }
}
