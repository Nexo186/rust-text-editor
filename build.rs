fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");

    #[cfg(windows)]
    {
        if std::path::Path::new("assets/icon.ico").exists() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.set("ProductName", "Rust Text Editor");
            res.set("FileDescription", "A small GUI text editor written in Rust");
            res.compile().expect("failed to compile Windows resources");
        }
    }
}
