use crate::panel::{self, ui};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSControlStateValueOff, NSControlStateValueOn, NSImage, NSMenu, NSMenuItem, NSStatusBar};
use objc2_foundation::{NSObject, NSString};
use plane_core::auto::Auto;
use plane_core::Store;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// 回到主线程再做；界面只能在主线程上动
pub fn on_main(f: impl FnOnce() + Send + 'static) {
    dispatch2::DispatchQueue::main().exec_async(f)
}

pub fn later(ms: u64, f: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        on_main(f)
    });
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PLFloatMenu"]
    struct MenuTarget;

    impl MenuTarget {
        #[unsafe(method(capture:))]
        fn capture(&self, _: &NSMenuItem) {
            ui(|u| u.show())
        }
        #[unsafe(method(openMain:))]
        fn open_main(&self, _: &NSMenuItem) {
            open_main()
        }
        #[unsafe(method(login:))]
        fn login(&self, item: &NSMenuItem) {
            let on = set_login(!login_file().exists());
            item.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff })
        }
        #[unsafe(method(quit:))]
        fn quit(&self, _: &NSMenuItem) {
            NSApplication::sharedApplication(self.mtm()).terminate(None)
        }
    }
);

pub fn main() {
    let dir = Store::default_dir();
    let _ = std::fs::create_dir_all(&dir);
    // 已经有一个在运行就直接退出
    let lock = std::fs::File::create(dir.join("float.lock"));
    if lock.as_ref().is_ok_and(|f| f.try_lock().is_err()) {
        return;
    }
    let mtm = MainThreadMarker::new().expect("从主线程启动");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    panel::build(mtm, Auto::start());

    let keys = GlobalHotKeyManager::new().ok();
    let hot = HotKey::new(Some(Modifiers::ALT), Code::Space);
    let taken = keys.as_ref().is_none_or(|k| k.register(hot).is_err());
    GlobalHotKeyEvent::set_event_handler(Some(|e: GlobalHotKeyEvent| {
        if e.state() == HotKeyState::Pressed {
            on_main(|| ui(|u| u.toggle()))
        }
    }));
    let _icon = status_item(mtm, taken);
    app.run();
}

fn status_item(mtm: MainThreadMarker, taken: bool) -> (Retained<objc2_app_kit::NSStatusItem>, Retained<MenuTarget>) {
    let target: Retained<MenuTarget> = unsafe { msg_send![MenuTarget::alloc(mtm), init] };
    let menu = NSMenu::new(mtm);
    let add = |title: &str, act| {
        let (title, none) = (NSString::from_str(title), NSString::from_str(""));
        let item = unsafe { menu.addItemWithTitle_action_keyEquivalent(&title, Some(act), &none) };
        unsafe { item.setTarget(Some(&target as &AnyObject)) };
        item
    };
    add(if taken { "记一件（⌥空格被别的 App 占用了）" } else { "记一件　⌥空格" }, sel!(capture:));
    add("打开清单", sel!(openMain:));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    if login_file().exists() {
        add("开机自动打开", sel!(login:)).setState(NSControlStateValueOn);
    } else {
        add("开机自动打开", sel!(login:));
    }
    add("退出浮窗", sel!(quit:));

    let item = NSStatusBar::systemStatusBar().statusItemWithLength(-1.0);
    if let Some(button) = item.button(mtm) {
        let name = NSString::from_str("checklist");
        match NSImage::imageWithSystemSymbolName_accessibilityDescription(&name, Some(&NSString::from_str("Plane Lite"))) {
            Some(image) => button.setImage(Some(&image)),
            None => button.setTitle(&NSString::from_str("●")),
        }
    }
    item.setMenu(Some(&menu));
    (item, target)
}

/// 浮窗是放在主 App 里面的小 App，往外找到主 App
fn main_app(exe: &Path) -> Option<PathBuf> {
    exe.ancestors().filter(|p| p.extension().is_some_and(|e| e == "app")).last().map(Path::to_path_buf)
}

fn open_main() {
    let Ok(exe) = std::env::current_exe() else { return };
    let started = match main_app(&exe) {
        Some(app) => Command::new("/usr/bin/open").arg(app).spawn(),
        None => Command::new(exe.with_file_name("plane-lite")).spawn(), // 没打包时，旁边就是主程序
    };
    if let Ok(mut child) = started {
        std::thread::spawn(move || child.wait());
    }
}

fn login_file() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/LaunchAgents/lite.plane.float.plist")
}

/// 下次登录时由 launchd 打开；出错退出会自动重开，自己退出的不会
fn set_login(on: bool) -> bool {
    let file = login_file();
    if !on {
        let _ = std::fs::remove_file(&file);
        return file.exists();
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let exe = exe.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;");
    let text = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>lite.plane.float</string>
  <key>ProgramArguments</key><array><string>{exe}</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>LimitLoadToSessionType</key><string>Aqua</string>
</dict></plist>
"#
    );
    let _ = file.parent().map(std::fs::create_dir_all);
    std::fs::write(&file, text).is_ok()
}
