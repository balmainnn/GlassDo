fn main() {
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        if std::path::Path::new("assets/glassdo.ico").exists() {
            res.set_icon("assets/glassdo.ico");
        }
        res.set("ProductName", "GlassDo");
        res.set(
            "FileDescription",
            "GlassDo - Liquid Glass Desktop To-Do Widget",
        );
        res.set("LegalCopyright", "MIT License");
        let _ = res.compile();
    }
}
