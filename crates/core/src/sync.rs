//! 几台 Mac 同步里不联网的那一半：把改动写成 JSON，按编号合进来，分编号，加入。
//! 规则见 docs/architecture.md 的“几台 Mac 同步”。
//!
//! 清单里的内容 = 已经确认的 + 本机待传的。已经确认的只由信箱里的编号决定，每台 Mac 都一样。
//! 合并时先收起待传的，按编号合进新的，再把待传的放回去。

use crate::error::{Error, Result};
use crate::model::SyncNote;
use crate::store::{Store, UNDOABLE};
use rusqlite::fallible_streaming_iterator::FallibleStreamingIterator;
use rusqlite::hooks::Action;
use rusqlite::session::{invert_strm, ChangesetIter, ConflictAction};
use rusqlite::types::{Value as Cell, ValueRef};
use rusqlite::{params, params_from_iter, ErrorCode, OptionalExtension};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;

/// 改动内容的写法。看到更大的就停下，提示更新
const FORMAT: i64 = 1;
/// `#` 编号一次领多少个，剩不到多少时再领
const TAKE: i64 = 50;
const LOW: i64 = 25;
/// 信箱里一格最多写多少，按 `weight` 算。飞书到 10 万就拒绝，留一点余地
const CELL: usize = 90_000;
/// 一次改动最多拆成几行，要能放进同一次请求
const PARTS: i64 = 200;
/// 存档的代号开头，后面是指纹
const ARCHIVE: &str = "archive-";
/// 领一段编号
const RANGE: &str = r#"[{"t":"range"}]"#;

/// 要传的表和列，第一列是主键，顺序和建表时一样。取回来的内容只认这些
const TABLES: [(&str, &[&str]); 6] = [
    ("projects", &["id", "name", "color", "keywords", "created_at"]),
    ("people", &["name", "color"]),
    (
        "items",
        &[
            "id", "title", "raw_text", "note", "project_id", "due", "state", "who", "waits_for", "rank", "pinned", "reason",
            "author", "created_at", "done_at",
        ],
    ),
    ("steps", &["id", "item_id", "text", "done", "created_at"]),
    ("log_entries", &["id", "item_id", "author", "body", "created_at"]),
    ("meta", &["key", "value"]),
];
/// 待传的改动要录的表：上面几张，加上同名项目的对应关系
const SHARED: [&str; 7] = ["projects", "people", "items", "steps", "log_entries", "meta", "same_projects"];

/// 信箱里的一行。一次改动一般是一行，太长时拆成几行
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// 信箱给的编号，从 1 开始。还没传时是 0
    pub seq: i64,
    /// 改动代号，同一次改动重传时不变
    pub uid: String,
    /// 第几段、共几段
    pub part: i64,
    pub parts: i64,
    pub format: i64,
    pub author: String,
    pub summary: String,
    pub created_at: String,
    pub body: String,
}

/// 合到一半停下的原因
#[derive(Clone, Debug, PartialEq)]
pub enum Stop {
    /// 缺了这几号，要从头重读
    Missing { from: i64, to: i64 },
    /// 最后一次改动的几段还没到齐，下次再取
    Partial,
    /// 别的 Mac 用了更新的写法，要更新 App
    Newer,
    /// 有“自己”传的、自己却不记得的改动：这份数据是从别处拷来的，要重新加入
    Twin,
}

impl Line {
    /// 不是人做的改动：领编号、加入同步
    pub fn is_chore(&self) -> bool {
        self.body == RANGE || self.body.starts_with(r#"[{"t":"join""#)
    }

    /// 太长的拆成一格放得下的几行，要放在同一次请求里传
    fn split(self) -> Vec<Line> {
        let bodies = split(&self.body);
        let parts = bodies.len() as i64;
        (1..).zip(bodies).map(|(part, body)| Line { part, parts, body: body.to_string(), ..self.clone() }).collect()
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Merged {
    /// 往后合了几次改动
    pub applied: usize,
    pub stop: Option<Stop>,
}

#[derive(Debug)]
pub struct Joined {
    pub machine: i64,
    /// 本机原来的事换了编号：旧的、新的
    pub renumbered: Vec<(i64, i64)>,
    pub merged: Merged,
}

#[derive(Clone, Debug)]
pub struct SyncStatus {
    /// 本机号
    pub machine: i64,
    /// 合到第几号
    pub at: i64,
    /// 还有几次改动没传成
    pub waiting: i64,
    /// 没合上的改动，连内容一起，可以直接给人看
    pub missed: Vec<String>,
}

/// 刚同步过，又没有新改动，就先不同步
const REST: i64 = 30;
/// 过一会儿自己会好的问题，拖了这么久还没好，就要本人看看
const TOO_LONG: i64 = 24 * 3600;

/// 上一次同步是什么时候开始的，传到第几次改动
#[derive(Serialize, Deserialize)]
struct Tried {
    at: String,
    upto: i64,
}

/// 上一次同步出的问题
#[derive(Default, Serialize, Deserialize)]
struct Trouble {
    words: String,
    act: bool,
    since: String,
}

/// 待传的一次改动
struct Pending {
    n: i64,
    undo: Option<i64>,
    author: String,
    summary: String,
    created_at: String,
    body: String,
    changes: Vec<u8>,
}

/// 一台 Mac 的改动合到了第几个。`more` 是先到的后面几个
#[derive(Clone, Default, Serialize, Deserialize)]
struct Seen {
    upto: i64,
    more: Vec<i64>,
}

impl Seen {
    fn has(&self, n: i64) -> bool {
        n <= self.upto || self.more.contains(&n)
    }
    fn add(&mut self, n: i64) {
        self.more.push(n);
        while let Some(i) = self.more.iter().position(|m| *m == self.upto + 1) {
            self.more.remove(i);
            self.upto += 1;
        }
    }
}

type Rows = Vec<Vec<Value>>;

/// 某个编号时的整份清单
#[derive(Serialize, Deserialize)]
struct Copy {
    format: i64,
    at: i64,
    next: i64,
    seen: BTreeMap<i64, Seen>,
    same: Vec<(i64, i64)>,
    tables: Vec<(String, Rows)>,
}

impl Store {
    // ---------------------------------------------------------------- 本机记着的

    fn known<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let mut q = self.db.prepare_cached("SELECT value FROM sync_state WHERE key = ?1")?;
        let json: Option<String> = q.query_row([key], |r| r.get(0)).optional()?;
        Ok(json.map(|j| serde_json::from_str(&j)).transpose()?)
    }

    fn keep(&self, key: &str, value: &impl Serialize) -> Result<()> {
        self.db.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [key, &serde_json::to_string(value)?],
        )?;
        Ok(())
    }

    fn count_up(&self, key: &str) -> Result<i64> {
        let n = self.known::<i64>(key)?.unwrap_or(0) + 1;
        self.keep(key, &n)?;
        Ok(n)
    }

    /// 本机号。没打开同步就没有
    fn machine(&self) -> Result<Option<i64>> {
        self.known("machine")
    }

    pub fn sync_status(&self) -> Result<Option<SyncStatus>> {
        let Some(machine) = self.machine()? else { return Ok(None) };
        let missed = self
            .db
            .prepare("SELECT text FROM missed ORDER BY id")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Some(SyncStatus {
            machine,
            at: self.known("at")?.unwrap_or(0),
            waiting: self.db.query_row("SELECT count(*) FROM outbox", [], |r| r.get(0))?,
            missed,
        }))
    }

