fn main() {
    #[cfg(windows)]
    {
        let ico = std::path::Path::new("../../assets/icon-1024.ico");
        if ico.exists() {
            println!("cargo:rerun-if-changed=../../assets/icon-1024.ico");
            let mut res = winres::WindowsResource::new();
            res.set_icon(ico.to_string_lossy().as_ref());
            if let Err(e) = res.compile() {
                println!("cargo:warning=winres icon embedding skipped: {e}");
            }
        }
    }
}
