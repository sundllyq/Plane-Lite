//! 几台 Mac 同步里联网的那一半：什么时候传、什么时候取、出了问题怎么说。
//! 怎么合由 `core` 决定，和飞书怎么说话在 `feishu.rs`。只有 `pl` 用它，常驻的浮窗里不放联网的代码。

mod feishu;

use feishu::{Feishu, LOGIN};
pub use feishu::Trouble;
use plane_core::{Archive, Line, Stop, Store};
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;

const NAME: &str = "Plane Lite 同步（程序在用，不要手工改）";
const TABLES: [&str; 2] = ["改动", "存档"];
/// 写进去的一般马上就能读到。偶尔慢一点，就等一下再读
const TRIES: u32 = 5;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// `sync.json`：表格在哪、`lark-cli` 在哪。不存密钥和登录信息
#[derive(Default, Serialize, Deserialize)]
struct Config {
    url: String,
    base: String,
    changes: String,
    archives: String,
    lark: PathBuf,
    #[serde(default)]
    off: bool,
}

impl Config {
    fn load(dir: &Path) -> Result<Option<Config>> {
        match std::fs::read(dir.join("sync.json")) {
            Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes).map_err(|e| format!("sync.json 读不懂：{e}"))?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// 先写到旁边再换过来，中途断电也不会只剩一半
    fn save(&self, dir: &Path) -> Result<()> {
        let half = dir.join("sync.json.new");
        std::fs::write(&half, serde_json::to_vec_pretty(self)?)?;
        Ok(std::fs::rename(half, dir.join("sync.json"))?)
    }
}

/// 同一时间只有一个在同步。拿着它的程序退出，锁就放开
fn lock(dir: &Path) -> Result<Option<File>> {
    let file = File::create(dir.join("sync.lock"))?;
    Ok(file.try_lock().is_ok().then_some(file))
}

const BUSY: &str = "已经有一个在同步了，等它做完再试";
const NOT_YET: &str = "还没有打开同步。第一台 Mac 运行 pl sync setup，其余的运行 pl sync join 链接";

/// 第一台：建表格，把现有的清单存成第一份存档
pub fn setup(store: &mut Store, dir: &Path, name: &str) -> Result<String> {
    let _lock = lock(dir)?.ok_or(BUSY)?;
    // 上次做到一半断了，就接着做，不再建新的表格
    let mut config = Config::load(dir)?.unwrap_or_default();
    let feishu = Feishu::new(&config.lark)?;
    let opened = store.sync_status()?.is_some();
    if opened && (config.archives.is_empty() || !feishu.since(&config.base, &config.archives, 0)?.is_empty()) {
        return Err(format!("已经打开同步了，表格在 {}", config.url).into());
    }
    config.lark = feishu.lark().into();
    if config.base.is_empty() {
        (config.base, config.url) = feishu.create_base(NAME, TABLES[0])?;
        config.save(dir)?;
    }
    if config.archives.is_empty() {
        if feishu.find_tables(&config.base, TABLES).is_err() {
            feishu.create_table(&config.base, TABLES[1])?;
        }
        [config.changes, config.archives] = feishu.find_tables(&config.base, TABLES)?;
        config.save(dir)?;
    }
    let app = feishu.let_app_in(&config.base);
    if !opened {
        let (uid, lines) = announce(store, &feishu, &config, name, 0)?;
        store.join(&uid, None, &lines)?;
    }
    feishu.put(&config.base, &config.archives, &store.archive_lines()?)?;
    let mut said = format!("同步打开了，这是第一台。\n表格：{}\n在别的 Mac 上运行：pl sync join '{}'", config.url, config.url);
    if let Err(e) = app {
        said += &format!("\n应用没有加进表格，飞书登录过期时会停下来等你重新登录（{e}）");
    }
    Ok(said)
}

/// 其余几台：先换成存档，再把自己原有的并进去。数据是拷来的，也用它重新加入
pub fn join(store: &mut Store, dir: &Path, url: Option<&str>, name: &str) -> Result<String> {
    let _lock = lock(dir)?.ok_or(BUSY)?;
    let mut config = Config::load(dir)?.unwrap_or_default();
    let feishu = Feishu::new(&config.lark)?;
    config.lark = feishu.lark().into();
    let again = store.sync_status()?.is_some();
    match url {
        Some(url) => {
            let base = feishu.find_base(url)?;
            // 从备份恢复的没有 sync.json，不知道原来是哪一张，就用这次写的
            if again && !config.base.is_empty() && base != config.base {
                return Err(format!("这台 Mac 已经在用另一张表格同步了：{}", config.url).into());
            }
            [config.changes, config.archives] = feishu.find_tables(&base, TABLES)?;
            (config.base, config.url) = (base, url.into());
        }
        None if config.base.is_empty() => return Err("要写上表格的链接：pl sync join 链接".into()),
        None => {}
    }
    if again && pull(store, &feishu, &config, &[])?.stop != Some(Stop::Twin) {
        config.save(dir)?;
        return Ok("这台 Mac 已经加入了，不用再加".into());
    }
    let archive = Archive::newest(&feishu.since(&config.base, &config.archives, 0)?).ok_or("表格里没有能用的存档，第一台可能还没有打开同步")?;
    let (uid, lines) = announce(store, &feishu, &config, name, archive.at)?;
    let joined = store.join(&uid, Some(&archive), &lines)?;
    config.off = false;
    config.save(dir)?;
    let _ = feishu.let_app_in(&config.base); // 已经在里面的，再加一次不要紧
    let mut said = format!("加入好了，现在一共 {} 件没做完", store.snapshot()?.open.len());
    if !joined.renumbered.is_empty() {
        said += &format!("。这台{}的 {} 件换了编号：", if again { "没传成" } else { "原有" }, joined.renumbered.len());
        for (old, new) in joined.renumbered {
            said += &format!("\n#{old} → #{new}");
        }
        said += "\n加入前的样子留在数据目录的 backups 里";
    }
    // 已经加入了。这一次没传成也不算失败，不然新旧编号就看不到了
    let sent = go(store, &config).unwrap_or_else(|e| e.to_string());
    Ok(format!("{said}\n{sent}"))
}

/// 传待传的，取新的
pub fn sync(store: &mut Store, dir: &Path) -> Result<String> {
    let config = opened(store, dir)?;
    if config.off {
        return Ok("同步停着，改动先攒在这台。重新打开：pl sync on".into());
    }
    let Some(_lock) = lock(dir)? else { return Ok(BUSY.into()) };
    go(store, &config)
}

/// 浮窗和主窗口到时候叫起来的。前一个还没跑完就排在它后面；刚同步过、又没有新改动，就什么也不做
pub fn auto(store: &mut Store, dir: &Path) -> Result<String> {
    if opened(store, dir)?.off {
        return Ok(String::new());
    }
    let lock = File::create(dir.join("sync.lock"))?;
    lock.lock()?;
    // 排队的时候可能停掉了，也可能换了表格
    let config = opened(store, dir)?;
    if config.off || !store.sync_due()? {
        return Ok(String::new());
    }
    go(store, &config)
}

/// 看清单前用的：只取，不传。传一趟要久得多，看的人不用等
pub fn fetch(store: &mut Store, dir: &Path) -> Result<String> {
    if opened(store, dir)?.off {
        return Ok(String::new());
    }
    let lock = File::create(dir.join("sync.lock"))?;
    lock.lock()?;
    let config = opened(store, dir)?;
    if config.off || !store.fetch_due()? {
        return Ok(String::new());
    }
    store.fetched()?;
    // 出了问题这里不说，下一次完整的同步会碰到同样的问题，由它记下来
    pull(store, &Feishu::new(&config.lark)?, &config, &[])?;
    Ok(String::new())
}

fn opened(store: &Store, dir: &Path) -> Result<Config> {
    Ok(Config::load(dir)?.filter(|c| !c.base.is_empty() && store.sync_status().is_ok_and(|s| s.is_some())).ok_or(NOT_YET)?)
}

/// 同步一次，记下结果，主窗口好告诉本人
fn go(store: &mut Store, config: &Config) -> Result<String> {
    let mut expired = false;
    let done = Feishu::new(&config.lark).map_err(Into::into).and_then(|feishu| {
        let said = exchange(store, &feishu, config);
        expired = feishu.login_expired();
        said
    });
    match done {
        Ok(said) if expired => {
            let words = format!("飞书登录过期了，现在用的是应用身份，会慢一些。有空运行：{LOGIN}");
            store.sync_ended(&words, true)?;
            Ok(format!("{said}。{words}"))
        }
        Ok(said) => {
            store.sync_ended("", false)?;
            Ok(said)
        }
        Err(e) => {
            // 断网、飞书一时不答应，过一会儿自己会好，先不打扰
            let passing = matches!(e.downcast_ref(), Some(Trouble::Offline | Trouble::Other(_)));
            store.sync_ended(&e.to_string(), !passing)?;
            let words = store.sync_note()?.words;
            Err(if words.is_empty() { e } else { words.into() })
        }
    }
}

/// 停下或重新打开。停着的时候照样记下要传的，编号也照旧，重新打开就接着传
pub fn switch(store: &Store, dir: &Path, off: bool) -> Result<String> {
    let mut config = opened(store, dir)?;
    config.off = off;
    config.save(dir)?;
    store.sync_ended(if off { "同步停着" } else { "" }, false)?;
    Ok(if off { "同步停下了。改动先攒在这台，重新打开后会接着传：pl sync on" } else { "同步重新打开了" }.into())
}

/// 往信箱里写一行“我来了”，再取回 `after` 之后的全部，直到看见自己那行
fn announce(store: &Store, feishu: &Feishu, config: &Config, name: &str, after: i64) -> Result<(String, Vec<Line>)> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
    let uid = format!("join-{now:x}-{:x}", std::process::id());
    feishu.put(&config.base, &config.changes, &[store.join_line(&uid, name)?])?;
    for tried in 0..TRIES {
        std::thread::sleep(Duration::from_secs(tried.into()));
        let lines = feishu.since(&config.base, &config.changes, after)?;
        if lines.iter().any(|l| l.uid == uid) {
            return Ok((uid, lines));
        }
    }
    Err("写进去了，却一直读不到，过一会儿再试".into())
}