    /// 自动同步时，这一次要不要真的跑：有没传过的新改动，或者离上次有一会儿了
    pub fn sync_due(&self) -> Result<bool> {
        let sent: i64 = self.known("sent")?.unwrap_or(0);
        Ok(self.known::<Tried>("tried")?.is_none_or(|t| sent > t.upto) || self.fetch_due()?)
    }

    /// 看清单前要不要先取一次：只看离上次多久。刚改完就看，不用等它传完
    pub fn fetch_due(&self) -> Result<bool> {
        // 电脑的时间可能往回调过
        Ok(self.known::<Tried>("tried")?.is_none_or(|t| self.seconds_since(&t.at).abs() >= REST))
    }

    /// 只取没传，也记下是什么时候。没传的还照旧等着传
    pub fn fetched(&self) -> Result<()> {
        let upto = self.known::<Tried>("tried")?.map_or(0, |t| t.upto);
        self.keep("tried", &Tried { at: self.stamp(), upto })
    }

    /// 同步完了，记下出了什么问题；没有就写空的。`act` 是要本人处理的
    pub fn sync_ended(&self, words: &str, act: bool) -> Result<()> {
        let old: Trouble = self.known("trouble")?.unwrap_or_default();
        if old.words == words && old.act == act {
            return Ok(());
        }
        let since = if old.words.is_empty() { self.stamp() } else { old.since };
        self.keep("trouble", &Trouble { words: words.into(), act, since })?;
        crate::notify::post();
        Ok(())
    }

    /// 给主窗口和 `pl list` 看的
    pub fn sync_note(&self) -> Result<SyncNote> {
        let Some(status) = self.sync_status()? else { return Ok(SyncNote::default()) };
        let trouble: Trouble = self.known("trouble")?.unwrap_or_default();
        let act = !trouble.words.is_empty() && (trouble.act || self.seconds_since(&trouble.since) >= TOO_LONG);
        let left: i64 = self.db.query_row("SELECT count(*) FROM outbox WHERE body <> ?1", [RANGE], |r| r.get(0))?;
        let words = match (trouble.words, left) {
            (words, _) if words.is_empty() || trouble.act => words,
            (words, 0) => if act { words } else { String::new() },
            (words, left) => format!("{words}，{left} 次改动等着传"),
        };
        Ok(SyncNote { words, act, missed: status.missed })
    }

    fn seconds_since(&self, at: &str) -> i64 {
        at.parse::<jiff::Timestamp>().map_or(i64::MAX, |at| self.now().timestamp().as_second() - at.as_second())
    }

    /// 新的一行用什么编号。没打开同步时返回空，由数据库自己编
    pub(crate) fn fresh(&self, table: &str) -> Result<Option<i64>> {
        let Some(me) = self.machine()? else { return Ok(None) };
        if table != "items" {
            // 人看不到的编号，每台 Mac 各用各的一大段
            return Ok(Some(me * 1_000_000_000 + self.count_up(table)?));
        }
        let mut ranges: Vec<(i64, i64)> = self.known("ranges")?.unwrap_or_default();
        ranges.retain(|(from, to)| from <= to);
        if let Some(range) = ranges.first_mut() {
            let id = range.0;
            range.0 += 1;
            self.keep("ranges", &ranges)?;
            return Ok(Some(id));
        }
        // 断网太久，领来的用完了：编号难看一点，但照样记得下
        Ok(Some(me * 1_000_000 + self.count_up("spare")?))
    }

    // ---------------------------------------------------------------- 传出去

    /// 打开了同步，就把要传的几张表也录下来
    pub(crate) fn shared<T>(&self, f: impl FnOnce() -> Result<T>) -> Result<(T, Vec<u8>)> {
        match self.machine()? {
            Some(_) => self.track(&SHARED, f),
            None => Ok((f()?, vec![])),
        }
    }

    /// 和改动写在同一个事务里，不会改了却忘了传
    pub(crate) fn enqueue(&self, undo: Option<i64>, author: &str, summary: &str, changes: &[u8]) -> Result<()> {
        if changes.is_empty() {
            return Ok(());
        }
        let body = self.entries(changes)?;
        self.wait_to_send(undo, author, summary, &body, changes, &self.stamp())
    }

    fn wait_to_send(&self, undo: Option<i64>, author: &str, summary: &str, body: &str, changes: &[u8], created_at: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO outbox (n, undo, author, summary, body, changes, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![self.count_up("sent")?, undo, author, summary, body, changes, created_at],
        )?;
        Ok(())
    }

