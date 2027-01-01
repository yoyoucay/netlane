/// Gives the Windows programs their icon and version details, also when built on Linux.
fn main() {
    println!("cargo::rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/icon.ico");
    resource.set("CompanyName", "Arif Febriana");
    resource.set("LegalCopyright", "Copyright 2026 Arif Febriana");
    if let Err(error) = resource.compile() {
        println!("cargo::warning=no icon: {error}");
    }
}
