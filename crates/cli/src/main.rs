//! pl：在终端里记事、看清单。Agent、脚本和“快捷指令”都用它。
use plane_core::{who_words, Op, Placed, Project, Reply, Row, Snapshot, State, Store};
use std::io::{IsTerminal, Read};
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

const HELP: &str = "\
用法：
  pl add \"原话\" [--project 名字] [--due 2026-12-31]   记一件，时间、人和项目会自动认
  pl list [--project 名字] [--done] [--json]          按先后列出来
  pl show 12 [--json]                                 一件事的全部内容
  pl log 12 \"结论\"                                    记进展或结论
  pl step 12 \"一步\"                                   加一步
  pl done 12                                          做完；做完的再来一次就是重新打开
  pl set 12 [--title 标题] [--state 要做|在做|做完] [--due 日期|无] [--project 名字|无]
            [--who 陈工,周工|无] [--wait 编号|无] [--note 备注]
  pl order < order.json                               写回先后：[{\"id\":2,\"reason\":\"另一件在等它\"},{\"id\":1}]
  pl rm 12                                            删掉
  pl project [add 名字 | rename 旧名 新名 | keys 名字 词,词 | rm 名字]
  pl undo [编号]                                      撤销，不写编号就撤销自己最近一次
  pl backup 目录                                      备份
  pl sync                                             和别的 Mac 同步一次
  pl sync setup [--name 这台的名字]                   第一台：在飞书里建表格，打开同步
  pl sync join 链接 [--name 这台的名字]               其余几台：加入
  pl sync off | on | clear                            先停下 | 重新打开 | 没合上的看过了，清掉

每条命令都可以加 --as 名字 署名。在 Claude Code 里默认署名 Claude。
数据在 ~/Library/Application Support/Plane Lite，用环境变量 PL_DATA 可以换地方。";

type Fail = Box<dyn std::error::Error>;

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let spoken = spoken(args.clone());
    match run(&mut args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("没有成功：{e}");
            // 话不能丢，原样打印出来
            if let Some(text) = spoken {
                eprintln!("没记上的原话：{text}");
            }
            ExitCode::FAILURE
        }
    }
}

/// `pl add` 要记的那句话。取法和 `run` 里一样，不管参数写在哪、写没写全，都只去掉参数
fn spoken(mut args: Vec<String>) -> Option<String> {
    switch(&mut args, "--json");
    for name in ["--as", "--project", "--due"] {
        // 出错只有一种：参数写在最后，后面少了内容
        if flag(&mut args, name).is_err() {
            args.pop();
        }
    }
    if args.first().map(String::as_str) != Some("add") {
        return None;
    }
    Some(args[1..].join(" ")).filter(|text| !text.trim().is_empty())
}

