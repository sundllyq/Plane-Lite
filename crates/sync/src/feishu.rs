//! 飞书多维表格当信箱。全部经过本机的 `lark-cli`，登录和密钥都由它管，这里不碰。

use plane_core::Line;
use serde_json::{json, Value};
use std::cell::Cell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

/// 一次请求最多写几行、多少字。一次改动拆成的几行不会分到两次请求里
const ROWS: usize = 200;
const CHARS: usize = 400_000;
/// 一次最多读几行，`lark-cli` 的上限
const PAGE: usize = 200;
/// 一次请求最多等多久。网络卡住时不能一直等，不然后面的同步都排不上
const LONGEST: Duration = Duration::from_secs(90);
/// 重新登录要用的命令
pub const LOGIN: &str = "lark-cli auth login --domain base --domain drive";
/// 两张表的列都一样。第一列在飞书里最显眼，放人能看懂的说明
const COLUMNS: [&str; 8] = ["说明", "编号", "谁", "时间", "改动代号", "第几段", "格式版本", "内容"];

#[derive(Debug)]
pub enum Trouble {
    /// 连不上
    Offline,
    /// 登录过期，或者从来没登录
    Login,
    /// 没装，或者装了没配置
    NoLark,
    Other(String),
}

impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Trouble::Offline => write!(f, "连不上飞书"),
            Trouble::Login => write!(f, "飞书要重新登录，运行：{LOGIN}"),
            Trouble::NoLark => write!(f, "lark-cli 没有装好。先运行 npm install -g @larksuite/cli，再运行 lark-cli config init --new，最后登录：{LOGIN}"),
            Trouble::Other(what) => write!(f, "飞书没有答应：{what}"),
        }
    }
}

impl std::error::Error for Trouble {}

type Result<T> = std::result::Result<T, Trouble>;

pub struct Feishu {
    lark: PathBuf,
    /// 本人身份快，应用身份不会过期。平时用本人的，过期了换成应用
    as_app: Cell<bool>,
}

impl Feishu {
    pub fn new(lark: &Path) -> Result<Feishu> {
        Ok(Feishu { lark: find_lark(lark).ok_or(Trouble::NoLark)?, as_app: Cell::new(false) })
    }

    pub fn lark(&self) -> &Path {
        &self.lark
    }

    /// 登录过期，这次是用应用身份传的
    pub fn login_expired(&self) -> bool {
        self.as_app.get()
    }

    fn call(&self, args: &[&str], input: &str) -> Result<Value> {
        if !self.as_app.get() {
            match self.call_as("user", args, input) {
                Err(Trouble::Login) => self.as_app.set(true),
                done => return done,
            }
        }
        self.call_as("bot", args, input).map_err(|e| match e {
            Trouble::Other(what) => Trouble::Other(format!("{what}。这次用的是应用身份，因为登录过期了，可以先重新登录：{LOGIN}")),
            e => e,
        })
    }

