//! 主窗口。打开时才有这个程序，关掉窗口就整个退出，不占内存。
use plane_core::auto::Auto;
use plane_core::{Chip, Detail, Op, Snapshot, Store};
use serde_json::{json, Value};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tauri::menu::{Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::webview::PageLoadEvent;
use tauri::{http, ipc, AppHandle, Emitter, Manager, State, TitleBarStyle, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

struct Data(Mutex<Store>);

impl Data {
    fn store(&self) -> MutexGuard<'_, Store> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

type Said<T> = Result<T, String>;

fn words(e: plane_core::Error) -> String {
    e.to_string()
}

#[tauri::command(async)]
fn run(data: State<Data>, op: Op) -> Said<Value> {
    let mut store = data.store();
    let reply = store.run(op, "").map_err(words)?;
    Ok(json!({ "reply": reply, "snap": store.snapshot().map_err(words)? }))
}

#[tauri::command(async)]
fn snapshot(data: State<Data>) -> Said<Snapshot> {
    data.store().snapshot().map_err(words)
}

#[tauri::command(async)]
fn detail(data: State<Data>, id: i64) -> Said<Detail> {
    data.store().detail(id).map_err(words)
}

#[tauri::command(async)]
fn chips(data: State<Data>, text: String, mute: Vec<String>) -> Said<Vec<Chip>> {
    data.store().chips(&text, &mute).map_err(words)
}

#[tauri::command(async)]
fn save_image(data: State<Data>, request: ipc::Request) -> Said<String> {
    let ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("图片没有读到".into()) };
    data.store().save_image(bytes).map_err(words)
}

/// 没合上的看过了，清掉。只是本机的提醒，不用传，也不进撤销
#[tauri::command(async)]
fn forget_missed(data: State<Data>) -> Said<Snapshot> {
    let mut store = data.store();
    store.forget_missed().map_err(words)?;
    store.snapshot().map_err(words)
}

/// 只打开网页链接，用系统默认的浏览器
#[tauri::command(async)]
fn open_link(url: String) -> Said<()> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("只能打开网页链接".into());
    }
    std::process::Command::new("/usr/bin/open").arg("--").arg(url).status().map(|_| ()).map_err(|e| e.to_string())
}

/// 网页把没存的都存好了，可以退出
#[tauri::command]
fn goodbye(app: AppHandle) {
    app.exit(0);
}

fn main() {
    let store = match Store::open(Store::default_dir()) {
        Ok(store) => store,
        Err(e) => return complain(&format!("打不开数据：{e}")),
    };
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .manage(Data(Mutex::new(store)))
        .invoke_handler(tauri::generate_handler![run, snapshot, detail, chips, save_image, forget_missed, open_link, goodbye])
        .register_uri_scheme_protocol("upload", |ctx, request| {
            let name = request.uri().path().trim_start_matches('/').to_string();
            let found = ctx.app_handle().state::<Data>().store().read_image(&name);
            let (status, kind, body) = match found {
                Ok((bytes, kind)) => (200, kind, bytes),
                Err(_) => (404, "text/plain", vec![]),
            };
            http::Response::builder().status(status).header("Content-Type", kind).body(body).expect("固定的响应头")
        })
        .menu(menu)
        .on_menu_event(|app, event| {
            if event.id() == "quit" {
                if let Some(w) = app.get_webview_window("main") {
                    leave(&w);
                }
            }
        })
        .setup(|app| {
            let window = open_window(app.handle())?;
            let auto = Auto::start();
            window.clone().on_window_event(move |event| match event {
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    leave(&window);
                }
                WindowEvent::Focused(true) => auto.look(),
                _ => {}
            });
            watch(app.handle().clone());
            start_float();
            Ok(())
        })
        .run(tauri::generate_context!());
    if let Err(e) = app {
        complain(&e.to_string());
    }
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let quit = MenuItemBuilder::with_id("quit", "退出 Plane Lite").accelerator("Cmd+Q").build(app)?;
    let main = SubmenuBuilder::new(app, "Plane Lite").hide_with_text("隐藏 Plane Lite").hide_others_with_text("隐藏其他").separator().item(&quit).build()?;
    let edit = SubmenuBuilder::new(app, "编辑")
        .undo_with_text("撤销")
        .redo_with_text("重做")
        .separator()
        .cut_with_text("剪切")
        .copy_with_text("拷贝")
        .paste_with_text("粘贴")
        .select_all_with_text("全选")
        .build()?;
    let window = SubmenuBuilder::new(app, "窗口").minimize_with_text("最小化").fullscreen_with_text("全屏").close_window_with_text("关闭").build()?;
    MenuBuilder::new(app).items(&[&main, &edit, &window]).build()
}

