use std::env;

fn main() {
    println!("cargo:rerun-if-changed=../../extension");
    println!("cargo:rerun-if-changed=js");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../wisply-ui/wisply.ico")
        .set("ProductName", "Wisply")
        .set("FileDescription", "Wisply browser")
        .set("CompanyName", "QDHShamiro")
        .set("LegalCopyright", "Copyright 2026 QDHShamiro, Apache-2.0");
    if let Err(e) = res.compile() {
        println!("cargo:warning=no Windows version resource: {e}");
    }
}
