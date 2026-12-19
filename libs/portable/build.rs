fn main() {
    #[cfg(windows)]
    {
        use std::io::Write;
        let mut res = winres::WindowsResource::new();
        #[cfg(feature = "personal-lite")]
        res.set("FileDescription", "Hb2cpcDesk")
            .set("ProductName", "Hb2cpcDesk")
            .set("OriginalFilename", "Hb2cpcDesk.exe");
        #[cfg(feature = "personal-setup")]
        res.set("FileDescription", "Hb2cpcDesk Setup")
            .set("OriginalFilename", "Hb2cpcDesk-Setup.exe");
        let icon = if cfg!(feature = "personal-lite") {
            "../../res/personal/icon.ico"
        } else {
            "../../res/icon.ico"
        };
        let manifest = "../../res/manifest.xml";
        println!("cargo:rerun-if-changed={icon}");
        println!("cargo:rerun-if-changed={manifest}");
        println!("cargo:rerun-if-changed=Cargo.toml");
        res.set_icon(icon)
            .set_language(winapi::um::winnt::MAKELANGID(
                winapi::um::winnt::LANG_ENGLISH,
                winapi::um::winnt::SUBLANG_ENGLISH_US,
            ))
            .set_manifest_file(manifest);
        match res.compile() {
            Err(e) => {
                write!(std::io::stderr(), "{}", e).unwrap();
                std::process::exit(1);
            }
            Ok(_) => {}
        }
    }
}
