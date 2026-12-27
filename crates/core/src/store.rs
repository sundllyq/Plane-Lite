use crate::error::{Error, Result};
use crate::model::*;
use crate::op::{Op, Placed, Reply};
use crate::order::{self, Live};
use crate::parse::{self, Chip, Found};
use crate::words::{due_words, log_time, short, sort_time, who_words};
use jiff::{civil::Date, Zoned};
use rusqlite::session::{invert_strm, ConflictAction, Session};
use rusqlite::{params, Connection, ErrorCode, OptionalExtension, Row as SqlRow, TransactionBehavior};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const KEEP_UNDO: i64 = 200;
/// 改动能撤销的表
pub(crate) const UNDOABLE: [&str; 4] = ["projects", "items", "steps", "log_entries"];
const DONE_SHOWN: i64 = 100;
const MAX_IMAGE: usize = 10 * 1024 * 1024;
const PROJECT_COLORS: [&str; 6] = ["indigo", "teal", "orange", "pink", "green", "gray"];
const PEOPLE_COLORS: [&str; 6] = ["#1f7d37", "#b8560b", "#8a3ab9", "#0b6e99", "#b0307a", "#6e6200"];

/// 建表和升级的每一步。新建时从头走到尾，旧库从自己的版本接着走，所以两边的表一定一样。
/// 发出去的步骤不能再改，要改表就在后面加一步。
const STEPS: [&str; 3] = [
    "
CREATE TABLE projects (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    name     TEXT NOT NULL UNIQUE CHECK (trim(name) <> ''),
    color    TEXT NOT NULL,
    keywords TEXT NOT NULL DEFAULT '[]'
);
CREATE TABLE people (
    name  TEXT PRIMARY KEY NOT NULL,
    color TEXT NOT NULL
);
CREATE TABLE items (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    title      TEXT NOT NULL CHECK (trim(title) <> ''),
    raw_text   TEXT NOT NULL DEFAULT '',
    note       TEXT NOT NULL DEFAULT '',
    project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL,
    due        TEXT CHECK (due GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    state      TEXT NOT NULL DEFAULT 'todo' CHECK (state IN ('todo','doing','done')),
    who        TEXT NOT NULL DEFAULT '[]',
    waits_for  INTEGER REFERENCES items(id) ON DELETE SET NULL CHECK (waits_for <> id),
    rank       REAL NOT NULL,
    pinned     INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0,1)),
    reason     TEXT NOT NULL DEFAULT '',
    author     TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    done_at    TEXT
);
CREATE INDEX idx_items_state ON items(state, rank);
CREATE INDEX idx_items_waits ON items(waits_for);
CREATE INDEX idx_items_project ON items(project_id);
CREATE TABLE steps (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    item_id  INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    text     TEXT NOT NULL CHECK (trim(text) <> ''),
    done     INTEGER NOT NULL DEFAULT 0 CHECK (done IN (0,1))
);
CREATE INDEX idx_steps_item ON steps(item_id);
CREATE TABLE log_entries (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    item_id    INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    author     TEXT NOT NULL DEFAULT '',
    body       TEXT NOT NULL CHECK (trim(body) <> ''),
    created_at TEXT NOT NULL
);
CREATE INDEX idx_log_item ON log_entries(item_id);
CREATE TABLE undo_log (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    author     TEXT NOT NULL,
    summary    TEXT NOT NULL,
    changes    BLOB NOT NULL,
    state      INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);
CREATE TABLE meta (key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL);
",
    // 步骤和项目按记下的时间排，不再靠编号。以前的留空，排在最前，彼此仍按编号
    "
ALTER TABLE projects ADD COLUMN created_at TEXT NOT NULL DEFAULT '';
ALTER TABLE steps ADD COLUMN created_at TEXT NOT NULL DEFAULT '';
",
    // 几台 Mac 同步用的，见 sync.rs。没打开同步时都是空的
    "
CREATE TABLE sync_state (key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL);
CREATE TABLE outbox (
    n          INTEGER PRIMARY KEY,
    undo       INTEGER,
    author     TEXT NOT NULL,
    summary    TEXT NOT NULL,
    body       TEXT NOT NULL,
    changes    BLOB NOT NULL,
    created_at TEXT NOT NULL
);
CREATE TABLE same_projects (id INTEGER PRIMARY KEY, same_as INTEGER NOT NULL);
CREATE TABLE missed (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    text       TEXT NOT NULL,
    created_at TEXT NOT NULL
);
",
];
const VERSION: i64 = STEPS.len() as i64;

const ROW: &str = "SELECT i.id, i.title, i.state, i.project_id, i.due, i.who, i.waits_for, i.pinned, i.reason, i.author,
    (SELECT count(*) FROM steps s WHERE s.item_id = i.id),
    (SELECT count(*) FROM steps s WHERE s.item_id = i.id AND s.done = 0) FROM items i";

