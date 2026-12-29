//! Puts the icon and version into the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icon.ico");
        resource.set("ProductName", "Diffract");
        resource.set("FileDescription", "Diffract");
        if let Err(error) = resource.compile() {
            println!("cargo:warning=the app has no icon: {error}");
        }
    }
}
