//! The icon, and what Windows shows about the program in its properties
fn main() {
    println!("cargo:rerun-if-changed=assets/metal.ico");
    let mut about = winresource::WindowsResource::new();
    about.set_icon("assets/metal.ico").set("ProductName", "Metal").set("FileDescription", "Metal").set("LegalCopyright", "MIT, luquintas1").set("OriginalFilename", "metal.exe");
    about.compile().expect("the resource compiler of the Windows SDK");
}