pub struct Store {
    pub(crate) db: Connection,
    pub(crate) dir: PathBuf,
    now: Option<Zoned>,
}

/// 一次改动的结果
struct Done {
    message: String,
    id: Option<i64>,
}

fn said(message: impl Into<String>) -> Result<Done> {
    Ok(Done { message: message.into(), id: None })
}

impl Store {
    /// 数据放在哪：环境变量 PL_DATA，没有就用系统的应用数据目录
    pub fn default_dir() -> PathBuf {
        if let Some(dir) = std::env::var_os("PL_DATA").filter(|d| !d.is_empty()) {
            return dir.into();
        }
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        if cfg!(target_os = "macos") {
            home.join("Library/Application Support/Plane Lite")
        } else {
            home.join(".local/share/plane-lite")
        }
    }

    pub fn open(dir: impl AsRef<Path>) -> Result<Store> {
        let dir = dir.as_ref().to_path_buf();
        std::fs::create_dir_all(dir.join("uploads"))?;
        let db = Connection::open(dir.join("plane.db"))?;
        db.execute_batch(
            "PRAGMA busy_timeout = 5000; PRAGMA synchronous = FULL; PRAGMA fullfsync = ON; PRAGMA foreign_keys = ON;",
        )?;
        use_wal(&db)?;
        let mut store = Store { db, dir, now: None };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&mut self) -> Result<()> {
        let version = |db: &Connection| db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0));
        if version(&self.db)? == VERSION {
            return Ok(());
        }
        // 两个程序同时启动时，只有一个来建表或升级。中途出错就整个退回去，还是原来的样子
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let old = version(&tx)?;
        if old > VERSION {
            return Err(Error::Newer);
        }
        for step in &STEPS[old as usize..] {
            tx.execute_batch(step)?;
        }
        tx.pragma_update(None, "user_version", VERSION)?;
        Ok(tx.commit()?)
    }

    /// 测试用：把“现在”定住
    pub fn at(mut self, now: Zoned) -> Store {
        self.now = Some(now);
        self
    }

    pub(crate) fn now(&self) -> Zoned {
        self.now.clone().unwrap_or_else(Zoned::now)
    }

    fn today(&self) -> Date {
        self.now().date()
    }

    pub(crate) fn stamp(&self) -> String {
        self.now().timestamp().to_string()
    }

    /// 别的程序每改一次，这个数就变；自己改的不算
    pub fn outside_changes(&self) -> Result<i64> {
        Ok(self.db.query_row("PRAGMA data_version", [], |r| r.get(0))?)
    }

    // ---------------------------------------------------------------- 读

    fn projects(&self) -> Result<Vec<Project>> {
        let mut q = self.db.prepare_cached("SELECT id, name, color, keywords FROM projects ORDER BY created_at, id")?;
        let rows = q.query_map([], |r| {
            Ok(Project { id: r.get(0)?, name: r.get(1)?, color: r.get(2)?, keywords: list(r.get(3)?) })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn people(&self) -> Result<Vec<Person>> {
        let mut q = self.db.prepare_cached("SELECT name, color FROM people ORDER BY rowid")?;
        let rows = q.query_map([], |r| Ok(Person { name: r.get(0)?, color: r.get(1)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn rows(&self, tail: &str, args: impl rusqlite::Params) -> Result<Vec<Row>> {
        let today = self.today();
        let mut q = self.db.prepare_cached(&format!("{ROW} {tail}"))?;
        let mut rows = q.query_map(args, |r| row(r, today))?.collect::<rusqlite::Result<Vec<_>>>()?;
        self.explain(&mut rows)?;
        Ok(rows)
    }

    /// 补上“被谁卡住”和理由
    fn explain(&self, rows: &mut [Row]) -> Result<()> {
        let mut q = self.db.prepare_cached(
            "SELECT a.id, b.title, b.id, a.title FROM items a JOIN items b ON b.id = a.waits_for
             WHERE a.state <> 'done' AND b.state <> 'done' ORDER BY a.rank DESC",
        )?;
        let (mut stuck, mut next) = (HashMap::new(), HashMap::new());
        for pair in q.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?)))? {
            let (waiting, on_title, on, title) = pair?;
            stuck.insert(waiting, on_title);
            next.insert(on, title);
        }
        for t in rows.iter_mut().filter(|t| t.state != State::Done) {
            t.stuck_on = stuck.remove(&t.id);
            if t.why.is_empty() {
                t.why = why(t, next.get(&t.id));
            }
        }
        Ok(())
    }

    pub fn row(&self, id: i64) -> Result<Row> {
        self.rows("WHERE i.id = ?1", [id])?.pop().ok_or(Error::NoItem(id))
    }

    fn open_rows(&self) -> Result<Vec<Row>> {
        self.rows("WHERE i.state <> 'done' ORDER BY i.rank, i.id", [])
    }

    pub fn snapshot(&self) -> Result<Snapshot> {
        let sorted = match (self.meta("sorted_at")?, self.meta("sorted_by")?) {
            (Some(at), by) => {
                let by = by.filter(|b| !b.is_empty()).map(|b| b + " ").unwrap_or_default();
                format!("{by}{} 排过先后", sort_time(&at, &self.now())).replace("刚刚 ", "刚刚")
            }
            _ => String::new(),
        };
        let mut q = self.db.prepare_cached(
            "SELECT project_id, who <> '[]', count(*) FROM items WHERE state = 'done' GROUP BY 1, 2",
        )?;
        let done_counts = q
            .query_map([], |r| Ok(DoneCount { project_id: r.get(0)?, given: r.get(1)?, count: r.get(2)? }))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Snapshot {
            today: self.today().to_string(),
            sorted,
            projects: self.projects()?,
            people: self.people()?,
            open: self.open_rows()?,
            done: self.rows("WHERE i.state = 'done' ORDER BY i.done_at DESC, i.id DESC LIMIT ?1", [DONE_SHOWN])?,
            done_counts,
            sync: self.sync_note()?,
        })
    }

    pub fn detail(&self, id: i64) -> Result<Detail> {
        let row = self.row(id)?;
        let (note, raw_text) =
            self.db.query_row("SELECT note, raw_text FROM items WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut q = self.db.prepare_cached("SELECT id, text, done FROM steps WHERE item_id = ?1 ORDER BY created_at, id")?;
        let steps = q
            .query_map([id], |r| Ok(Step { id: r.get(0)?, text: r.get(1)?, done: r.get(2)? }))?
            .collect::<rusqlite::Result<_>>()?;
        let now = self.now();
        let mut q = self.db.prepare_cached("SELECT author, created_at, body FROM log_entries WHERE item_id = ?1 ORDER BY created_at, id")?;
        let log = q
            .query_map([id], |r| {
                Ok(LogEntry { author: r.get(0)?, when: log_time(&r.get::<_, String>(1)?, &now), body: r.get(2)? })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Detail { row, note, raw_text, steps, log })
    }

    fn read_line(&self, text: &str, mute: &[String]) -> Result<(Found, Vec<Project>)> {
        let projects = self.projects()?;
        let people: Vec<String> = self.people()?.into_iter().map(|p| p.name).collect();
        Ok((parse::read(text, self.today(), &projects, &people, mute), projects))
    }

    /// 边打字边显示的标签
    pub fn chips(&self, text: &str, mute: &[String]) -> Result<Vec<Chip>> {
        let (found, projects) = self.read_line(text, mute)?;
        Ok(found.chips(self.today(), &projects))
    }

    fn meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    // ---------------------------------------------------------------- 写

    /// 做一次改动。`author` 为空表示本人，否则是 Agent 的名字。
    pub fn run(&mut self, op: Op, author: &str) -> Result<Reply> {
        if let Op::Undo { id } = op {
            return self.undo(id, author);
        }
        self.db.execute_batch("BEGIN IMMEDIATE")?;
        match self.record(&op, author) {
            Ok(reply) => {
                self.db.execute_batch("COMMIT")?;
                crate::notify::post();
                let item = match (&op, reply.id) {
                    (Op::Add { .. }, Some(id)) => Some(self.row(id)?),
                    _ => None,
                };
                Ok(Reply { item, ..reply })
            }
            Err(e) => {
                let _ = self.db.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }

    fn record(&self, op: &Op, author: &str) -> Result<Reply> {
        let ((done, changes), all) = self.shared(|| self.track(&UNDOABLE, || self.apply(op, author)))?;
        let mut undo = None;
        if !changes.is_empty() {
            self.db.execute(
                "INSERT INTO undo_log (author, summary, changes, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![author, done.message, changes, self.stamp()],
            )?;
            let id = self.db.last_insert_rowid();
            self.db.execute("DELETE FROM undo_log WHERE id <= ?1", [id - KEEP_UNDO])?;
            undo = Some(id);
        }
        self.enqueue(undo, author, &done.message, &all)?;
        Ok(Reply { message: done.message, undo, id: done.id, item: None })
    }

    /// 做一件事，录下这几张表从什么变成了什么。没变就是空的
    pub(crate) fn track<T>(&self, tables: &[&str], f: impl FnOnce() -> Result<T>) -> Result<(T, Vec<u8>)> {
        let mut session = Session::new(&self.db)?;
        for table in tables {
            session.attach(Some(*table))?;
        }
        let out = f()?;
        let mut changes = vec![];
        if !session.is_empty() {
            session.changeset_strm(&mut changes)?;
        }
        Ok((out, changes))
    }

    /// 关掉连带动作（删项目时清空归属、删事时删步骤）做一次改动。
    /// 撤销和合并是照着录下的内容做的，不关会和连带动作撞上
    pub(crate) fn loosely<T>(&self, f: impl FnOnce() -> Result<T>) -> Result<T> {
        self.db.execute_batch("PRAGMA foreign_keys = OFF")?;
        let result = self.db.execute_batch("BEGIN IMMEDIATE").map_err(Error::from).and_then(|_| {
            let result = f().and_then(|out| Ok(self.db.execute_batch("COMMIT").map(|_| out)?));
            if result.is_err() {
                let _ = self.db.execute_batch("ROLLBACK");
            }
            result
        });
        self.db.execute_batch("PRAGMA foreign_keys = ON")?;
        result
    }

    fn undo(&self, id: Option<i64>, author: &str) -> Result<Reply> {
        let blocked = self.loosely(|| {
            let (blocked, all) = self.shared(|| self.take_back(id, author))?;
            self.enqueue(None, author, "撤销", &all)?;
            Ok(blocked)
        })?;
        if let Some(summary) = blocked {
            return Err(Error::ChangedSince(summary));
        }
        crate::notify::post();
        Ok(Reply { message: "已撤销".into(), ..Reply::default() })
    }

    /// 后来又改过、不能撤销时，返回那次改动的说明
    fn take_back(&self, id: Option<i64>, author: &str) -> Result<Option<String>> {
        let cols = "SELECT id, summary, changes FROM undo_log WHERE state = 0";
        let read = |r: &SqlRow| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Vec<u8>>(2)?));
        let found = match id {
            Some(id) => self.db.query_row(&format!("{cols} AND id = ?1"), [id], read),
            None => self.db.query_row(&format!("{cols} AND author = ?1 ORDER BY id DESC LIMIT 1"), [author], read),
        };
        let (id, summary, changes) = found.optional()?.ok_or(Error::NothingToUndo)?;
        let mut inverse = vec![];
        invert_strm(&mut &changes[..], &mut inverse)?;
        self.db.execute_batch("SAVEPOINT back")?;
        let applied = self
            .db
            .apply_strm(&mut &inverse[..], None::<fn(&str) -> bool>, |_, _| ConflictAction::SQLITE_CHANGESET_ABORT)
            .is_ok();
        // 撤掉的东西上如果还挂着后来加的内容，也不能撤
        let undone = applied && !self.db.prepare("PRAGMA foreign_key_check")?.exists([])?;
        self.db.execute_batch(if undone { "RELEASE back" } else { "ROLLBACK TO back; RELEASE back" })?;
        // 撤不了的标成 2，下次撤销就跳过它，接着往前撤
        self.db.execute("UPDATE undo_log SET state = ?2 WHERE id = ?1", [id, if undone { 1 } else { 2 }])?;
        Ok((!undone).then_some(summary))
    }

    fn apply(&self, op: &Op, author: &str) -> Result<Done> {
        match op {
            Op::Add { text, mute, view, project, due } => self.add(text, mute, view, project.as_deref(), due.as_deref(), author),
            Op::Check { id } => {
                let to = if self.row(*id)?.state == State::Done { State::Todo } else { State::Done };
                self.set_state(*id, to)
            }
            Op::State { id, state } => self.set_state(*id, *state),
            Op::Title { id, text } => {
                let text = filled(text)?.replace('\n', " ");
                self.set(*id, "title = ?2", params![id, text])?;
                said("改好了")
            }
            Op::Note { id, text } => {
                self.set(*id, "note = ?2", params![id, text.trim_end()])?;
                said("备注存好了")
            }
            Op::Due { id, due } => {
                let due = due.as_deref().filter(|d| !d.is_empty()).map(date).transpose()?;
                self.set(*id, "due = ?2, reason = ''", params![id, due.map(|d| d.to_string())])?;
                said(due.map(|d| format!("定在{}", due_words(d, self.today()))).unwrap_or("不定时间了".into()))
            }
            Op::Project { id, project } => {
                let name = project.map(|p| self.project(p)).transpose()?;
                self.set(*id, "project_id = ?2", params![id, project])?;
                said(name.map(|p| format!("归到“{}”", p.name)).unwrap_or("不归项目了".into()))
            }
            Op::ProjectNew { id, name } => {
                let name = filled(name)?;
                let old = self.projects()?.into_iter().find(|p| p.name == name);
                let project = old.map(|p| Ok(p.id)).unwrap_or_else(|| self.new_project(name))?;
                self.set(*id, "project_id = ?2", params![id, project])?;
                Ok(Done { message: format!("归到“{name}”"), id: Some(project) })
            }
            Op::Give { id, who } => self.give(*id, who),
            Op::Wait { id, on } => self.wait(*id, *on),
            Op::Unpin { id } => {
                self.set(*id, "pinned = 0", params![id])?;
                said("下次重新排时会一起排")
            }
            Op::Remove { id } => {
                self.row(*id)?;
                self.db.execute("DELETE FROM items WHERE id = ?1", [id])?;
                said("删掉了")
            }
            Op::StepAdd { id, text } => {
                self.row(*id)?;
                self.db.execute(
                    "INSERT INTO steps (id, item_id, text, created_at) VALUES (?1, ?2, ?3, ?4)",
                    params![self.fresh("steps")?, id, filled(text)?, self.stamp()],
                )?;
                said("加了一步")
            }
            Op::StepFlip { step } => {
                let done: bool = self
                    .db
                    .query_row("UPDATE steps SET done = 1 - done WHERE id = ?1 RETURNING done", [step], |r| r.get(0))
                    .optional()?
                    .ok_or(Error::NoStep)?;
                said(if done { "做完一步" } else { "这一步重新打开了" })
            }
            Op::StepRemove { step } => match self.db.execute("DELETE FROM steps WHERE id = ?1", [step])? {
                0 => Err(Error::NoStep),
                _ => said("删掉了一步"),
            },
            Op::Log { id, text } => {
                self.row(*id)?;
                self.db.execute(
                    "INSERT INTO log_entries (id, item_id, author, body, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![self.fresh("log_entries")?, id, author, filled(text)?, self.stamp()],
                )?;
                said("记下了")
            }
            Op::Place { id, before, after, state } => self.place(*id, *before, *after, *state),
            Op::Resort => self.resort(),
            Op::Order { order } => self.follow(order, author),
            Op::AddProject { name } => {
                let id = self.new_project(filled(name)?)?;
                Ok(Done { message: format!("加好了“{}”", name.trim()), id: Some(id) })
            }
            Op::RenameProject { id, name } => {
                let name = filled(name)?;
                self.project(*id)?;
                if self.projects()?.iter().any(|p| p.name == name && p.id != *id) {
                    return Err(Error::NameTaken(name.into()));
                }
                self.db.execute("UPDATE projects SET name = ?2 WHERE id = ?1", params![id, name])?;
                said("改好了")
            }
            Op::DropProject { id } => {
                let p = self.project(*id)?;
                self.db.execute("DELETE FROM projects WHERE id = ?1", [id])?;
                said(format!("删掉了“{}”，里面的事还在", p.name))
            }
            Op::Keywords { id, keywords } => {
                let p = self.project(*id)?;
                let words: Vec<&str> = keywords.iter().map(|k| k.trim()).filter(|k| !k.is_empty()).collect();
                self.db.execute("UPDATE projects SET keywords = ?2 WHERE id = ?1", params![id, serde_json::json!(words).to_string()])?;
                said(if words.is_empty() { format!("“{}”没有关键词了", p.name) } else { format!("提到{}，就归到“{}”", words.join("、"), p.name) })
            }
            Op::Undo { .. } => unreachable!("在 run 里处理"),
        }
    }

    /// 改一件事的几个字段，顺便确认它还在
    fn set(&self, id: i64, fields: &str, args: impl rusqlite::Params) -> Result<()> {
        match self.db.execute(&format!("UPDATE items SET {fields} WHERE id = ?1"), args)? {
            0 => Err(Error::NoItem(id)),
            _ => Ok(()),
        }
    }

    fn project(&self, id: i64) -> Result<Project> {
        self.projects()?.into_iter().find(|p| p.id == id).ok_or_else(|| Error::NoProject(id.to_string()))
    }

    fn new_project(&self, name: &str) -> Result<i64> {
        let all = self.projects()?;
        if all.iter().any(|p| p.name == name) {
            return Err(Error::NameTaken(name.into()));
        }
        let color = PROJECT_COLORS.iter().find(|c| !all.iter().any(|p| p.color == **c));
        let color = color.unwrap_or(&PROJECT_COLORS[all.len() % PROJECT_COLORS.len()]);
        self.db.execute(
            "INSERT INTO projects (id, name, color, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![self.fresh("projects")?, name, color, self.stamp()],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    /// 没见过的人记下来，以后能补全名字
    fn meet(&self, who: &[String]) -> Result<()> {
        for name in who {
            let n: usize = self.db.query_row("SELECT count(*) FROM people", [], |r| r.get::<_, i64>(0))? as usize;
            self.db.execute(
                "INSERT INTO people (name, color) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
                [name.as_str(), PEOPLE_COLORS[n % PEOPLE_COLORS.len()]],
            )?;
        }
        Ok(())
    }

    fn add(&self, text: &str, mute: &[String], view: &str, project: Option<&str>, due: Option<&str>, author: &str) -> Result<Done> {
        let raw = filled(text)?;
        let (found, projects) = self.read_line(raw, mute)?;
        let mut unknown = String::new();
        let project_id = match project {
            Some(name) => {
                let hit = projects.iter().find(|p| p.name == name.trim()).map(|p| p.id);
                if hit.is_none() {
                    unknown = format!("（没有“{}”这个项目）", name.trim());
                }
                hit
            }
            None => found.project.or_else(|| projects.iter().find(|p| p.id.to_string() == view).map(|p| p.id)),
        };
        // 指明的日期写错了也照样记下，只是不定时间
        let due = match due {
            Some(d) => date(d).ok(),
            None => found.due,
        };
        self.meet(&found.who)?;
        let given = !found.who.is_empty();
        let due = due.map(|d| d.to_string());
        let rank = self.rank_for(order::slot(&self.live(None)?, given, due.as_deref()), None)?;
        self.db.execute(
            "INSERT INTO items (id, title, raw_text, project_id, due, who, rank, author, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![self.fresh("items")?, found.title, raw, project_id, due, serde_json::json!(found.who).to_string(), rank, author, self.stamp()],
        )?;
        let id = self.db.last_insert_rowid();
        let mut peers = self.open_rows()?;
        peers.retain(|t| t.shown_in(view) && t.given() == given);
        let spot = peers.iter().position(|t| t.id == id);
        let home = match project_id.and_then(|p| projects.iter().find(|x| x.id == p)) {
            Some(p) => format!("在“{}”里", p.name),
            None => "在“没归项目”里".to_string(),
        };
        let place = match (given, spot) {
            (true, Some(_)) => format!("在{}手里", who_words(&found.who)),
            (true, None) => format!("在{}手里，{home}", who_words(&found.who)),
            (false, Some(i)) => format!("排在第 {}", i + 1),
            (false, None) => home,
        };
        Ok(Done { message: format!("记下了，{place}{unknown}"), id: Some(id) })
    }

    fn set_state(&self, id: i64, to: State) -> Result<Done> {
        let t = self.row(id)?;
        if t.state == to {
            return said("");
        }
        let done_at = (to == State::Done).then(|| self.stamp());
        self.set(id, "state = ?2, done_at = ?3, reason = ''", params![id, to.key(), done_at])?;
        if to != State::Done {
            return said(if t.state == State::Done { "重新打开了".into() } else { format!("改成“{}”", to.name()) });
        }
        let ok = if t.given() { format!("{}给了", who_words(&t.who)) } else { "做完了".into() };
        let next: Option<String> = self
            .db
            .query_row("SELECT title FROM items WHERE waits_for = ?1 AND state <> 'done' ORDER BY rank LIMIT 1", [id], |r| r.get(0))
            .optional()?;
        said(next.map(|n| format!("{ok}，“{}”可以开始了", short(&n, 14))).unwrap_or(ok))
    }

    fn give(&self, id: i64, who: &[String]) -> Result<Done> {
        let mut names: Vec<String> = vec![];
        for w in who.iter().map(|w| w.trim().trim_start_matches(['@', '＠']).to_string()) {
            if !w.is_empty() && !names.contains(&w) {
                names.push(w);
            }
        }
        let t = self.row(id)?;
        self.meet(&names)?;
        let json = serde_json::json!(names).to_string();
        let given = !names.is_empty();
        if t.given() == given || t.state == State::Done {
            self.set(id, "who = ?2", params![id, json])?;
        } else {
            // 换到另一段，重新找位置
            let rank = self.rank_for(order::slot(&self.live(Some(id))?, given, t.due.as_deref()), Some(id))?;
            self.set(id, "who = ?2, rank = ?3, pinned = 0, reason = ''", params![id, json, rank])?;
        }
        said(if given { format!("在{}手里", who_words(&names)) } else { "自己做".into() })
    }

    fn wait(&self, id: i64, on: Option<i64>) -> Result<Done> {
        self.row(id)?;
        let mut seen = HashSet::from([id]);
        let mut next = on;
        while let Some(n) = next {
            if !seen.insert(n) {
                return Err(Error::Circle);
            }
            next = self.row(n)?.waits_for;
        }
        self.set(id, "waits_for = ?2, reason = ''", params![id, on])?;
        said(if on.is_some() { "标好了，它做完会告诉你" } else { "不用等了" })
    }

    // ---------------------------------------------------------------- 先后

    fn live(&self, except: Option<i64>) -> Result<Vec<Live>> {
        let mut q = self.db.prepare_cached(
            "SELECT id, who <> '[]', pinned, state = 'doing', due, waits_for FROM items
             WHERE state <> 'done' AND id IS NOT ?1 ORDER BY rank, id",
        )?;
        let rows = q.query_map([except], |r| {
            Ok(Live { id: r.get(0)?, given: r.get(1)?, pinned: r.get(2)?, doing: r.get(3)?, due: r.get(4)?, waits_for: r.get(5)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// 要排到第 `at` 个，应该用什么数
    fn rank_for(&self, at: usize, except: Option<i64>) -> Result<f64> {
        let ranks = || -> Result<Vec<f64>> {
            let mut q = self.db.prepare_cached("SELECT rank FROM items WHERE state <> 'done' AND id IS NOT ?1 ORDER BY rank, id")?;
            let rows = q.query_map([except], |r| r.get(0))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        };
        if let Some(rank) = order::rank_at(&ranks()?, at) {
            return Ok(rank);
        }
        self.number(&self.live(except)?.iter().map(|t| t.id).collect::<Vec<_>>())?;
        Ok(order::rank_at(&ranks()?, at).unwrap_or(at as f64))
    }

    fn number(&self, ids: &[i64]) -> Result<()> {
        let mut q = self.db.prepare_cached("UPDATE items SET rank = ?2 WHERE id = ?1 AND rank <> ?2")?;
        for (i, id) in ids.iter().enumerate() {
            q.execute(params![id, (i + 1) as f64])?;
        }
        Ok(())
    }

    fn place(&self, id: i64, before: Option<i64>, after: Option<i64>, state: Option<State>) -> Result<Done> {
        let t = self.row(id)?;
        let moved = state.filter(|s| *s != t.state);
        if t.state == State::Done && moved.is_none() {
            return said(""); // 做完的按完成时间排，不能挪
        }
        let was: Vec<i64> = self.live(None)?.iter().map(|x| x.id).collect();
        let rest = self.live(Some(id))?;
        let find = |id: Option<i64>| id.and_then(|id| rest.iter().position(|x| x.id == id));
        let at = find(before).or(find(after).map(|i| i + 1)).unwrap_or(rest.len());
        let mut now: Vec<i64> = rest.iter().map(|x| x.id).collect();
        now.insert(at, id);
        if moved.is_none() && now == was {
            return said("");
        }
        let rank = self.rank_for(at, Some(id))?;
        match moved {
            Some(s) => {
                let done_at = (s == State::Done).then(|| self.stamp());
                self.set(id, "rank = ?2, state = ?3, done_at = ?4, reason = ''", params![id, rank, s.key(), done_at])?;
                said(format!("移到“{}”", s.name()))
            }
            None => {
                self.set(id, "rank = ?2, pinned = 1, reason = ''", params![id, rank])?;
                said("挪好了，重新排时不会动它")
            }
        }
    }

    fn resort(&self) -> Result<Done> {
        let live = self.live(None)?;
        let ids = order::arrange(&live);
        let same = by_segment(&live, &ids) == by_segment(&live, &live.iter().map(|t| t.id).collect::<Vec<_>>());
        self.sorted_by("")?;
        if same {
            return said("现在的顺序就合适");
        }
        self.number(&ids)?;
        let kept = live.iter().filter(|t| t.pinned).count();
        said(if kept > 0 { format!("排好了，你挪过的 {kept} 件没动") } else { "排好了".into() })
    }

    fn follow(&self, wanted: &[Placed], author: &str) -> Result<Done> {
        let live = self.live(None)?;
        self.number(&order::follow(&live, &wanted.iter().map(|w| w.id).collect::<Vec<_>>()))?;
        for t in live.iter().filter(|t| !t.pinned) {
            let reason = wanted.iter().find(|w| w.id == t.id).map(|w| short(w.reason.trim(), 60)).unwrap_or_default();
            self.db.execute("UPDATE items SET reason = ?2 WHERE id = ?1 AND reason <> ?2", params![t.id, reason])?;
        }
        self.sorted_by(author)?;
        let kept: Vec<String> = live.iter().filter(|t| t.pinned).map(|t| format!("#{}", t.id)).collect();
        said(if kept.is_empty() { "排好了".into() } else { format!("排好了，本人挪过的 {} 没动", kept.join("、")) })
    }

    fn sorted_by(&self, author: &str) -> Result<()> {
        for (key, value) in [("sorted_at", self.stamp()), ("sorted_by", author.to_string())] {
            self.db.execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                [key, &value],
            )?;
        }
        Ok(())
    }

    // ---------------------------------------------------------------- 图片和备份

    /// 存一张截图，返回写进备注的地址
    pub fn save_image(&self, bytes: &[u8]) -> Result<String> {
        let kind = match bytes {
            [0x89, b'P', b'N', b'G', ..] => "png",
            [0xff, 0xd8, 0xff, ..] => "jpg",
            [b'G', b'I', b'F', b'8', ..] => "gif",
            [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
            _ => return Err(Error::BadImage),
        };
        if bytes.len() > MAX_IMAGE {
            return Err(Error::BadImage);
        }
        let stem = self.now().strftime("%Y%m%d-%H%M%S").to_string();
        for n in 1.. {
            let name = format!("{stem}-{n}.{kind}");
            match std::fs::File::create_new(self.dir.join("uploads").join(&name)) {
                Ok(mut f) => {
                    use std::io::Write;
                    f.write_all(bytes)?;
                    f.sync_all()?;
                    return Ok(format!("uploads/{name}"));
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        unreachable!()
    }

    /// 只认自己存的图片名，不能借它读别的文件
    pub fn read_image(&self, name: &str) -> Result<(Vec<u8>, &'static str)> {
        let ok = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.') && !name.contains("..");
        let kind = match name.rsplit_once('.').map(|(_, k)| k) {
            Some("png") => "image/png",
            Some("jpg") => "image/jpeg",
            Some("gif") => "image/gif",
            Some("webp") => "image/webp",
            _ => return Err(Error::BadImage),
        };
        if !ok {
            return Err(Error::BadImage);
        }
        Ok((std::fs::read(self.dir.join("uploads").join(name))?, kind))
    }

    /// 备份到一个还不存在的目录；程序开着也能用
    pub fn backup(&self, to: &Path) -> Result<()> {
        if to.exists() {
            return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, format!("{} 已经有了", to.display())).into());
        }
        std::fs::create_dir_all(to.join("uploads"))?;
        self.db.execute("VACUUM INTO ?1", [to.join("plane.db").to_string_lossy()])?;
        for f in std::fs::read_dir(self.dir.join("uploads"))? {
            let f = f?;
            std::fs::copy(f.path(), to.join("uploads").join(f.file_name()))?;
        }
        Ok(())
    }
}

/// 新库第一次要换成 WAL。这一步碰到别的程序也在开，SQLite 不管 busy_timeout，直接报忙，所以自己等
fn use_wal(db: &Connection) -> Result<()> {
    let mut left = 500;
    loop {
        match db.execute_batch("PRAGMA journal_mode = WAL") {
            Err(e) if left > 0 && e.sqlite_error_code() == Some(ErrorCode::DatabaseBusy) => {
                left -= 1;
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            done => return Ok(done?),
        }
    }
}

fn row(r: &SqlRow, today: Date) -> rusqlite::Result<Row> {
    let state = State::read(&r.get::<_, String>(2)?).unwrap_or(State::Todo);
    let due: Option<String> = r.get(4)?;
    let day = due.as_deref().and_then(|d| d.parse::<Date>().ok());
    let open = state != State::Done;
    Ok(Row {
        id: r.get(0)?,
        title: r.get(1)?,
        state,
        project_id: r.get(3)?,
        due,
        due_words: day.map(|d| due_words(d, today)).unwrap_or_default(),
        late: open && day.is_some_and(|d| d < today),
        due_today: open && day == Some(today),
        who: list(r.get(5)?),
        waits_for: r.get(6)?,
        stuck_on: None,
        pinned: r.get(7)?,
        why: if open { r.get(8)? } else { String::new() },
        author: r.get(9)?,
        steps_total: r.get(10)?,
        steps_left: r.get(11)?,
    })
}

fn why(t: &Row, next: Option<&String>) -> String {
    let mut out = vec![];
    let doing = t.state == State::Doing;
    let left = (t.steps_left > 0).then(|| format!("还剩 {} 步", t.steps_left));
    if t.given() && doing {
        out.push(format!("{}在做", who_words(&t.who)));
    }
    if t.late && t.given() {
        out.push(format!("该给了，问问{}", who_words(&t.who)));
    } else if t.late {
        out.push(left.map(|l| format!("已经晚了，{l}")).unwrap_or("已经晚了".into()));
    } else if let Some(left) = left.filter(|_| doing && !t.given()) {
        out.push(left);
    }
    if let Some(next) = next {
        out.push(format!("做完它，“{}”才能开始", short(next, 14)));
    }
    if out.is_empty() && t.pinned {
        out.push("你放在这里的".into());
    }
    out.join("；")
}

fn by_segment(live: &[Live], ids: &[i64]) -> [Vec<i64>; 2] {
    let given: HashSet<i64> = live.iter().filter(|t| t.given).map(|t| t.id).collect();
    [false, true].map(|g| ids.iter().copied().filter(|id| given.contains(id) == g).collect())
}

fn list(json: String) -> Vec<String> {
    serde_json::from_str(&json).unwrap_or_default()
}

fn filled(s: &str) -> Result<&str> {
    let s = s.trim();
    if s.is_empty() { Err(Error::Empty) } else { Ok(s) }
}

fn date(s: &str) -> Result<Date> {
    s.trim().parse().map_err(|_| Error::BadDate(s.into()))
}
