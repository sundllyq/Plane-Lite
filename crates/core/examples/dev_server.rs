//! 只在开发界面时用：让普通浏览器也能打开主窗口的网页，数据走真正的核心库。
//! 用法：PL_DATA=/tmp/pl cargo run -p plane-core --example dev_server，然后打开 http://127.0.0.1:8766
use plane_core::{Op, Store};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};

fn main() {
    let mut store = Store::open(std::env::var("PL_DATA").expect("先用 PL_DATA 指定一个测试用的数据目录")).unwrap();
    let port = std::env::var("PORT").unwrap_or("8766".into());
    let listener = TcpListener::bind(format!("127.0.0.1:{port}")).unwrap();
    // PORT=0 时由系统挑一个空闲的端口，自动测试用
    println!("http://{}", listener.local_addr().unwrap());
    for stream in listener.incoming().flatten() {
        let _ = answer(&mut store, stream);
    }
}

fn answer(store: &mut Store, stream: TcpStream) -> std::io::Result<()> {
    let mut input = BufReader::new(stream);
    let mut first = String::new();
    input.read_line(&mut first)?;
    let (mut length, mut line) = (0, String::new());
    while input.read_line(&mut line)? > 2 {
        if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = n.trim().parse().unwrap_or(0);
        }
        line.clear();
    }
    let mut body = vec![0; length];
    input.read_exact(&mut body)?;
    let path = first.split(' ').nth(1).unwrap_or("/").to_string();
    let (status, kind, out) = if first.starts_with("POST") {
        match call(store, &path, &body) {
            Ok(v) => ("200 OK", "application/json", v.to_string().into_bytes()),
            Err(e) => ("400 Bad Request", "text/plain; charset=utf-8", e.into_bytes()),
        }
    } else if let Some(name) = path.strip_prefix("/uploads/") {
        store.read_image(name).map(|(b, k)| ("200 OK", k, b)).unwrap_or(("404 Not Found", "text/plain", vec![]))
    } else {
        let name = match path.split('?').next().unwrap_or("/") {
            "/" => "index.html",
            "/app.js" => "app.js",
            "/app.css" => "app.css",
            _ => "没有",
        };
        let kind = if name.ends_with("js") { "text/javascript" } else if name.ends_with("css") { "text/css" } else { "text/html; charset=utf-8" };
        std::fs::read(format!("web/dist/{name}")).map(|b| ("200 OK", kind, b)).unwrap_or(("404 Not Found", "text/plain", vec![]))
    };
    let mut stream = input.into_inner();
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", out.len())?;
    stream.write_all(&out)
}

fn call(store: &mut Store, path: &str, body: &[u8]) -> Result<Value, String> {
    let words = |e: plane_core::Error| e.to_string();
    if path == "/save_image" {
        return store.save_image(body).map(Value::from).map_err(words);
    }
    let args: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let to = |v: Result<Value, serde_json::Error>| v.map_err(|e| e.to_string());
    match path {
        "/run" => {
            let op: Op = serde_json::from_value(args["op"].clone()).map_err(|e| e.to_string())?;
            let reply = store.run(op, "").map_err(words)?;
            Ok(json!({ "reply": reply, "snap": store.snapshot().map_err(words)? }))
        }
        "/snapshot" => to(serde_json::to_value(store.snapshot().map_err(words)?)),
        "/detail" => to(serde_json::to_value(store.detail(args["id"].as_i64().unwrap_or(0)).map_err(words)?)),
        "/chips" => {
            let mute: Vec<String> = serde_json::from_value(args["mute"].clone()).unwrap_or_default();
            to(serde_json::to_value(store.chips(args["text"].as_str().unwrap_or(""), &mute).map_err(words)?))
        }
        "/forget_missed" => {
            store.forget_missed().map_err(words)?;
            to(serde_json::to_value(store.snapshot().map_err(words)?))
        }
        "/changes" => Ok(json!(store.outside_changes().map_err(words)?)),
        _ => Err("没有这个接口".into()),
    }
}