struct Pulled {
    /// 别的 Mac 的改动合了几次
    others: usize,
    stop: Option<Stop>,
}

/// 取新的，一直取到自己刚传的 `sent` 都读回来为止
fn pull(store: &mut Store, feishu: &Feishu, config: &Config, sent: &[Line]) -> Result<Pulled> {
    let mut others = 0;
    let mut stop = None;
    for tried in 0..TRIES {
        std::thread::sleep(Duration::from_secs(tried.into()));
        let status = store.sync_status()?.ok_or(NOT_YET)?;
        let lines = feishu.since(&config.base, &config.changes, status.at)?;
        let merged = store.merge(&lines)?;
        let after = store.sync_status()?.ok_or(NOT_YET)?;
        let mine = format!("{}-", status.machine);
        others += lines.iter().filter(|l| l.seq <= after.at && l.part == 1 && !l.uid.starts_with(&mine) && !l.is_chore()).count();
        stop = merged.stop;
        // 要更新、要重新加入的，再读也没用；缺号和没到齐的，再读一次
        let waiting = store.waiting_for(sent)?;
        if matches!(stop, Some(Stop::Newer | Stop::Twin)) || (stop.is_none() && !waiting) {
            break;
        }
    }
    Ok(Pulled { others, stop })
}

fn exchange(store: &mut Store, feishu: &Feishu, config: &Config) -> Result<String> {
    let lines = store.outgoing()?;
    // 领编号的那种不用跟人说
    let sent = lines.iter().filter(|l| l.part == 1 && !l.is_chore()).count();
    feishu.put(&config.base, &config.changes, &lines)?;
    let pulled = pull(store, feishu, config, &lines)?;
    match pulled.stop {
        Some(Stop::Newer) => return Err("别的 Mac 用了更新的版本，这台要更新 Plane Lite 才能接着同步。这台照常能记，改动都留着".into()),
        Some(Stop::Twin) => return Err("这份数据是从别的 Mac 或旧备份拷来的，要重新加入：pl sync join。这台没传成的会带过去，换上新编号".into()),
        Some(Stop::Missing { from, to }) => return Err(format!("表格里缺了第 {from} 到第 {to} 号，可能被手工删了。先停在这里，这台照常能记").into()),
        Some(Stop::Partial) | None => {}
    }
    let mut said: Vec<String> = vec![];
    said.extend((sent > 0).then(|| format!("传了 {sent} 次改动")));
    said.extend((pulled.others > 0).then(|| format!("收到 {} 次", pulled.others)));
    Ok(if said.is_empty() { "没有新的改动".into() } else { said.join("，") })
}
