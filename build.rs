fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("assets/icon.ico")
            .set("ProductName", "AImece")
            .set("FileDescription", "AImece");
        if let Err(error) = resource.compile() {
            println!("cargo:warning=Simge eklenemedi: {error}");
        }
    }
}
