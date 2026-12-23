//! Builds in Steganos' signature, and gives the Windows program its icon.

use std::path::Path;

fn main() {
    // Two lines: the signature, then the prefix. The file is not in Git.
    let file = Path::new("../../steganos-signature.txt");
    println!("cargo:rerun-if-changed={}", file.display());
    let content = std::fs::read_to_string(file).unwrap_or_default();
    let mut lines = content.lines().map(str::trim);
    println!("cargo:rustc-env=IMAGNITO_SIGNATURE={}", lines.next().unwrap_or_default());
    println!("cargo:rustc-env=IMAGNITO_PREFIX={}", lines.next().unwrap_or_default());

    println!("cargo:rerun-if-changed=assets/Imagnito.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("assets/Imagnito.ico")
        .set("ProductName", "Imagnito")
        .set("FileDescription", "Imagnito");
    if let Err(error) = resource.compile() {
        println!("cargo:warning=no program icon: {error}");
    }
}
