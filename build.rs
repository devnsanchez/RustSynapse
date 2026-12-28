fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=assets/RustSynapse.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    winresource::WindowsResource::new()
        .set_icon("assets/RustSynapse.ico")
        .set("ProductName", "RustSynapse")
        .set("FileDescription", "RustSynapse")
        .set("InternalName", "RustSynapse")
        .set("OriginalFilename", "RustSynapse.exe")
        .compile()
}
