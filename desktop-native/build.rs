fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icons/icon.ico");
        res.set("ProductName", "Wavly");
        res.set("FileDescription", "Wavly — Music, effortlessly fluid.");
        res.set("LegalCopyright", "Copyright © Wavly Contributors (GPLv3)");
        if let Err(e) = res.compile() {
            println!("cargo:warning=winresource compile failed: {e}");
        }
    }
}