    /// 录下的变化写成 JSON：哪一行的哪几格变成了什么
    fn entries(&self, changes: &[u8]) -> Result<String> {
        let mut out = vec![];
        let mut bytes = changes;
        let input: &mut dyn Read = &mut bytes;
        let mut rows = ChangesetIter::start_strm(&input)?;
        while let Some(row) = rows.next()? {
            let op = row.op()?;
            let Some(at) = TABLES.iter().position(|(t, _)| *t == op.table_name()) else { continue };
            let (table, cols) = TABLES[at];
            let (id, kind, mut entry) = match op.code() {
                Action::SQLITE_INSERT => {
                    let cells = (1..cols.len()).map(|i| Ok((cols[i].to_string(), to_json(row.new_value(i)?))));
                    (row.new_value(0)?, 0, json!({ "new": cells.collect::<Result<Map<_, _>>>()? }))
                }
                // 连带清空的不传：删项目、删事的规则自己会清，传了反而盖掉别的 Mac 刚改的
                Action::SQLITE_UPDATE if op.indirect() => continue,
                Action::SQLITE_UPDATE => {
                    let cells = (1..cols.len()).filter_map(|i| Some((cols[i].to_string(), to_json(row.new_value(i).ok()?))));
                    let mut entry = json!({ "set": cells.collect::<Map<_, _>>() });
                    if let Some(i) = cols.iter().position(|c| *c == "note").filter(|i| row.new_value(*i).is_ok()) {
                        // 改之前的指纹，用来看出两台是不是同时改了备注；被盖掉的那版写进过程，先留好编号
                        entry["was"] = json!(mark(&text(row.old_value(i)?)));
                        entry["keep"] = json!(self.fresh("log_entries")?);
                    }
                    (row.old_value(0)?, 1, entry)
                }
                _ => {
                    let mut entry = json!({ "del": true });
                    if table == "items" {
                        entry["was"] = json!(mark(&seen_content(&text(row.old_value(1)?), &text(row.old_value(3)?))));
                    }
                    (row.old_value(0)?, 2, entry)
                }
            };
            entry["t"] = json!(table);
            entry["id"] = to_json(id);
            // 先有项目才能归过去；删的时候反过来，先删步骤再删事
            let turn = if kind == 2 { TABLES.len() * 2 - at } else { at };
            out.push(((turn, kind, id.as_i64().unwrap_or(0)), entry));
        }
        out.sort_by_key(|(order, _)| *order);
        encode(&out.into_iter().map(|(_, e)| e).collect::<Vec<_>>())
    }

    /// 要传的几行，按先后。传成了也先留着，等从信箱里读回来才算数，所以多传几次没关系
    pub fn outgoing(&mut self) -> Result<Vec<Line>> {
        let Some(me) = self.machine()? else { return Ok(vec![]) };
        let ranges: Vec<(i64, i64)> = self.known("ranges")?.unwrap_or_default();
        if ranges.iter().map(|(from, to)| to - from + 1).sum::<i64>() < LOW {
            self.loosely(|| {
                let asked = self.db.prepare("SELECT 1 FROM outbox WHERE body = ?1")?.exists([RANGE])?;
                if asked { Ok(()) } else { self.wait_to_send(None, "", "领一段编号", RANGE, &[], &self.stamp()) }
            })?;
        }
        let line = |p: &Pending| Line {
            seq: 0,
            uid: format!("{me}-{}", p.n),
            part: 1,
            parts: 1,
            format: FORMAT,
            author: p.author.clone(),
            summary: p.summary.clone(),
            created_at: p.created_at.clone(),
            body: p.body.clone(),
        };
        // 先看传到第几次，再取内容。中间正好又改了的，下一次还会再传，不会漏
        let upto = self.known("sent")?.unwrap_or(0);
        let lines = self.waiting()?.iter().flat_map(|p| line(p).split()).collect();
        self.keep("tried", &Tried { at: self.stamp(), upto })?;
        Ok(lines)
    }

    /// 传出去的这几行里，还有没有没读回来的
    pub fn waiting_for(&self, sent: &[Line]) -> Result<bool> {
        let left: HashSet<String> = match self.machine()? {
            Some(me) => self.waiting()?.iter().map(|p| format!("{me}-{}", p.n)).collect(),
            None => HashSet::new(),
        };
        Ok(sent.iter().any(|l| left.contains(&l.uid)))
    }

    /// 没合上的看过了，清掉
    pub fn forget_missed(&mut self) -> Result<usize> {
        let n = self.db.execute("DELETE FROM missed", [])?;
        crate::notify::post();
        Ok(n)
    }

    // ---------------------------------------------------------------- 合进来

    /// 合进从信箱取回的几行。已经合过的会跳过，中途停下时，前面的照样合好
    pub fn merge(&mut self, lines: &[Line]) -> Result<Merged> {
        if self.machine()?.is_none() {
            return Err(Error::Sync("这台 Mac 还没有打开同步"));
        }
        let merged = self.loosely(|| self.take_in(lines, None))?;
        if merged.applied > 0 {
            crate::notify::post();
        }
        Ok(merged)
    }

    fn take_in(&self, lines: &[Line], joining: Option<&str>) -> Result<Merged> {
        let (whole, mut stop) = gather(lines, self.known("at")?.unwrap_or(0));
        let mut applied = 0;
        if !whole.is_empty() {
            let mut waiting = self.waiting()?;
            self.put_away(&waiting)?;
            for change in &whole {
                if !self.settle(change, &mut waiting, joining)? {
                    stop = Some(Stop::Twin);
                    break;
                }
                self.keep("at", &change.seq)?;
                applied += 1;
            }
            for p in &waiting {
                self.put_back(p)?;
            }
            if self.db.prepare("PRAGMA foreign_key_check")?.exists([])? {
                return Err(Error::Sync("合完以后有内容对不上"));
            }
        }
        Ok(Merged { applied, stop })
    }

