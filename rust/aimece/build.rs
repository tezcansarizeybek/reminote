fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/aimece.manifest");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("assets/icon.ico")
            .set("ProductName", "AImece")
            .set("FileDescription", "AImece")
            .set_manifest(include_str!("assets/aimece.manifest"));
        if let Err(error) = resource.compile() {
            println!("cargo:warning=Simge eklenemedi: {error}");
        }
    }
}
