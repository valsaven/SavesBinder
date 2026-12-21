fn main() {
    let icon = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../Assets/floppy-icon.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winres::WindowsResource::new();
        resource
            .set_icon(icon.to_str().expect("icon path is valid UTF-8"))
            .compile()
            .expect("compile Windows resources");
    }
}
