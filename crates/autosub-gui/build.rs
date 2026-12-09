fn main() {
    println!("cargo:rerun-if-changed=../../design/logo/kit/exports/symbol/autosub-app-icon.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../design/logo/kit/exports/symbol/autosub-app-icon.ico");
        res.set("ProductName", "Autosub");
        res.set(
            "FileDescription",
            "Local-first subtitle and transcript generator",
        );
        res.compile().expect("failed to compile Windows resources");
    }
}
