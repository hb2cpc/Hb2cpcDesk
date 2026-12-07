fn main() {
    #[cfg(windows)]
    {
        use std::io::Write;
        let mut res = winres::WindowsResource::new();
        #[cfg(feature = "personal-lite")]
        res.set("FileDescription", "hb2cpc-远程控制")
            .set("ProductName", "hb2cpc-远程控制");
        res.set_icon(if cfg!(feature = "personal-lite") {
            "../../res/personal/icon.ico"
        } else {
            "../../res/icon.ico"
        })
            .set_language(winapi::um::winnt::MAKELANGID(
                winapi::um::winnt::LANG_ENGLISH,
                winapi::um::winnt::SUBLANG_ENGLISH_US,
            ))
            .set_manifest_file("../../res/manifest.xml");
        match res.compile() {
            Err(e) => {
                write!(std::io::stderr(), "{}", e).unwrap();
                std::process::exit(1);
            }
            Ok(_) => {}
        }
    }
}