fn run(args: &mut Vec<String>) -> Result<(), Fail> {
    let author = match flag(args, "--as")? {
        Some(name) => name,
        None if std::env::var_os("CLAUDECODE").is_some() => "Claude".into(),
        None => String::new(),
    };
    let json = switch(args, "--json");
    let command = if args.is_empty() { "list".to_string() } else { args.remove(0) };
    if ["help", "-h", "--help"].contains(&command.as_str()) {
        println!("{HELP}");
        return Ok(());
    }
    let mut store = Store::open(Store::default_dir())?;
    let mut act = |op: Op| store.run(op, &author);

    match command.as_str() {
        "add" => {
            let (project, due) = (flag(args, "--project")?, flag(args, "--due")?);
            let text = args.join(" ");
            args.clear();
            let reply = act(Op::Add { text, mute: vec![], view: String::new(), project, due })?;
            let names = store.snapshot()?.projects;
            return print_added(&reply, &names, json);
        }
        "list" => {
            let (project, done) = (flag(args, "--project")?, switch(args, "--done"));
            nothing_left(args)?;
            catch_up(&store);
            let snap = store.snapshot()?;
            let view = match project.as_deref() {
                None => String::new(),
                Some("无") => "none".into(),
                Some(name) => find_project(&snap.projects, name)?.to_string(),
            };
            return print_list(&snap, &view, done, json);
        }
        "show" => {
            let id = id(args)?;
            nothing_left(args)?;
            catch_up(&store);
            return print_item(&store, id, json);
        }
        "log" => {
            let id = id(args)?;
            say(&act(Op::Log { id, text: text(args) })?)
        }
        "step" => {
            let id = id(args)?;
            say(&act(Op::StepAdd { id, text: text(args) })?)
        }
        "done" => say(&act(Op::Check { id: id(args)? })?),
        "rm" => say(&act(Op::Remove { id: id(args)? })?),
        "set" => {
            let id = id(args)?;
            let mut ops = vec![];
            if let Some(text) = flag(args, "--title")? {
                ops.push(Op::Title { id, text });
            }
            if let Some(text) = flag(args, "--note")? {
                ops.push(Op::Note { id, text });
            }
            if let Some(s) = flag(args, "--state")? {
                ops.push(Op::State { id, state: State::read(&s).ok_or("进展只有 要做、在做、做完")? });
            }
            if let Some(d) = flag(args, "--due")? {
                ops.push(Op::Due { id, due: some(d) });
            }
            if let Some(p) = flag(args, "--project")? {
                let project = some(p).map(|p| store.snapshot().map_err(Fail::from).and_then(|s| find_project(&s.projects, &p))).transpose()?;
                ops.push(Op::Project { id, project });
            }
            if let Some(w) = flag(args, "--who")? {
                let who = some(w).map(|w| w.split([',', '，', '、']).map(String::from).collect()).unwrap_or_default();
                ops.push(Op::Give { id, who });
            }
            if let Some(w) = flag(args, "--wait")? {
                ops.push(Op::Wait { id, on: some(w).map(|w| number(&w)).transpose()? });
            }
            nothing_left(args)?;
            if ops.is_empty() {
                return Err("没写要改什么，看 pl help".into());
            }
            for op in ops {
                say(&store.run(op, &author)?);
            }
        }
        "order" => {
            nothing_left(args)?;
            if std::io::stdin().is_terminal() {
                return Err("先后要从标准输入传进来，看 pl help".into());
            }
            let mut body = String::new();
            std::io::stdin().read_to_string(&mut body)?;
            let order: Vec<Placed> = serde_json::from_str(&body).map_err(|e| format!("先后的格式不对：{e}"))?;
            say(&act(Op::Order { order })?)
        }
        "project" => {
            let sub = if args.is_empty() { String::new() } else { args.remove(0) };
            let word = |args: &mut Vec<String>| if args.is_empty() { Err(Fail::from("少写了项目名")) } else { Ok(args.remove(0)) };
            let all = store.snapshot()?.projects;
            let op = match sub.as_str() {
                "" => {
                    if json {
                        println!("{}", serde_json::to_string_pretty(&all)?);
                    }
                    for p in all.iter().filter(|_| !json) {
                        println!("{}{}", p.name, if p.keywords.is_empty() { String::new() } else { format!("（关键词：{}）", p.keywords.join("、")) });
                    }
                    return Ok(());
                }
                "add" => Op::AddProject { name: word(args)? },
                "rename" => Op::RenameProject { id: find_project(&all, &word(args)?)?, name: word(args)? },
                "rm" => Op::DropProject { id: find_project(&all, &word(args)?)? },
                "keys" => {
                    let id = find_project(&all, &word(args)?)?;
                    let keywords = args.drain(..).collect::<Vec<_>>().join(",").split([',', '，', '、']).map(String::from).collect();
                    Op::Keywords { id, keywords }
                }
                other => return Err(format!("不认识 project {other}，看 pl help").into()),
            };
            say(&store.run(op, &author)?)
        }
        "undo" => {
            let id = args.first().is_some().then(|| id(args)).transpose()?;
            say(&act(Op::Undo { id })?)
        }
        "sync" => return sync(&mut store, args),
        "backup" => {
            let to = if args.is_empty() { return Err("要写备份到哪个目录".into()) } else { args.remove(0) };
            store.backup(to.as_ref())?;
            println!("备份好了：{to}");
        }
        other => return Err(format!("不认识 {other}，看 pl help").into()),
    }
    nothing_left(args)
}

/// 看清单前先等多久。取一趟一般 2–3 秒
const WAIT: Duration = Duration::from_secs(5);

