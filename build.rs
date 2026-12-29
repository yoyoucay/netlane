/// Gives the Windows programs their icon and version details.
#[cfg(windows)]
fn main() {
    println!("cargo::rerun-if-changed=assets/icon.ico");
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/icon.ico");
    if let Err(error) = resource.compile() {
        println!("cargo::warning=no icon: {error}");
    }
}

#[cfg(not(windows))]
fn main() {}
