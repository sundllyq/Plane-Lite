//! 浮窗：⌥空格叫出来，写一句按回车就记下。一直在后台，所以只用系统自带的控件，不带网页。
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
mod panel;

#[cfg(target_os = "macos")]
fn main() {
    mac::main()
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("浮窗只支持 macOS");
}
