#[cfg(windows)]
fn build_windows() {
    let file = "src/platform/windows.cc";
    let file2 = "src/platform/windows_delete_test_cert.cc";
    cc::Build::new().file(file).file(file2).compile("windows");
    println!("cargo:rustc-link-lib=WtsApi32");
    #[cfg(feature = "personal-lite")]
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // WinPE images need not include desktop graphics, device installation or printing.
        println!("cargo:rustc-link-arg-bin=rustdesk=delayimp.lib");
        for dll in [
            "D3D11.dll",
            "DXGI.dll",
            "SAS.dll",
            "newdev.dll",
            "winspool.drv",
            "dwmapi.dll",
            "pdh.dll",
        ] {
            println!("cargo:rustc-link-arg-bin=rustdesk=/DELAYLOAD:{dll}");
        }
    }
    println!("cargo:rerun-if-changed={}", file);
    println!("cargo:rerun-if-changed={}", file2);
}

#[cfg(windows)]
fn build_manifest() {
    use std::io::Write;
    if std::env::var("PROFILE").unwrap() == "release" {
        let mut res = winres::WindowsResource::new();
        #[cfg(feature = "personal-lite")]
        res.set("FileDescription", "Hb2cpcDesk")
            .set("ProductName", "Hb2cpcDesk")
            .set("OriginalFilename", "Hb2cpcDesk.exe");
        let icon = if cfg!(feature = "personal-lite") {
            "res/personal/icon.ico"
        } else {
            "res/icon.ico"
        };
        println!("cargo:rerun-if-changed={icon}");
        res.set_icon(icon)
            .set_language(winapi::um::winnt::MAKELANGID(
                winapi::um::winnt::LANG_ENGLISH,
                winapi::um::winnt::SUBLANG_ENGLISH_US,
            ));
        // No manifest here: gpui embeds its own (PerMonitorV2, Common Controls 6), and a
        // second one fails to link.
        match res.compile() {
            Err(e) => {
                write!(std::io::stderr(), "{}", e).unwrap();
                std::process::exit(1);
            }
            Ok(_) => {}
        }
    }
}

fn main() {
    hbb_common::gen_version();
    #[cfg(windows)]
    build_manifest();
    #[cfg(windows)]
    build_windows();
    println!("cargo:rerun-if-changed=build.rs");
}