/// 打开了同步、又有一会儿没取过，就先取一次再看，不然别的 Mac 刚记的看不到。
/// 等不到就先看本机的，它在后台接着取；断网、出错都不影响看
fn catch_up(store: &Store) {
    if !Store::default_dir().join("sync.json").exists() || !store.fetch_due().unwrap_or(false) {
        return;
    }
    let quiet = Stdio::null;
    let Ok(pl) = std::env::current_exe() else { return };
    // 单独一组，在终端里按 ⌃C 停的只是看，不会把传到一半的也停掉
    let started = Command::new(pl).args(["sync", "--fetch"]).stdin(quiet()).stdout(quiet()).stderr(quiet()).process_group(0).spawn();
    let Ok(mut child) = started else { return };
    let end = Instant::now() + WAIT;
    while child.try_wait().is_ok_and(|done| done.is_none()) {
        if Instant::now() > end {
            eprintln!("别的 Mac 的改动还没取完，先看这台的。过几秒再看一次就有了");
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn sync(store: &mut Store, args: &mut Vec<String>) -> Result<(), Fail> {
    let dir = Store::default_dir();
    let (name, auto, fetch) = (flag(args, "--name")?, switch(args, "--auto"), switch(args, "--fetch"));
    if auto || fetch {
        nothing_left(args)?;
        return Ok(drop(if auto { plane_sync::auto(store, &dir) } else { plane_sync::fetch(store, &dir) }?));
    }
    let sub = if args.is_empty() { String::new() } else { args.remove(0) };
    let url = (sub == "join" && !args.is_empty()).then(|| args.remove(0));
    nothing_left(args)?;
    let said = match sub.as_str() {
        "" => plane_sync::sync(store, &dir),
        "setup" => plane_sync::setup(store, &dir, &name.unwrap_or_else(this_mac)),
        "join" => plane_sync::join(store, &dir, url.as_deref(), &name.unwrap_or_else(this_mac)),
        "off" | "on" => plane_sync::switch(store, &dir, sub == "off"),
        "clear" => Ok(format!("清掉了 {} 条", store.forget_missed()?)),
        other => Err(format!("不认识 sync {other}，看 pl help").into()),
    };
    // 没同步成，以前没合上的也要说
    let missed = store.sync_status()?.map(|s| s.missed).unwrap_or_default();
    if let Ok(said) = &said {
        println!("{said}");
    }
    if !missed.is_empty() {
        println!("\n没合上的 {} 条，看过后运行 pl sync clear：", missed.len());
        missed.iter().for_each(|m| println!("- {m}"));
    }
    said.map(drop)
}

/// 写进表格，好认出是哪一台
fn this_mac() -> String {
    let out = Command::new("scutil").args(["--get", "ComputerName"]).output();
    let name = out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    if name.is_empty() { "一台 Mac".into() } else { name }
}

fn say(r: &Reply) {
    let undo = r.undo.map(|n| format!("（撤销：pl undo {n}）")).unwrap_or_default();
    println!("{}{undo}", if r.message.is_empty() { "本来就是这样，没有变化" } else { &r.message });
}

fn print_added(r: &Reply, projects: &[Project], json: bool) -> Result<(), Fail> {
    if json {
        println!("{}", serde_json::to_string_pretty(r)?);
        return Ok(());
    }
    let Some(t) = &r.item else { return Ok(()) };
    let mut out = vec!["记下了".to_string()];
    if t.given() {
        out.push(format!("在{}手里", who_words(&t.who)));
    }
    if !t.due_words.is_empty() {
        out.push(format!("{}要", t.due_words));
    }
    if let Some(p) = projects.iter().find(|p| Some(p.id) == t.project_id) {
        out.push(format!("归到{}", p.name));
    }
    // 指明了项目却没找到时，要说出来
    let note = r.message.find('（').map(|i| r.message[i..].to_string()).unwrap_or_default();
    println!("{}{note}。#{}", out.join("，"), t.id);
    Ok(())
}

fn print_list(s: &Snapshot, view: &str, done: bool, json: bool) -> Result<(), Fail> {
    let rows: Vec<&Row> = if done { &s.done } else { &s.open }.iter().filter(|t| t.shown_in(view)).collect();
    if json {
        println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "today": s.today, "sorted": s.sorted, "projects": s.projects, "items": rows }))?);
        return Ok(());
    }
    let line = |i: usize, t: &Row| {
        let project = s.projects.iter().find(|p| Some(p.id) == t.project_id).map(|p| p.name.clone());
        let mut more: Vec<String> = vec![];
        more.extend(t.stuck_on.as_ref().map(|x| format!("等“{x}”")));
        more.extend(t.given().then(|| who_words(&t.who)));
        more.extend(project);
        more.extend((!t.due_words.is_empty() && !done).then(|| t.due_words.clone()));
        more.extend((!t.why.is_empty()).then(|| t.why.clone()));
        let mark = if t.state == State::Doing { "（在做）" } else { "" };
        println!("{i:>3}. {}{mark} #{}{}", t.title, t.id, if more.is_empty() { String::new() } else { format!("　{}", more.join("　")) });
    };
    if done {
        rows.iter().enumerate().for_each(|(i, t)| line(i + 1, t));
    } else {
        for (name, given) in [("我来做", false), ("交给别人", true)] {
            let part: Vec<_> = rows.iter().filter(|t| t.given() == given).collect();
            if !part.is_empty() {
                println!("{name} {} 件", part.len());
                part.iter().enumerate().for_each(|(i, t)| line(i + 1, t));
            }
        }
    }
    if rows.is_empty() {
        println!("{}", if done { "还没有做完的" } else { "都做完了" });
    }
    if s.sync.act {
        println!("同步：{}", s.sync.words);
    }
    if !s.sync.missed.is_empty() {
        println!("同步：有 {} 条没合上，运行 pl sync 看是哪几条", s.sync.missed.len());
    }
    Ok(())
}

