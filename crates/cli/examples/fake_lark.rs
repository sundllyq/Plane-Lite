//! 假的 `lark-cli`，只给 `tests/sync.rs` 用，不联网、不进 App。
//! 表格存在 `FAKE_LARK` 指的文件里。`FAKE_LARK_TROUBLE` 可以装作 network 断网、slow 很慢、expired 登录过期，
//! `cut:5` 从头数第 5 次调用时断网，`lost:5` 第 5 次做成了、回答却没收到。
//! 命令、参数和回答的样子照真的 lark-cli 1.0.98 写。
use serde_json::{json, Map, Value};
use std::io::{Read, Seek, Write};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone()).unwrap_or_default();
    let who = flag("--as");
    let trouble = std::env::var("FAKE_LARK_TROUBLE").unwrap_or_default();
    let error = |kind: &str, message: &str| -> ! {
        eprintln!("[WARN] local DPoP setup failed");
        eprintln!("{}", json!({ "ok": false, "identity": who, "error": { "type": kind, "message": message } }));
        std::process::exit(1)
    };
    if trouble == "slow" {
        std::thread::sleep(std::time::Duration::from_secs(7));
    }
    if trouble == "network" {
        error("network", "connection refused");
    }
    if trouble == "expired" && who == "user" {
        error("authentication", "need_user_authorization");
    }
    let path = std::env::var("FAKE_LARK").unwrap();
    let mut file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path).unwrap();
    file.lock().unwrap();
    let mut text = String::new();
    file.read_to_string(&mut text).unwrap();
    let mut all: Value = serde_json::from_str(&text).unwrap_or(json!({ "tables": [], "seen": [], "calls": 0 }));
    all["calls"] = json!(all["calls"].as_i64().unwrap() + 1);

    let now = |kind: &str| trouble == format!("{kind}:{}", all["calls"]);
    let (cut, lost) = (now("cut"), now("lost"));
    if cut {
        error("network", "connection reset");
    }

    let command: Vec<&str> = args.iter().map(String::as_str).take_while(|a| !a.starts_with("--")).collect();
    let new_table = |all: &mut Value, name: String| {
        assert!(flag("--fields").contains("incremental_number"));
        let tables = all["tables"].as_array_mut().unwrap();
        tables.push(json!({ "id": format!("tbl{}", tables.len() + 1), "name": name, "rows": [] }));
    };
    let data = match command[..] {
        ["whoami"] => json!({ "appId": "cli_fake" }),
        ["base", "+base-create"] => {
            all["tables"] = json!([]); // 新的一张表格
            new_table(&mut all, flag("--table-name"));
            json!({ "base": { "base_token": "bas1", "url": "https://fake/base/bas1" } })
        }
        ["base", "+table-create"] => {
            new_table(&mut all, flag("--name"));
            json!({})
        }
        ["base", "+table-list"] => json!({ "tables": all["tables"].as_array().unwrap().iter().map(|t| json!({ "id": t["id"], "name": t["name"] })).collect::<Vec<_>>() }),
        ["base", "+url-resolve"] => json!({ "base_token": flag("--url").rsplit('/').next().unwrap() }),
        ["drive", "+member-add"] => {
            assert_eq!((flag("--member-type").as_str(), flag("--perm").as_str()), ("appid", "edit"));
            json!({})
        }
        ["api", "POST", path] => {
            let mut body = String::new();
            std::io::stdin().read_to_string(&mut body).unwrap();
            let body: Value = serde_json::from_str(&body).unwrap();
            let token = serde_json::from_str::<Value>(&flag("--params")).unwrap()["client_token"].clone();
            let table = path.split('/').nth(7).unwrap();
            if !all["seen"].as_array().unwrap().contains(&token) {
                all["seen"].as_array_mut().unwrap().push(token);
                let table = all["tables"].as_array_mut().unwrap().iter_mut().find(|t| t["id"] == table).unwrap();
                let rows = table["rows"].as_array_mut().unwrap();
                for record in body["records"].as_array().unwrap() {
                    let mut row: Map<String, Value> = record["fields"].as_object().unwrap().clone();
                    // 真的数的是转义以后的长度
                    if row["内容"].to_string().encode_utf16().count() > 99_800 {
                        error("api", "TooLargeCell");
                    }
                    row.insert("编号".into(), json!((rows.len() + 1).to_string()));
                    // 真的会把空的格子读成 null，也会改写 <at …>
                    row.values_mut().filter(|v| **v == "").for_each(|v| *v = Value::Null);
                    let body = row["内容"].as_str().map(|s| s.replace("<at ", "\\<at "));
                    row.insert("内容".into(), json!(body));
                    rows.push(row.into());
                }
            }
            json!({ "records": [] })
        }
        ["base", "+record-list"] => {
            let filter: Value = serde_json::from_str(&flag("--filter-json")).unwrap();
            let after = filter["conditions"][0][2].as_i64().unwrap();
            let limit: usize = flag("--limit").parse().unwrap();
            let columns: Vec<String> = args.iter().zip(&args[1..]).filter(|(a, _)| *a == "--field-id").map(|(_, c)| c.clone()).collect();
            let table = all["tables"].as_array().unwrap().iter().find(|t| t["id"] == flag("--table-id")).unwrap();
            let rows: Vec<&Value> =
                table["rows"].as_array().unwrap().iter().filter(|r| r["编号"].as_str().unwrap().parse::<i64>().unwrap() > after).collect();
            let page: Vec<Vec<&Value>> = rows.iter().take(limit).map(|r| columns.iter().map(|c| &r[c]).collect()).collect();
            json!({ "fields": columns, "data": page, "has_more": rows.len() > limit })
        }
        _ => error("validation", &format!("假的 lark-cli 不认识：{}", args.join(" "))),
    };
    file.set_len(0).unwrap();
    file.rewind().unwrap();
    file.write_all(all.to_string().as_bytes()).unwrap();
    if lost {
        error("network", "timeout");
    }
    println!("{}", if command == ["whoami"] { data } else { json!({ "ok": true, "identity": who, "data": data }) });
}
