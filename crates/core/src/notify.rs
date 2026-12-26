//! 一个程序改了数据，告诉别的程序。用的是 macOS 自带的通知，不需要服务。
#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{c_char, c_int, CStr};
    const NAME: &CStr = c"lite.plane.changed";
    extern "C" {
        fn notify_post(name: *const c_char) -> u32;
        fn notify_register_file_descriptor(name: *const c_char, fd: *mut c_int, flags: c_int, token: *mut c_int) -> u32;
    }

    pub fn post() {
        unsafe { notify_post(NAME.as_ptr()) };
    }

    /// 在后台线程里等通知，来一次调一次
    pub fn listen(f: impl Fn() + Send + 'static) {
        std::thread::spawn(move || {
            use std::{io::Read, os::fd::FromRawFd};
            let (mut fd, mut token) = (0, 0);
            if unsafe { notify_register_file_descriptor(NAME.as_ptr(), &mut fd, 0, &mut token) } != 0 {
                return;
            }
            let mut pipe = unsafe { std::fs::File::from_raw_fd(fd) };
            let mut buf = [0u8; 4];
            while pipe.read_exact(&mut buf).is_ok() {
                f();
            }
        });
    }
}

#[cfg(target_os = "macos")]
pub use mac::{listen, post};

#[cfg(not(target_os = "macos"))]
pub fn post() {}
#[cfg(not(target_os = "macos"))]
pub fn listen(_: impl Fn() + Send + 'static) {}