    fn waiting(&self) -> Result<Vec<Pending>> {
        let mut q = self.db.prepare("SELECT n, undo, author, summary, created_at, body, changes FROM outbox ORDER BY n")?;
        let rows = q.query_map([], |r| {
            Ok(Pending {
                n: r.get(0)?,
                undo: r.get(1)?,
                author: r.get(2)?,
                summary: r.get(3)?,
                created_at: r.get(4)?,
                body: r.get(5)?,
                changes: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// 收起待传的，回到“已经确认”的内容
    fn put_away(&self, waiting: &[Pending]) -> Result<()> {
        for p in waiting.iter().rev().filter(|p| !p.changes.is_empty()) {
            let mut inverse = vec![];
            invert_strm(&mut &p.changes[..], &mut inverse)?;
            self.db
                .apply_strm(&mut &inverse[..], None::<fn(&str) -> bool>, |_, _| ConflictAction::SQLITE_CHANGESET_ABORT)
                .map_err(|_| Error::Sync("待传的改动和本机的清单对不上"))?;
        }
        Ok(())
    }

    /// 在新的内容上重做一遍待传的，收起和撤销要用的内容也跟着换
    fn put_back(&self, p: &Pending) -> Result<()> {
        let ((_, undoable), all) = self.track(&SHARED, || self.track(&UNDOABLE, || self.follow_body(&p.body, &p.created_at)))?;
        self.db.execute("UPDATE outbox SET changes = ?2 WHERE n = ?1", params![p.n, all])?;
        self.renew_undo(p.undo, &undoable)
    }

    fn renew_undo(&self, id: Option<i64>, changes: &[u8]) -> Result<()> {
        // 全都没合上的，没有什么可撤，标成 2 跳过它
        self.db.execute(
            "UPDATE undo_log SET changes = ?2, state = CASE WHEN state = 0 AND length(?2) = 0 THEN 2 ELSE state END WHERE id = ?1",
            params![id, changes],
        )?;
        Ok(())
    }

    /// 合进一次改动。发现是冒充自己的就返回 false
    fn settle(&self, change: &Line, waiting: &mut Vec<Pending>, joining: Option<&str>) -> Result<bool> {
        // 有人在表格里手工加了行、改坏了内容：每台 Mac 都一样跳过。改坏的是待传的，之后会重传
        let Ok(entries) = serde_json::from_str::<Vec<Value>>(&change.body) else { return Ok(true) };
        let mut seen: BTreeMap<i64, Seen> = self.known("seen")?.unwrap_or_default();
        if let Some(join) = entries.iter().find(|e| e["t"] == "join") {
            seen.insert(change.seq, Seen::default());
            self.keep("seen", &seen)?;
            if joining == Some(change.uid.as_str()) {
                self.keep("machine", &change.seq)?;
            }
            self.grant(change.seq, join)?;
            return Ok(true);
        }
        let from = change.uid.split_once('-').and_then(|(mac, n)| Some((mac.parse::<i64>().ok()?, n.parse::<i64>().ok()?)));
        let Some((mac, n)) = from.filter(|(_, n)| *n > 0) else { return Ok(true) };
        let Some(known) = seen.get_mut(&mac) else { return Ok(true) };
        if known.has(n) {
            return Ok(true); // 重传的，只认第一次
        }
        known.add(n);
        if self.machine()? == Some(mac) {
            let Some(at) = waiting.iter().position(|p| p.n == n && p.body == change.body) else { return Ok(false) };
            let mine = waiting.remove(at);
            let (lost, undoable) = self.track(&UNDOABLE, || self.follow_entries(&entries, &change.created_at))?;
            self.renew_undo(mine.undo, &undoable)?;
            for text in lost {
                self.db.execute("INSERT INTO missed (text, created_at) VALUES (?1, ?2)", [&text, &change.created_at])?;
            }
            self.db.execute("DELETE FROM outbox WHERE n = ?1", [n])?;
        } else {
            self.follow_entries(&entries, &change.created_at)?;
        }
        for range in entries.iter().filter(|e| e["t"] == "range") {
            self.grant(mac, range)?;
        }
        self.keep("seen", &seen)?;
        Ok(true)
    }

    /// 分出一段 `#` 编号。每台 Mac 按同样的先后算，不会撞
    fn grant(&self, mac: i64, asked: &Value) -> Result<()> {
        let from: i64 = self.known("next")?.unwrap_or(1);
        let to = from + asked["take"].as_i64().unwrap_or(TAKE).clamp(TAKE, 100_000);
        self.keep("next", &to)?;
        if self.machine()? == Some(mac) {
            let mut ranges: Vec<(i64, i64)> = self.known("ranges")?.unwrap_or_default();
            ranges.push((from, to - 1));
            self.keep("ranges", &ranges)?;
        }
        Ok(())
    }

    fn follow_body(&self, body: &str, created_at: &str) -> Result<Vec<String>> {
        self.follow_entries(&serde_json::from_str::<Vec<Value>>(body)?, created_at)
    }

    /// 按规则改，返回没合上的内容。结果只能由“已经确认”的内容和这次改动决定，不能看本机的时间和设置
    fn follow_entries(&self, entries: &[Value], created_at: &str) -> Result<Vec<String>> {
        let mut lost = vec![];
        for entry in entries {
            self.db.execute_batch("SAVEPOINT entry")?;
            match self.follow_entry(entry, created_at, &mut lost) {
                Ok(()) => self.db.execute_batch("RELEASE entry")?,
                // 内容不合规矩，如标题是空的：每台 Mac 都一样跳过这一处
                Err(Error::Db(e)) if e.sqlite_error_code() == Some(ErrorCode::ConstraintViolation) => {
                    self.db.execute_batch("ROLLBACK TO entry; RELEASE entry")?;
                    lost.push(format!("有一处内容不对，没合上：{entry}"));
                }
                Err(e) => return Err(e),
            }
        }
        Ok(lost)
    }

    fn follow_entry(&self, entry: &Value, created_at: &str, lost: &mut Vec<String>) -> Result<()> {
        let Some((table, cols)) = TABLES.iter().find(|(t, _)| entry["t"] == *t) else { return Ok(()) };
        let cells = |of: &Value| -> Vec<(&str, Cell)> {
            cols[1..].iter().filter_map(|c| Some((*c, to_cell(of.get(c)?)?))).collect()
        };
        if let ("people" | "meta", Some(key)) = (*table, entry["id"].as_str()) {
            // 没有规则要管：人先记下的为准，上次排序的时间后写的为准
            let value = [&entry["new"], &entry["set"]].into_iter().find_map(|v| v[cols[1]].as_str());
            let sql = match *table {
                "people" => "INSERT INTO people (name, color) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
                _ => "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            };
            if let Some(value) = value.filter(|_| *table == "people" || ["sorted_at", "sorted_by"].contains(&key)) {
                self.db.execute(sql, [key, value])?;
            }
            return Ok(());
        }
        let Some(id) = entry["id"].as_i64().filter(|id| *id > 0) else { return Ok(()) };
        if entry["new"].is_object() {
            self.follow_new(table, id, cells(&entry["new"]), lost)
        } else if entry["set"].is_object() {
            self.follow_set(table, id, cells(&entry["set"]), entry, created_at, lost)
        } else if entry["del"] == true {
            self.follow_del(table, id, entry, lost)
        } else {
            Ok(())
        }
    }

    fn follow_new(&self, table: &str, id: i64, mut cells: Vec<(&str, Cell)>, lost: &mut Vec<String>) -> Result<()> {
        if self.has(table, id)? {
            return Ok(());
        }
        match table {
            "projects" => {
                let name = word(&cells, "name");
                if let Some(first) = self.project_named(&name)? {
                    // 两台各建了同名的：并成先建的那个
                    self.db.execute("INSERT OR REPLACE INTO same_projects (id, same_as) VALUES (?1, ?2)", [id, first])?;
                    return Ok(());
                }
                self.db.execute("DELETE FROM same_projects WHERE id = ?1", [id])?;
            }
            "items" => self.fit(id, &mut cells, lost)?,
            _ => {
                let item = cells.iter().find(|(c, _)| *c == "item_id").and_then(|(_, v)| number(v)).unwrap_or(0);
                if !self.has("items", item)? {
                    let (what, col) = if table == "steps" { ("步骤", "text") } else { ("过程", "body") };
                    lost.push(format!("#{item} 已经在别的 Mac 上删掉了，没加上的{what}：{}", word(&cells, col)));
                    return Ok(());
                }
            }
        }
        self.insert(table, Cell::Integer(id), &cells)
    }

    fn follow_set(
        &self,
        table: &str,
        id: i64,
        mut cells: Vec<(&str, Cell)>,
        entry: &Value,
        created_at: &str,
        lost: &mut Vec<String>,
    ) -> Result<()> {
        let id = if table == "projects" { self.project_now(id)?.unwrap_or(id) } else { id };
        if !self.has(table, id)? {
            let what = said(&cells);
            if !what.is_empty() {
                lost.push(match table {
                    "items" => format!("#{id} 已经在别的 Mac 上删掉了，没改成：{what}"),
                    "projects" => format!("项目已经在别的 Mac 上删掉了，没改成：{what}"),
                    _ => "要改的那一步已经在别的 Mac 上删掉了".to_string(),
                });
            }
            return Ok(());
        }
        if table == "projects" {
            let name = word(&cells, "name");
            if self.project_named(&name)?.is_some_and(|other| other != id) {
                lost.push(format!("已经有“{name}”这个项目了，改名没合上"));
                cells.retain(|(c, _)| *c != "name");
            }
        }
        if table == "items" {
            self.fit(id, &mut cells, lost)?;
            if let Some((_, Cell::Text(new))) = cells.iter().find(|(c, _)| *c == "note") {
                let old: String = self.db.query_row("SELECT note FROM items WHERE id = ?1", [id], |r| r.get(0))?;
                if entry["was"] != mark(&old).as_str() && old != *new && !old.trim().is_empty() {
                    self.db.execute(
                        "INSERT INTO log_entries (id, item_id, body, created_at) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO NOTHING",
                        params![
                            entry["keep"].as_i64().filter(|k| *k > 0),
                            id,
                            format!("两台 Mac 同时改了备注，这是被盖掉的那一版：\n\n{old}"),
                            created_at
                        ],
                    )?;
                }
            }
        }
        if !cells.is_empty() {
            let fields: Vec<String> = cells.iter().enumerate().map(|(i, (c, _))| format!("{c} = ?{}", i + 2)).collect();
            let values = std::iter::once(Cell::Integer(id)).chain(cells.into_iter().map(|(_, v)| v));
            self.db.execute(&format!("UPDATE {table} SET {} WHERE id = ?1", fields.join(", ")), params_from_iter(values))?;
        }
        if table == "items" {
            // 一台做完、另一台改成在做：完成时间也要跟着清掉
            self.db.execute("UPDATE items SET done_at = NULL WHERE id = ?1 AND state <> 'done' AND done_at IS NOT NULL", [id])?;
        }
        Ok(())
    }

    fn follow_del(&self, table: &str, id: i64, entry: &Value, lost: &mut Vec<String>) -> Result<()> {
        if table == "projects" {
            // 同名并过的只是另一个名字，不能连先建的那个一起删
            self.db.execute("UPDATE items SET project_id = NULL WHERE project_id = ?1", [id])?;
        }
        if table == "items" {
            let found: Option<(String, String)> = self
                .db
                .query_row("SELECT title, note FROM items WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?;
            let Some((title, note)) = found else { return Ok(()) };
            // 删的那台见过的步骤和过程，前面已经删了；还剩下的，就是它没见过的
            let mut unseen: Vec<String> = vec![];
            if entry["was"] != mark(&seen_content(&title, &note)).as_str() && !note.is_empty() {
                unseen.push(format!("备注：{note}"));
            }
            for (what, sql) in [
                ("步骤", "SELECT text FROM steps WHERE item_id = ?1 ORDER BY created_at, id"),
                ("过程", "SELECT body FROM log_entries WHERE item_id = ?1 ORDER BY created_at, id"),
            ] {
                for text in self.db.prepare(sql)?.query_map([id], |r| r.get::<_, String>(0))? {
                    unseen.push(format!("{what}：{}", text?));
                }
            }
            if !unseen.is_empty() || entry["was"] != mark(&seen_content(&title, &note)).as_str() {
                let rest = if unseen.is_empty() { String::new() } else { format!("。{}", unseen.join("；")) };
                lost.push(format!("删掉的 #{id}“{title}”，别的 Mac 刚改过，删的时候还没看到{rest}"));
            }
            self.db.execute("UPDATE items SET waits_for = NULL WHERE waits_for = ?1", [id])?;
            self.db.execute("DELETE FROM steps WHERE item_id = ?1", [id])?;
            self.db.execute("DELETE FROM log_entries WHERE item_id = ?1", [id])?;
        }
        self.db.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?;
        Ok(())
    }

    /// 归到的项目、在等的事已经不在了就清空；会绕成一圈的“在等”不算
    fn fit(&self, id: i64, cells: &mut Vec<(&str, Cell)>, lost: &mut Vec<String>) -> Result<()> {
        let mut circle = false;
        for (col, value) in cells.iter_mut() {
            let Some(to) = number(value) else { continue };
            match *col {
                "project_id" => *value = self.project_now(to)?.map_or(Cell::Null, Cell::Integer),
                "waits_for" if !self.has("items", to)? && to != id => *value = Cell::Null,
                "waits_for" if self.circles(id, to)? => {
                    lost.push(format!("#{id} 等 #{to} 会绕成一圈，没标上"));
                    circle = true;
                }
                _ => {}
            }
        }
        cells.retain(|(c, _)| !(circle && *c == "waits_for"));
        Ok(())
    }

    fn circles(&self, id: i64, on: i64) -> Result<bool> {
        let mut past = HashSet::from([id]);
        let mut next = Some(on);
        while let Some(n) = next {
            if !past.insert(n) {
                return Ok(true);
            }
            next = self.db.query_row("SELECT waits_for FROM items WHERE id = ?1", [n], |r| r.get(0)).optional()?.flatten();
        }
        Ok(false)
    }

    fn has(&self, table: &str, id: i64) -> Result<bool> {
        Ok(self.db.prepare_cached(&format!("SELECT 1 FROM {table} WHERE id = ?1"))?.exists([id])?)
    }

    fn project_named(&self, name: &str) -> Result<Option<i64>> {
        Ok(self.db.query_row("SELECT id FROM projects WHERE name = ?1", [name], |r| r.get(0)).optional()?)
    }

    /// 同名并过的，换成先建的那个；已经删掉的返回空
    fn project_now(&self, id: i64) -> Result<Option<i64>> {
        let same = self.db.query_row("SELECT same_as FROM same_projects WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        let id = if self.has("projects", id)? { id } else { same.unwrap_or(id) };
        Ok(Some(id).filter(|_| self.has("projects", id).unwrap_or(false)))
    }

    fn insert(&self, table: &str, key: Cell, cells: &[(&str, Cell)]) -> Result<()> {
        let key_name = TABLES.iter().find(|(t, _)| *t == table).map_or("id", |(_, cols)| cols[0]);
        let names: String = cells.iter().map(|(c, _)| format!(", {c}")).collect();
        let marks: String = (0..cells.len()).map(|i| format!(", ?{}", i + 2)).collect();
        let values = std::iter::once(key).chain(cells.iter().map(|(_, v)| v.clone()));
        self.db.execute(&format!("INSERT INTO {table} ({key_name}{names}) VALUES (?1{marks})"), params_from_iter(values))?;
        Ok(())
    }

    // ---------------------------------------------------------------- 存档和加入

    /// “已经确认”的整份内容。合到同一个编号的几台 Mac，得到的一字不差
    pub fn archive(&mut self) -> Result<String> {
        if self.machine()?.is_none() {
            return Err(Error::Sync("这台 Mac 还没有打开同步"));
        }
        self.loosely(|| {
            self.db.execute_batch("SAVEPOINT peek")?;
            let text = self.put_away(&self.waiting()?).and_then(|_| {
                Ok(serde_json::to_string(&Copy {
                    format: FORMAT,
                    at: self.known("at")?.unwrap_or(0),
                    next: self.known("next")?.unwrap_or(1),
                    seen: self.known("seen")?.unwrap_or_default(),
                    same: self
                        .db
                        .prepare("SELECT id, same_as FROM same_projects ORDER BY id")?
                        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                        .collect::<rusqlite::Result<_>>()?,
                    tables: self.dump()?,
                })?)
            });
            self.db.execute_batch("ROLLBACK TO peek; RELEASE peek")?;
            text
        })
    }

    /// 存档写成几行，和改动一样传。代号里有指纹，取回来时核对
    pub fn archive_lines(&mut self) -> Result<Vec<Line>> {
        let body = self.archive()?.replace('<', "\\u003c");
        let at: i64 = self.known("at")?.unwrap_or(0);
        let count: i64 = self.db.query_row("SELECT count(*) FROM items", [], |r| r.get(0))?;
        let line = Line {
            seq: 0,
            uid: format!("{ARCHIVE}{}", mark(&body)),
            part: 1,
            parts: 1,
            format: FORMAT,
            author: String::new(),
            summary: format!("到第 {at} 号的整份清单，{count} 件"),
            created_at: self.stamp(),
            body,
        };
        Ok(line.split())
    }

    fn dump(&self) -> Result<Vec<(String, Rows)>> {
        let mut out = vec![];
        for (table, cols) in TABLES {
            // 人名按记下的先后，和界面上一样
            let order = if table == "people" { "rowid" } else { cols[0] };
            let mut q = self.db.prepare(&format!("SELECT {} FROM {table} ORDER BY {order}", cols.join(", ")))?;
            let rows = q
                .query_map([], |r| (0..cols.len()).map(|i| Ok(to_json(r.get_ref(i)?))).collect::<rusqlite::Result<Vec<_>>>())?
                .collect::<rusqlite::Result<Rows>>()?;
            out.push((table.to_string(), rows));
        }
        Ok(out)
    }

    /// 加入同步要先往信箱里写的一行。它的编号就是本机号，顺便领第一段 `#` 编号
    pub fn join_line(&self, uid: &str, name: &str) -> Result<Line> {
        // 重新加入的，只带没传成的过去
        let bring = if self.machine()?.is_some() { "outbox" } else { "items" };
        let mine: i64 = self.db.query_row(&format!("SELECT count(*) FROM {bring}"), [], |r| r.get(0))?;
        Ok(Line {
            seq: 0,
            uid: uid.into(),
            part: 1,
            parts: 1,
            format: FORMAT,
            author: String::new(),
            summary: format!("“{name}”加入同步"),
            created_at: self.stamp(),
            body: json!([{ "t": "join", "take": mine + TAKE }]).to_string(),
        })
    }

    /// 打开同步。第一台没有存档，把自己的清单当作开头；其余的先换成存档，再把自己原有的一件件并进去。
    /// 已经打开过的是重新加入：换成存档，领新的本机号，只带没传成的过去。
    /// `lines` 是存档之后的全部改动，里面要有自己写的那行 `join_line`
    pub fn join(&mut self, uid: &str, archive: Option<&Archive>, lines: &[Line]) -> Result<Joined> {
        let again = self.machine()?.is_some();
        if again && archive.is_none() {
            return Err(Error::Sync("这台 Mac 已经打开同步了"));
        }
        self.backup(&self.dir.join("backups").join(self.now().strftime("before-sync-%Y%m%d-%H%M%S").to_string()))?;
        let joined = self.loosely(|| {
            let (mut mine, mut waiting) = (None, None);
            if let Some(archive) = archive {
                if again {
                    waiting = Some(self.waiting()?);
                } else {
                    mine = Some(self.dump()?);
                }
                self.load(&archive.text)?;
            } else {
                // 用过的编号不能再用，删掉的也算
                let last: i64 = self.db.query_row(
                    "SELECT max(ifnull((SELECT seq FROM sqlite_sequence WHERE name = 'items'), 0), ifnull(max(id), 0)) FROM items",
                    [],
                    |r| r.get(0),
                )?;
                self.keep("next", &(last + 1))?;
            }
            let merged = self.take_in(lines, Some(uid))?;
            let machine = self.machine()?.ok_or(match merged.stop {
                Some(Stop::Newer) => Error::Newer,
                _ => Error::Sync("还没有读到这台 Mac 加入的那一行"),
            })?;
            let renumbered = match (mine, waiting) {
                (Some(mine), _) => self.bring(mine)?,
                (_, Some(waiting)) => self.carry(waiting)?,
                _ => vec![],
            };
            Ok(Joined { machine, renumbered, merged })
        })?;
        crate::notify::post();
        Ok(joined)
    }

    /// 重新加入时，把没传成的改动带过去。里面新建的换上新编号：拷来的那份和原来那台用的是同一段，会撞
    fn carry(&self, waiting: Vec<Pending>) -> Result<Vec<(i64, i64)>> {
        let mut ids: HashMap<(String, i64), i64> = HashMap::new();
        let mut deleted: HashSet<(String, i64)> = HashSet::new();
        let mut renumbered = vec![];
        for p in waiting.iter().filter(|p| p.body != RANGE) {
            let mut entries: Vec<Value> = serde_json::from_str(&p.body)?;
            for e in &entries {
                let (Some(table), Some(id)) = (e["t"].as_str(), e["id"].as_i64()) else { continue };
                let key = (table.to_string(), id);
                if e["del"] == true {
                    deleted.insert(key);
                } else if e["new"].is_object() && !deleted.contains(&key) && !ids.contains_key(&key) {
                    // 先删后撤销的不算新建，编号要照旧
                    let new = self.fresh(table)?.unwrap_or(id);
                    if table == "items" {
                        renumbered.push((id, new));
                    }
                    ids.insert(key, new);
                }
            }
            let now = |table: &str, id: &Value| id.as_i64().and_then(|id| ids.get(&(table.to_string(), id)).copied());
            for e in &mut entries {
                if let Some(id) = e["t"].as_str().and_then(|t| now(t, &e["id"])) {
                    e["id"] = json!(id);
                }
                for cells in ["new", "set"] {
                    for (col, table) in [("project_id", "projects"), ("item_id", "items"), ("waits_for", "items")] {
                        if let Some(id) = now(table, &e[cells][col]) {
                            e[cells][col] = json!(id);
                        }
                    }
                }
                if e["keep"].is_i64() {
                    e["keep"] = json!(self.fresh("log_entries")?);
                }
            }
            let (_, all) = self.track(&SHARED, || self.follow_entries(&entries, &p.created_at))?;
            self.wait_to_send(None, &p.author, &p.summary, &encode(&entries)?, &all, &p.created_at)?;
        }
        Ok(renumbered)
    }

    /// 整份换成存档
    fn load(&self, text: &str) -> Result<()> {
        let copy: Copy = serde_json::from_str(text).map_err(|_| Error::Sync("存档读不出来"))?;
        if copy.format > FORMAT {
            return Err(Error::Newer);
        }
        for table in SHARED.into_iter().chain(["undo_log", "outbox", "missed", "sync_state"]) {
            self.db.execute(&format!("DELETE FROM {table}"), [])?;
        }
        for (table, rows) in &copy.tables {
            let Some((table, cols)) = TABLES.iter().find(|(t, _)| t == table) else { continue };
            for row in rows {
                let cells: Vec<(&str, Cell)> = cols.iter().zip(row).filter_map(|(c, v)| Some((*c, to_cell(v)?))).collect();
                if cells.len() != cols.len() {
                    return Err(Error::Sync("存档的内容不全"));
                }
                self.insert(table, cells[0].1.clone(), &cells[1..])?;
            }
        }
        for (id, same) in &copy.same {
            self.db.execute("INSERT INTO same_projects (id, same_as) VALUES (?1, ?2)", [id, same])?;
        }
        self.keep("at", &copy.at)?;
        self.keep("next", &copy.next)?;
        self.keep("seen", &copy.seen)
    }

    /// 把本机原有的内容换上新编号加进来，接在后面。返回事情的旧编号和新编号
    fn bring(&self, mine: Vec<(String, Rows)>) -> Result<Vec<(i64, i64)>> {
        let mut mine: HashMap<String, Rows> = mine.into_iter().collect();
        let mut rows = |table: &str| mine.remove(table).unwrap_or_default();
        let mut projects: HashMap<i64, i64> = HashMap::new();
        let mut items: HashMap<i64, i64> = HashMap::new();
        let mut waits = vec![];
        let mut renumbered = vec![];
        let new_id = |table: &str| Ok::<_, Error>(self.fresh(table)?.unwrap_or_default());
        let add = |table: &str, id: Value, row: &[Value]| {
            let cols = TABLES.iter().find(|(t, _)| *t == table).map_or(&[][..], |(_, c)| *c);
            let cells: Vec<(&str, Cell)> = cols[1..].iter().zip(&row[1..]).filter_map(|(c, v)| Some((*c, to_cell(v)?))).collect();
            self.insert(table, to_cell(&id).unwrap_or(Cell::Null), &cells)
        };
        let (_, all) = self.shared(|| {
            for row in rows("projects") {
                let old = row[0].as_i64().unwrap_or(0);
                let id = match self.project_named(row[1].as_str().unwrap_or(""))? {
                    Some(id) => id,
                    None => {
                        let id = new_id("projects")?;
                        add("projects", json!(id), &row)?;
                        id
                    }
                };
                projects.insert(old, id);
            }
            for row in rows("people") {
                if !self.db.prepare("SELECT 1 FROM people WHERE name = ?1")?.exists([row[0].as_str()])? {
                    add("people", row[0].clone(), &row)?;
                }
            }
            let (project, waits_for, rank) = (4, 8, 9);
            let last: f64 = self.db.query_row("SELECT ifnull(max(rank), 0) FROM items", [], |r| r.get(0))?;
            let mut own = rows("items");
            own.sort_by(|a, b| a[rank].as_f64().unwrap_or(0.0).total_cmp(&b[rank].as_f64().unwrap_or(0.0)));
            for (i, mut row) in own.into_iter().enumerate() {
                let old = row[0].as_i64().unwrap_or(0);
                let id = new_id("items")?;
                if let Some(on) = row[waits_for].as_i64() {
                    waits.push((id, on));
                }
                row[project] = json!(row[project].as_i64().and_then(|p| projects.get(&p)));
                row[waits_for] = Value::Null;
                row[rank] = json!(last + 1.0 + i as f64);
                add("items", json!(id), &row)?;
                items.insert(old, id);
                renumbered.push((old, id));
            }
            for table in ["steps", "log_entries"] {
                for mut row in rows(table) {
                    row[1] = json!(row[1].as_i64().and_then(|i| items.get(&i)));
                    add(table, json!(new_id(table)?), &row)?;
                }
            }
            Ok(())
        })?;
        self.enqueue(None, "", &format!("加入同步，带来 {} 件事", renumbered.len()), &all)?;
        // 在等的事可能排在后面，全加好了再标
        let (_, all) = self.shared(|| {
            for (id, on) in waits {
                self.db.execute("UPDATE items SET waits_for = ?2 WHERE id = ?1", params![id, items.get(&on)])?;
            }
            Ok(())
        })?;
        self.enqueue(None, "", "加入同步，标好在等哪件事", &all)?;
        Ok(renumbered)
    }
}

/// 一份存档
#[derive(Clone, Debug)]
pub struct Archive {
    /// 到第几号。加入时要取它之后的全部改动
    pub at: i64,
    text: String,
}

impl Archive {
    /// 从取回的几行里挑最新的一份，指纹对得上才用
    pub fn newest(lines: &[Line]) -> Option<Archive> {
        let mut lines: Vec<&Line> = lines.iter().collect();
        lines.sort_by_key(|l| l.seq);
        (0..lines.len())
            .rev()
            .filter(|i| lines[*i].part == 1)
            .find_map(|i| {
                let first = lines[i];
                let text: String = lines[i..].iter().take_while(|l| l.uid == first.uid).map(|l| l.body.as_str()).collect();
                let copy: Copy = serde_json::from_str(&text).ok()?;
                (first.uid == format!("{ARCHIVE}{}", mark(&text))).then_some(Archive { at: copy.at, text })
            })
    }
}

/// 飞书会改写 <at …>。写成 \u003c，解开以后还是原来的 <
fn encode(entries: &[Value]) -> Result<String> {
    Ok(serde_json::to_string(entries)?.replace('<', "\\u003c"))
}

/// 挑出编号接得上、几段都到齐的改动
fn gather(lines: &[Line], at: i64) -> (Vec<Line>, Option<Stop>) {
    let mut lines: Vec<&Line> = lines.iter().filter(|l| l.seq > at).collect();
    lines.sort_by_key(|l| l.seq);
    lines.dedup_by_key(|l| l.seq);
    let (mut out, mut i, mut next) = (vec![], 0, at + 1);
    while let Some(line) = lines.get(i).copied() {
        if line.seq != next {
            return (out, Some(Stop::Missing { from: next, to: line.seq - 1 }));
        }
        if line.format > FORMAT {
            return (out, Some(Stop::Newer));
        }
        let mut whole = line.clone();
        let split = line.part == 1 && (2..=PARTS).contains(&line.parts);
        for k in 1..if split { line.parts } else { 1 } {
            let Some(l) = lines.get(i + k as usize) else { return (out, Some(Stop::Partial)) };
            if l.seq != line.seq + k {
                return (out, Some(Stop::Missing { from: line.seq + k, to: l.seq - 1 }));
            }
            if l.uid != line.uid || l.part != k + 1 || l.parts != line.parts {
                break;
            }
            whole.body.push_str(&l.body);
            whole.seq = l.seq;
        }
        // 几段是一次写进去的，编号一定连着。连不上的不是程序写的，只跳过这一行
        let complete = if split { whole.seq == line.seq + line.parts - 1 } else { line.parts <= 1 };
        if !complete {
            whole = Line { body: String::new(), ..line.clone() };
        }
        i += (whole.seq - line.seq + 1) as usize;
        next = whole.seq + 1;
        out.push(whole);
    }
    (out, None)
}

/// 飞书数的是转义以后的长度：引号和反斜杠各算两个，表情也算两个。改动写成 JSON 后引号很多，不能只数字数
fn weight(c: char) -> usize {
    if matches!(c, '"' | '\\') || c.is_control() { 2 } else { c.len_utf16() }
}

/// 切成一格放得下的几段，不会把一个字切成两半
fn split(body: &str) -> Vec<&str> {
    let (mut out, mut from, mut size) = (vec![], 0, 0);
    for (i, c) in body.char_indices() {
        if size + weight(c) > CELL {
            out.push(&body[from..i]);
            (from, size) = (i, 0);
        }
        size += weight(c);
    }
    out.push(&body[from..]);
    out
}

/// 内容的指纹（FNV-1a）。每台 Mac、每个版本算出来都要一样，所以不用标准库的
fn mark(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

fn seen_content(title: &str, note: &str) -> String {
    format!("{title}\n{note}")
}

fn text(v: ValueRef) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn to_json(v: ValueRef) -> Value {
    match v {
        ValueRef::Integer(n) => json!(n),
        ValueRef::Real(n) => json!(n),
        ValueRef::Text(_) => json!(text(v)),
        _ => Value::Null,
    }
}

fn to_cell(v: &Value) -> Option<Cell> {
    Some(match v {
        Value::Null => Cell::Null,
        Value::String(s) => Cell::Text(s.clone()),
        Value::Number(n) => n.as_i64().map(Cell::Integer).or(n.as_f64().map(Cell::Real))?,
        _ => return None,
    })
}

fn number(v: &Cell) -> Option<i64> {
    if let Cell::Integer(n) = v { Some(*n) } else { None }
}

fn word(cells: &[(&str, Cell)], col: &str) -> String {
    match cells.iter().find(|(c, _)| *c == col) {
        Some((_, Cell::Text(s))) => s.clone(),
        _ => String::new(),
    }
}

/// 没改成的内容写给人看。只动了先后的不用说
fn said(cells: &[(&str, Cell)]) -> String {
    let name = |c: &str| {
        Some(match c {
            "title" => "标题",
            "note" => "备注",
            "due" => "时间",
            "state" => "进展",
            "who" => "在谁手里",
            "project_id" => "归到的项目",
            "waits_for" => "在等的事",
            "name" => "名字",
            "keywords" => "关键词",
            "done" => "做完没有",
            _ => return None,
        })
    };
    let words = cells.iter().filter_map(|(c, v)| {
        let name = name(c)?;
        Some(match v {
            Cell::Text(s) if *c == "state" => format!("{name}改成“{}”", crate::State::read(s).map_or(s.as_str(), |s| s.name())),
            Cell::Text(s) => format!("{name}改成“{s}”"),
            Cell::Integer(n) if *c == "waits_for" => format!("{name}改成 #{n}"),
            Cell::Null => format!("{name}清空"),
            _ => name.to_string(),
        })
    });
    words.collect::<Vec<_>>().join("；")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 加了列却没写进 TABLES，别的 Mac 就收不到。改 TABLES 时，FORMAT 也要加一
    #[test]
    fn every_column_is_sent() {
        let dir = std::env::temp_dir().join(format!("plane-columns-{}", std::process::id()));
        let store = Store::open(&dir).unwrap();
        for (table, cols) in TABLES {
            let mut q = store.db.prepare("SELECT name FROM pragma_table_info(?1) ORDER BY cid").unwrap();
            let real: Vec<String> = q.query_map([table], |r| r.get(0)).unwrap().map(|c| c.unwrap()).collect();
            assert_eq!(real, cols, "{table}");
        }
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn splits_between_characters() {
        let text = "👍".repeat(CELL / 2 + 1);
        let parts = split(&text);
        assert_eq!((parts.len(), parts[0].encode_utf16().count(), parts.concat()), (2, CELL, text.clone()));
        assert_eq!(split(""), [""]);
        assert_eq!(split(&"\"".repeat(CELL)).len(), 2, "引号算两个");
    }

    #[test]
    fn marks_never_change() {
        // 存进信箱的指纹，换个版本也要算得出同一个
        assert_eq!((mark("").as_str(), mark("备注").as_str()), ("cbf29ce484222325", "558c372d38fe55ee"));
    }
}