fn print_item(store: &Store, id: i64, json: bool) -> Result<(), Fail> {
    let t = store.detail(id)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&t)?);
        return Ok(());
    }
    println!("#{} {}（{}）", t.row.id, t.row.title, t.row.state.name());
    let project = store.snapshot()?.projects.into_iter().find(|p| Some(p.id) == t.row.project_id).map(|p| p.name);
    let mut facts: Vec<String> = vec![];
    facts.extend(t.row.due.as_ref().map(|d| format!("时间：{}（{d}）", t.row.due_words)));
    facts.extend(project.map(|p| format!("项目：{p}")));
    facts.extend(t.row.given().then(|| format!("在谁手里：{}", t.row.who.join("、"))));
    facts.extend(t.row.stuck_on.as_ref().map(|x| format!("在等：{x}")));
    facts.extend((!t.row.why.is_empty()).then(|| t.row.why.clone()));
    facts.iter().for_each(|f| println!("{f}"));
    if !t.note.is_empty() {
        println!("\n{}", t.note);
    }
    if !t.steps.is_empty() {
        println!();
        t.steps.iter().for_each(|s| println!("[{}] {}", if s.done { "x" } else { " " }, s.text));
    }
    if !t.log.is_empty() {
        println!();
        t.log.iter().for_each(|l| println!("{} {}：{}", l.when, if l.author.is_empty() { "本人" } else { &l.author }, l.body));
    }
    Ok(())
}

// -------------------------------------------------------------------- 参数

fn flag(args: &mut Vec<String>, name: &str) -> Result<Option<String>, Fail> {
    let Some(i) = args.iter().position(|a| a == name) else { return Ok(None) };
    if i + 1 >= args.len() {
        return Err(format!("{name} 后面少了内容").into());
    }
    args.remove(i);
    Ok(Some(args.remove(i)))
}

fn switch(args: &mut Vec<String>, name: &str) -> bool {
    let n = args.len();
    args.retain(|a| a != name);
    args.len() < n
}

fn number(s: &str) -> Result<i64, Fail> {
    s.trim().trim_start_matches('#').parse().map_err(|_| format!("“{s}”不是编号").into())
}

fn id(args: &mut Vec<String>) -> Result<i64, Fail> {
    if args.is_empty() {
        return Err("少写了编号".into());
    }
    number(&args.remove(0))
}

fn text(args: &mut Vec<String>) -> String {
    args.drain(..).collect::<Vec<_>>().join(" ")
}

fn some(s: String) -> Option<String> {
    (s != "无" && !s.is_empty()).then_some(s)
}

fn find_project(all: &[Project], name: &str) -> Result<i64, Fail> {
    all.iter().find(|p| p.name == name).map(|p| p.id).ok_or_else(|| format!("没有“{name}”这个项目").into())
}

fn nothing_left(args: &[String]) -> Result<(), Fail> {
    if args.is_empty() { Ok(()) } else { Err(format!("多出来的内容：{}", args.join(" ")).into()) }
}
