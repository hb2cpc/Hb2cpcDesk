#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

use librustdesk::*;

fn main() {
    if let Some(args) = crate::core_main::core_main().as_mut() {
        #[cfg(all(windows, feature = "personal-lite"))]
        if pe_host::use_native_ui() {
            pe_host::start(args);
            common::global_clean();
            return;
        }
        ui::start(args);
    }
    common::global_clean();
}