fn open_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let mut window = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("Plane Lite")
        .min_inner_size(720.0, 480.0)
        .inner_size(1040.0, 780.0)
        .visible(false)
        // 网页画好了再露面，免得先闪一下白
        .on_page_load(|w, load| {
            if load.event() == PageLoadEvent::Finished {
                let _ = w.show();
                let _ = w.set_focus();
            }
        });
    #[cfg(target_os = "macos")]
    {
        window = window.title_bar_style(TitleBarStyle::Overlay).hidden_title(true).traffic_light_position(tauri::LogicalPosition::new(18.0, 26.0));
    }
    // 上次的位置还在某块屏幕里才用
    if let Some([x, y, w, h]) = std::fs::read(place_file()).ok().and_then(|b| serde_json::from_slice::<[f64; 4]>(&b).ok()) {
        window = window.inner_size(w.max(720.0), h.max(480.0));
        let seen = app.available_monitors()?.iter().any(|m| {
            let (at, size) = (m.position().to_logical::<f64>(m.scale_factor()), m.size().to_logical::<f64>(m.scale_factor()));
            x + 100.0 > at.x && x + 100.0 < at.x + size.width && y >= at.y && y + 50.0 < at.y + size.height
        });
        if seen {
            window = window.position(x, y);
        }
    }
    window.build()
}

fn place_file() -> std::path::PathBuf {
    Store::default_dir().join("window.json")
}

/// 先请网页把没存的存好再退出；它没反应也最多等两秒
fn leave(window: &WebviewWindow) {
    if let (Ok(at), Ok(size), Ok(k)) = (window.outer_position(), window.inner_size(), window.scale_factor()) {
        let (at, size) = (at.to_logical::<f64>(k), size.to_logical::<f64>(k));
        if !window.is_fullscreen().unwrap_or(false) {
            let _ = std::fs::write(place_file(), json!([at.x, at.y, size.width, size.height]).to_string());
        }
    }
    let _ = window.emit("closing", ());
    let app = window.app_handle().clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(2));
        app.exit(0);
    });
}

/// 浮窗没在运行就把它带起来；已经在运行时，系统不会再开一个
fn start_float() {
    let app = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.parent()?.join("Library/Plane Lite Float.app")));
    if let Some(app) = app.filter(|p| p.exists()) {
        let mut open = std::process::Command::new("/usr/bin/open");
        // 开发时换了数据目录、用假的 lark-cli，两边要一样
        for key in ["PL_DATA", "PL_LARK"] {
            if let Some(value) = std::env::var_os(key) {
                let mut pair = std::ffi::OsString::from(format!("{key}="));
                pair.push(value);
                open.arg("--env").arg(pair);
            }
        }
        std::thread::spawn(move || open.arg("-g").arg(app).status());
    }
}

/// 别的程序（pl、浮窗）改了数据，就告诉网页重新读
fn watch(app: AppHandle) {
    let last = Mutex::new(app.state::<Data>().store().outside_changes().unwrap_or(0));
    plane_core::notify::listen(move || {
        let now = app.state::<Data>().store().outside_changes().unwrap_or(0);
        let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
        if std::mem::replace(&mut *last, now) != now {
            let _ = app.emit("changed", ());
        }
    });
}

/// 窗口都开不了的时候，用系统的对话框说清楚
fn complain(text: &str) {
    eprintln!("{text}");
    let script = "on run argv\ndisplay alert \"Plane Lite 打不开\" message (item 1 of argv)\nend run";
    let _ = std::process::Command::new("/usr/bin/osascript").args(["-e", script, text]).status();
}
