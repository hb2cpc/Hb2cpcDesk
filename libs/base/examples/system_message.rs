extern crate base;
#[cfg(target_os = "linux")]
use base::platform::linux;

fn main() {
    #[cfg(target_os = "linux")]
    let res = linux::system_message("test title", "test message", true);
    #[cfg(target_os = "linux")]
    println!("result {:?}", &res);
}