    fn call_as(&self, who: &str, args: &[&str], input: &str) -> Result<Value> {
        let failed = |e: std::io::Error| Trouble::Other(format!("lark-cli 没有跑起来：{e}"));
        let child = Command::new(&self.lark)
            .args(args)
            .args(["--as", who])
            .env("LARKSUITE_CLI_NO_UPDATE_NOTIFIER", "1")
            .env("LARKSUITE_CLI_NO_SKILLS_NOTIFIER", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(failed)?;
        let (ok, out, err) = finish(child, input, LONGEST).map_err(failed)?.ok_or(Trouble::Offline)?;
        read_answer(ok, &out, &err)
    }

    // ---------------------------------------------------------------- 表格

    /// 建一个新的多维表格，返回它的代号和网址
    pub fn create_base(&self, name: &str, table: &str) -> Result<(String, String)> {
        let fields = fields();
        let made = self.call_as("user", &["base", "+base-create", "--name", name, "--table-name", table, "--fields", &fields], "")?;
        let word = |key: &str| made["base"][key].as_str().map(String::from).ok_or_else(|| odd("建表格"));
        Ok((word("base_token")?, word("url")?))
    }

    pub fn create_table(&self, base: &str, name: &str) -> Result<()> {
        self.call_as("user", &["base", "+table-create", "--base-token", base, "--name", name, "--fields", &fields()], "").map(drop)
    }

    /// 把 `lark-cli` 用的应用加进表格，登录过期时才能接着同步
    pub fn let_app_in(&self, base: &str) -> Result<()> {
        let app = self.call_as("user", &["whoami"], "")?;
        let id = app["appId"].as_str().ok_or_else(|| odd("看是哪个应用"))?;
        let args = ["drive", "+member-add", "--token", base, "--type", "bitable", "--member-type", "appid", "--member-id", id, "--perm", "edit", "--yes"];
        self.call_as("user", &args, "").map(drop)
    }

    pub fn find_base(&self, url: &str) -> Result<String> {
        let found = self.call(&["base", "+url-resolve", "--url", url], "")?;
        found["base_token"].as_str().map(String::from).ok_or_else(|| Trouble::Other("这个链接不是多维表格".into()))
    }

    /// 表的代号，按给的名字找
    pub fn find_tables<const N: usize>(&self, base: &str, names: [&str; N]) -> Result<[String; N]> {
        let all = self.call(&["base", "+table-list", "--base-token", base], "")?;
        let id = |name: &str| all["tables"].as_array()?.iter().find(|t| t["name"] == name)?["id"].as_str().map(String::from);
        let ids: Vec<String> = names.iter().filter_map(|n| id(n)).collect();
        ids.try_into().map_err(|_| Trouble::Other("这个多维表格不是 Plane Lite 同步用的".into()))
    }

    // ---------------------------------------------------------------- 写和读

    pub fn put(&self, base: &str, table: &str, lines: &[Line]) -> Result<()> {
        let path = format!("/open-apis/bitable/v1/apps/{base}/tables/{table}/records/batch_create");
        for lines in batches(lines) {
            let records: Vec<Value> = lines.iter().map(|l| json!({ "fields": to_row(l) })).collect();
            let params = json!({ "client_token": token(table, lines) }).to_string();
            self.call(&["api", "POST", &path, "--params", &params, "--data", "-"], &json!({ "records": records }).to_string())?;
        }
        Ok(())
    }

    /// 编号大于 `after` 的全部，按编号排。不能按行数翻页，前面的旧行一清掉就会漏
    pub fn since(&self, base: &str, table: &str, after: i64) -> Result<Vec<Line>> {
        let mut out: Vec<Line> = vec![];
        loop {
            let last = out.last().map_or(after, |l| l.seq);
            let filter = json!({ "logic": "and", "conditions": [["编号", ">", last]] }).to_string();
            let sort = json!([{ "field": "编号", "desc": false }]).to_string();
            let limit = PAGE.to_string();
            let mut args = vec!["base", "+record-list", "--base-token", base, "--table-id", table, "--filter-json", &filter, "--sort-json", &sort];
            for column in COLUMNS {
                args.extend(["--field-id", column]);
            }
            args.extend(["--limit", &limit, "--format", "json"]);
            let page = self.call(&args, "")?;
            let mut lines = read_page(&page)?;
            lines.retain(|l| l.seq > last);
            lines.sort_by_key(|l| l.seq);
            let more = page["has_more"] == true && !lines.is_empty();
            out.extend(lines);
            if !more {
                return Ok(out);
            }
        }
    }
}

/// 等它跑完，返回成没成功和两边的输出。到时间还没完就停掉它，返回空
fn finish(mut child: Child, input: &str, longest: Duration) -> std::io::Result<Option<(bool, Vec<u8>, Vec<u8>)>> {
    fn read(from: Option<impl Read + Send + 'static>) -> Receiver<Vec<u8>> {
        let (done, all) = channel();
        std::thread::spawn(move || {
            let mut bytes = vec![];
            let _ = from.map(|mut f| f.read_to_end(&mut bytes));
            let _ = done.send(bytes);
        });
        all
    }
    let end = Instant::now() + longest;
    let (to, input) = (child.stdin.take(), input.to_string());
    // 它可能没读完就报错退出，写不进去不要紧，看它怎么说
    std::thread::spawn(move || to.map(|mut to| to.write_all(input.as_bytes())));
    let (out, err) = (read(child.stdout.take()), read(child.stderr.take()));
    // 输出读到头，就是它退出了
    let wait = |from: Receiver<Vec<u8>>| from.recv_timeout(end.saturating_duration_since(Instant::now())).ok();
    let Some((out, err)) = wait(out).zip(wait(err)) else {
        child.kill()?;
        child.wait()?;
        return Ok(None);
    };
    Ok(Some((child.wait()?.success(), out, err)))
}

fn odd(what: &str) -> Trouble {
    Trouble::Other(format!("{what}时，lark-cli 的回答看不懂，可能要更新它"))
}

fn fields() -> String {
    let kind = |name: &str| match name {
        "编号" => json!({ "name": name, "type": "auto_number", "style": { "rules": [{ "type": "incremental_number", "length": 1 }] } }),
        "格式版本" => json!({ "name": name, "type": "number" }),
        _ => json!({ "name": name, "type": "text" }),
    };
    Value::Array(COLUMNS.iter().map(|c| kind(c)).collect()).to_string()
}

fn to_row(l: &Line) -> Value {
    json!({
        "说明": l.summary,
        "谁": if l.author.is_empty() { "本人" } else { &l.author },
        "时间": l.created_at,
        "改动代号": l.uid,
        "第几段": format!("{}/{}", l.part, l.parts),
        "格式版本": l.format,
        "内容": l.body,
    })
}

fn read_page(page: &Value) -> Result<Vec<Line>> {
    let names: Vec<&str> = page["fields"].as_array().map(|f| f.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    let rows = page["data"].as_array().ok_or_else(|| odd("取改动"))?;
    let place = |name: &str| names.iter().position(|n| *n == name).ok_or_else(|| odd("取改动"));
    let at = COLUMNS.map(place);
    let read = |row: &Value| {
        let cell = |name: &str| COLUMNS.iter().position(|c| *c == name).and_then(|i| at[i].as_ref().ok()).map_or(&Value::Null, |i| &row[*i]);
        let text = |name: &str| cell(name).as_str().unwrap_or_default().to_string();
        let (part, parts) = text("第几段").split_once('/').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).unwrap_or((0, 2));
        Some(Line {
            seq: cell("编号").as_str().and_then(|n| n.parse().ok()).or(cell("编号").as_i64())?,
            uid: text("改动代号"),
            part,
            parts,
            format: cell("格式版本").as_f64().unwrap_or(0.0) as i64,
            author: text("谁"),
            summary: text("说明"),
            created_at: text("时间"),
            body: text("内容"),
        })
    };
    if at.iter().any(|p| p.is_err()) {
        return Err(odd("取改动"));
    }
    rows.iter().map(|row| read(row).ok_or_else(|| odd("取改动"))).collect()
}

/// 按先后分成几次请求，同一次改动的几行总在一起
fn batches(lines: &[Line]) -> Vec<&[Line]> {
    let (mut out, mut from, mut size, mut at) = (vec![], 0, 0, 0);
    while at < lines.len() {
        let same = lines[at..].iter().take_while(|l| l.uid == lines[at].uid).count();
        let chars: usize = lines[at..at + same].iter().map(|l| l.body.encode_utf16().count()).sum();
        if at > from && (at + same - from > ROWS || size + chars > CHARS) {
            out.push(&lines[from..at]);
            (from, size) = (at, 0);
        }
        size += chars;
        at += same;
    }
    if from < lines.len() {
        out.push(&lines[from..]);
    }
    out
}

/// 同样的内容再传一次，飞书看到同一个代号就不会写成两份。要写成 UUID 的样子
fn token(table: &str, lines: &[Line]) -> String {
    let half = |salt: u8| {
        let mut h = DefaultHasher::new();
        (salt, table).hash(&mut h);
        lines.iter().for_each(|l| (&l.uid, l.part, &l.body).hash(&mut h));
        h.finish()
    };
    let (a, b) = (half(1), half(2));
    format!("{:08x}-{:04x}-4{:03x}-a{:03x}-{:012x}", a >> 32, a >> 16 & 0xffff, a & 0xfff, b >> 48 & 0xfff, b & 0xffff_ffff_ffff)
}

fn read_answer(ok: bool, out: &[u8], err: &[u8]) -> Result<Value> {
    // 几个 lark-cli 同时跑时，前面会多一行 [WARN]，从第一个大括号开始才是回答
    let json = |bytes: &[u8]| -> Option<Value> {
        let text = String::from_utf8_lossy(bytes);
        serde_json::Deserializer::from_str(&text[text.find('{')?..]).into_iter().next()?.ok()
    };
    if ok {
        let mut answer = json(out).ok_or_else(|| odd("办事"))?;
        // whoami 直接给内容，别的都包在 data 里
        return Ok(if answer["data"].is_null() { answer } else { answer["data"].take() });
    }
    let answer = json(err).or_else(|| json(out)).unwrap_or_default();
    let error = &answer["error"];
    Err(match error["type"].as_str() {
        Some("network") => Trouble::Offline,
        Some("authentication") => Trouble::Login,
        Some("config") => Trouble::NoLark,
        _ => {
            let code = error["code"].as_i64().map(|c| format!("（{c}）")).unwrap_or_default();
            Trouble::Other(format!("{}{code}", error["message"].as_str().unwrap_or("没有说原因")))
        }
    })
}

/// 找 `lark-cli`。从 App 里启动时没有终端的 PATH，所以常用的几个地方也看一下
fn find_lark(saved: &Path) -> Option<PathBuf> {
    // 测试用：写了 PL_LARK 就只用它。它不在也不去找别的，不然会连上真的飞书
    if let Some(only) = std::env::var_os("PL_LARK") {
        return Some(PathBuf::from(only)).filter(|p| p.is_file());
    }
    if saved.is_file() {
        return Some(saved.into());
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let usual = ["/opt/homebrew/bin".into(), "/usr/local/bin".into(), home.join(".local/bin"), home.join(".npm-global/bin")];
    let found = std::env::split_paths(&path).chain(usual).map(|dir| dir.join("lark-cli")).find(|p| p.is_file())?;
    // npm 装的外面包了一层脚本，要有 node 才能跑。里面那个可以直接用
    let real = found.canonicalize().ok()?;
    let inner = real.parent()?.parent().map(|dir| dir.join("bin/lark-cli")).filter(|p| p.is_file());
    Some(inner.filter(|_| real.extension().is_some_and(|e| e == "js")).unwrap_or(real))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(uid: &str, part: i64, parts: i64, size: usize) -> Line {
        Line { seq: 0, uid: uid.into(), part, parts, format: 1, author: String::new(), summary: "改好了".into(), created_at: "t".into(), body: "中".repeat(size) }
    }

    #[test]
    fn one_change_stays_in_one_request() {
        let mut lines: Vec<Line> = (0..199).map(|i| line(&format!("1-{i}"), 1, 1, 10)).collect();
        lines.extend((1..=3).map(|k| line("1-199", k, 3, 10)));
        assert_eq!(batches(&lines).iter().map(|b| b.len()).collect::<Vec<_>>(), [199, 3]);
        let lines = [line("a", 1, 1, 300_000), line("b", 1, 1, 90_000), line("c", 1, 2, 90_000), line("c", 2, 2, 5)];
        assert_eq!(batches(&lines).iter().map(|b| b.len()).collect::<Vec<_>>(), [2, 2]);
        assert!(batches(&[]).is_empty());
    }

    #[test]
    fn tokens_look_like_uuids() {
        let (a, b) = (token("t", &[line("1-1", 1, 1, 3)]), token("t", &[line("1-1", 1, 1, 4)]));
        assert_ne!(a, b);
        assert_eq!(a, token("t", &[line("1-1", 1, 1, 3)]));
        assert_eq!(a.split('-').map(str::len).collect::<Vec<_>>(), [8, 4, 4, 4, 12]);
    }

    #[test]
    fn a_stuck_one_is_stopped() {
        let sh = |script: &str| Command::new("/bin/sh").args(["-c", script]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let from = Instant::now();
        // 不读也不退出，要写给它的还塞不进管道
        assert!(finish(sh("exec sleep 20"), &"x".repeat(300_000), Duration::from_millis(200)).unwrap().is_none());
        assert!(from.elapsed() < Duration::from_secs(5));
        let long = "中".repeat(200_000);
        let (ok, out, err) = finish(sh("echo 坏了 >&2; cat; exit 3"), &long, LONGEST).unwrap().unwrap();
        assert_eq!((ok, out.len(), String::from_utf8(err).unwrap().trim()), (false, long.len(), "坏了"));
    }

    #[test]
    fn answers() {
        let data = read_answer(true, br#"{"ok":true,"data":{"x":1}}"#, b"").unwrap();
        assert_eq!(data["x"], 1);
        let fail = |err: &str| read_answer(false, b"", err.as_bytes()).unwrap_err();
        assert!(matches!(fail("[WARN] local DPoP setup failed\n{\"ok\":false,\"error\":{\"type\":\"network\"}}"), Trouble::Offline));
        assert!(matches!(fail(r#"{"ok":false,"error":{"type":"authentication","subtype":"token_missing"}}"#), Trouble::Login));
        assert_eq!(fail(r#"{"ok":false,"error":{"type":"api","code":1254130,"message":"TooLargeCell"}}"#).to_string(), "飞书没有答应：TooLargeCell（1254130）");
        assert_eq!(fail("").to_string(), "飞书没有答应：没有说原因");
    }

    #[test]
    fn hand_made_rows_are_still_lines() {
        let mut names: Vec<&str> = COLUMNS.to_vec();
        names.reverse();
        let page = json!({ "fields": names, "data": [[null, null, null, null, null, null, "7", null]] });
        let lines = read_page(&page).unwrap();
        assert_eq!((lines[0].seq, lines[0].format, lines[0].body.as_str()), (7, 0, ""));
        assert!(read_page(&json!({ "fields": ["编号"], "data": [] })).is_err(), "少了列");
    }
}
