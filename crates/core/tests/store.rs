use plane_core::{Error, Op, Placed, Reply, State, Store};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

struct Dir(PathBuf);
impl Dir {
    fn new() -> Dir {
        static N: AtomicU32 = AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!("plane-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        Dir(d)
    }
    fn open(&self) -> Store {
        Store::open(&self.0).unwrap().at("2026-12-23T09:00[UTC]".parse().unwrap())
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn add(s: &mut Store, text: &str) -> i64 {
    me(s, Op::Add { text: text.into(), mute: vec![], view: String::new(), project: None, due: None }).id.unwrap()
}
#[track_caller]
fn me(s: &mut Store, op: Op) -> Reply {
    s.run(op, "").unwrap()
}
#[track_caller]
fn fails(s: &mut Store, op: Op) -> String {
    s.run(op, "").unwrap_err().to_string()
}
fn open(s: &Store) -> Vec<i64> {
    s.snapshot().unwrap().open.iter().map(|t| t.id).collect()
}
fn undo(s: &mut Store) -> Result<Reply, Error> {
    s.run(Op::Undo { id: None }, "")
}
fn project(s: &mut Store, name: &str, words: &[&str]) -> i64 {
    let id = me(s, Op::AddProject { name: name.into() }).id.unwrap();
    me(s, Op::Keywords { id, keywords: words.iter().map(|w| w.to_string()).collect() });
    id
}

#[test]
fn capture() {
    let d = Dir::new();
    let mut s = d.open();
    let gw = project(&mut s, "边缘网关", &["网关"]);
    let other = project(&mut s, "家里", &[]);
    add(&mut s, "约体检");
    let r = me(&mut s, Op::Add { text: "周五前问一下网关日志".into(), mute: vec![], view: String::new(), project: None, due: None });
    assert_eq!(r.message, "记下了，排在第 1");
    let t = r.item.unwrap();
    assert_eq!((t.title.as_str(), t.due.as_deref(), t.project_id, t.due_words.as_str()), ("问一下网关日志", Some("2026-12-25"), Some(gw), "周五"));
    assert_eq!(s.detail(t.id).unwrap().raw_text, "周五前问一下网关日志");

    let see = |s: &mut Store, text: &str, view: i64| me(s, Op::Add { text: text.into(), mute: vec![], view: view.to_string(), project: None, due: None });
    assert_eq!(see(&mut s, "买灯泡", other).item.unwrap().project_id, Some(other));
    assert_eq!(see(&mut s, "看网关告警", other).message, "记下了，在“边缘网关”里");
    assert_eq!(see(&mut s, "@周工 给样例", other).message, "记下了，在周工手里");

    // 指明的项目和日期不对，也要照样记下
    let r = me(&mut s, Op::Add { text: "写周报".into(), mute: vec![], view: String::new(), project: Some("没这个".into()), due: Some("后天吧".into()) });
    assert!(r.message.contains("没有“没这个”这个项目"));
    assert_eq!(fails(&mut s, Op::Add { text: " \n".into(), mute: vec![], view: String::new(), project: None, due: None }), "内容是空的");
}

#[test]
fn undo_brings_everything_back() {
    let d = Dir::new();
    let mut s = d.open();
    let a = add(&mut s, "甲");
    let b = add(&mut s, "乙");
    me(&mut s, Op::Wait { id: b, on: Some(a) });
    me(&mut s, Op::StepAdd { id: a, text: "一".into() });
    me(&mut s, Op::Note { id: a, text: "备注".into() });
    s.run(Op::Log { id: a, text: "过程".into() }, "Claude").unwrap();
    let before = serde_json::to_string(&(s.detail(a).unwrap(), s.detail(b).unwrap())).unwrap();
    me(&mut s, Op::Remove { id: a });
    assert_eq!(s.row(b).unwrap().waits_for, None);
    undo(&mut s).unwrap();
    assert_eq!(serde_json::to_string(&(s.detail(a).unwrap(), s.detail(b).unwrap())).unwrap(), before);
    // 删掉的编号不会再用
    me(&mut s, Op::Remove { id: b });
    assert!(add(&mut s, "丙") > b);
}

#[test]
fn undo_never_covers_later_changes() {
    let d = Dir::new();
    let mut s = d.open();
    let a = add(&mut s, "甲");
    // 别的字段后来变了，不影响
    me(&mut s, Op::Title { id: a, text: "乙".into() });
    s.run(Op::Due { id: a, due: Some("2026-12-30".into()) }, "Claude").unwrap();
    undo(&mut s).unwrap();
    assert_eq!((s.row(a).unwrap().title.as_str(), s.row(a).unwrap().due.as_deref()), ("甲", Some("2026-12-30")));
    // 同一个字段后来又改过，不撤，并且下次跳过它
    me(&mut s, Op::StepAdd { id: a, text: "一步".into() });
    me(&mut s, Op::Title { id: a, text: "丙".into() });
    s.run(Op::Title { id: a, text: "丁".into() }, "Claude").unwrap();
    assert!(matches!(undo(&mut s), Err(Error::ChangedSince(_))));
    assert_eq!(s.row(a).unwrap().title, "丁");
    undo(&mut s).unwrap();
    assert_eq!(s.row(a).unwrap().steps_total, 0);
}

#[test]
fn undo_keeps_what_was_hung_on_later() {
    let d = Dir::new();
    let mut s = d.open();
    let a = add(&mut s, "甲");
    s.run(Op::Log { id: a, text: "Agent 的结论".into() }, "Claude").unwrap();
    assert!(matches!(undo(&mut s), Err(Error::ChangedSince(_))));
    assert_eq!(s.detail(a).unwrap().log.len(), 1);

    let p = me(&mut s, Op::ProjectNew { id: a, name: "家里".into() }).id.unwrap();
    undo(&mut s).unwrap();
    assert!(s.snapshot().unwrap().projects.is_empty());
    let p2 = me(&mut s, Op::AddProject { name: "家里".into() }).id.unwrap();
    assert_ne!(p, p2);
    s.run(Op::Project { id: a, project: Some(p2) }, "Claude").unwrap();
    assert!(matches!(undo(&mut s), Err(Error::ChangedSince(_))));
    assert_eq!(s.row(a).unwrap().project_id, Some(p2));
}

#[test]
fn undo_only_your_own() {
    let d = Dir::new();
    let mut s = d.open();
    let a = add(&mut s, "甲");
    let by = s.run(Op::Title { id: a, text: "Agent 改的".into() }, "Claude").unwrap().undo;
    undo(&mut s).unwrap_err(); // 标题后来变了，“记下”不能撤
    assert!(matches!(undo(&mut s), Err(Error::NothingToUndo)));
    me(&mut s, Op::Undo { id: by });
    assert_eq!(s.row(a).unwrap().title, "甲");
    assert!(matches!(s.run(Op::Undo { id: by }, ""), Err(Error::NothingToUndo)));
}

#[test]
fn dropping_a_project_keeps_its_items() {
    let d = Dir::new();
    let mut s = d.open();
    let p = project(&mut s, "家里", &["灯"]);
    let a = add(&mut s, "买灯泡");
    assert_eq!(me(&mut s, Op::DropProject { id: p }).message, "删掉了“家里”，里面的事还在");
    assert_eq!(s.row(a).unwrap().project_id, None);
    undo(&mut s).unwrap();
    assert_eq!(s.row(a).unwrap().project_id, Some(p));
    project(&mut s, "公司", &[]);
    assert_eq!(fails(&mut s, Op::RenameProject { id: p, name: "公司".into() }), "已经有“公司”了");
    assert_eq!(fails(&mut s, Op::AddProject { name: "公司".into() }), "已经有“公司”了");
}

#[test]
fn moving() {
    let d = Dir::new();
    let mut s = d.open();
    let [a, b, c] = ["甲", "乙", "丙"].map(|t| add(&mut s, t));
    let place = |s: &mut Store, id, before, after, state| me(s, Op::Place { id, before, after, state });
    assert_eq!(place(&mut s, c, Some(a), None, None).message, "挪好了，重新排时不会动它");
    assert_eq!(open(&s), [c, a, b]);
    assert!(s.row(c).unwrap().pinned && s.row(c).unwrap().why == "你放在这里的");
    let same = place(&mut s, c, Some(a), None, None);
    assert_eq!((same.message.as_str(), same.undo), ("", None));
    place(&mut s, c, None, Some(b), None);
    assert_eq!(open(&s), [a, b, c]);
    // 换进展不算亲手挪过
    assert_eq!(place(&mut s, b, Some(a), None, Some(State::Doing)).message, "移到“在做”");
    assert_eq!((open(&s), s.row(b).unwrap().pinned), (vec![b, a, c], false));
    undo(&mut s).unwrap();
    assert_eq!((open(&s), s.row(b).unwrap().state), (vec![a, b, c], State::Todo));
    // 在同一个缝里反复插，挤满了会自动重新编号
    for _ in 0..120 {
        place(&mut s, c, Some(b), None, None);
        place(&mut s, a, Some(c), None, None);
        place(&mut s, a, Some(b), None, None);
        place(&mut s, c, Some(a), None, None);
    }
    assert_eq!(open(&s), [c, a, b]);
}

#[test]
fn sorting_and_reasons() {
    let d = Dir::new();
    let mut s = d.open();
    let a = add(&mut s, "甲");
    let b = add(&mut s, "乙");
    let c = add(&mut s, "明天丙");
    assert_eq!(open(&s), [c, a, b]);
    assert_eq!(s.snapshot().unwrap().sorted, "");
    let order = |ids: &[(i64, &str)]| Op::Order { order: ids.iter().map(|(id, r)| Placed { id: *id, reason: r.to_string() }).collect() };
    s.run(order(&[(b, "另一件在等它"), (c, "")]), "Claude").unwrap();
    assert_eq!((open(&s), s.row(b).unwrap().why.as_str()), (vec![b, c, a], "另一件在等它"));
    assert_eq!(s.snapshot().unwrap().sorted, "Claude 刚刚排过先后");
    // 时间改了，原来的理由就过时了
    me(&mut s, Op::Due { id: b, due: Some("2026-12-22".into()) });
    assert_eq!(s.row(b).unwrap().why, "已经晚了");
    me(&mut s, Op::Place { id: a, before: Some(b), after: None, state: None });
    let r = s.run(order(&[(c, ""), (b, ""), (a, "")]), "Claude").unwrap();
    assert_eq!((r.message, open(&s)), (format!("排好了，本人挪过的 #{a} 没动"), vec![a, c, b]));
    assert_eq!(me(&mut s, Op::Resort).message, "排好了，你挪过的 1 件没动");
    assert_eq!(open(&s), [a, b, c]);
    let again = me(&mut s, Op::Resort);
    assert_eq!((again.message.as_str(), again.undo), ("现在的顺序就合适", None));
    assert_eq!(s.snapshot().unwrap().sorted, "刚刚排过先后");
    // 撤销排序时，之后新记的还在
    let new = add(&mut s, "新的");
    undo(&mut s).unwrap();
    undo(&mut s).unwrap();
    assert!(!open(&s).contains(&new));
    assert_eq!(open(&s), [a, c, b]);
}

#[test]
fn waiting() {
    let d = Dir::new();
    let mut s = d.open();
    let [a, b, c] = ["甲", "乙", "丙"].map(|t| add(&mut s, t));
    me(&mut s, Op::Wait { id: b, on: Some(a) });
    me(&mut s, Op::Wait { id: c, on: Some(b) });
    assert_eq!(s.row(b).unwrap().stuck_on.as_deref(), Some("甲"));
    assert_eq!(s.row(a).unwrap().why, "做完它，“乙”才能开始");
    for id in [a, b] {
        assert!(fails(&mut s, Op::Wait { id, on: Some(c) }).contains("不能互相等"));
    }
    assert!(fails(&mut s, Op::Wait { id: a, on: Some(a) }).contains("不能互相等"));
    assert_eq!(me(&mut s, Op::Check { id: a }).message, "做完了，“乙”可以开始了");
    assert_eq!(s.row(b).unwrap().stuck_on, None);
    assert_eq!(me(&mut s, Op::Check { id: a }).message, "重新打开了");
    assert_eq!(s.row(b).unwrap().stuck_on.as_deref(), Some("甲"));
}

#[test]
fn giving_to_people() {
    let d = Dir::new();
    let mut s = d.open();
    let a = add(&mut s, "甲");
    let b = add(&mut s, "@陈工 昨天的数");
    assert_eq!(s.snapshot().unwrap().people.len(), 1);
    me(&mut s, Op::Place { id: a, before: None, after: None, state: None });
    let give = |s: &mut Store, id, who: &[&str]| me(s, Op::Give { id, who: who.iter().map(|w| w.to_string()).collect() });
    assert_eq!(give(&mut s, a, &["@周工", "周工", " "]).message, "在周工手里");
    let t = s.row(a).unwrap();
    assert_eq!((t.who, t.pinned), (vec!["周工".to_string()], false));
    assert_eq!(give(&mut s, a, &["周工", "陈工", "小李"]).message, "在周工等 3 人手里");
    me(&mut s, Op::Due { id: b, due: Some("2026-12-20".into()) });
    assert_eq!(s.row(b).unwrap().why, "该给了，问问陈工");
    assert_eq!(me(&mut s, Op::Check { id: b }).message, "陈工给了");
    assert_eq!(give(&mut s, a, &[]).message, "自己做");
}

#[test]
fn many_programs_at_once() {
    let d = Dir::new();
    let threads: Vec<_> = (0..20)
        .map(|i| {
            let dir = d.0.clone();
            std::thread::spawn(move || add(&mut Store::open(dir).unwrap(), &format!("第 {i} 件")))
        })
        .collect();
    let mut ids: Vec<i64> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    ids.sort();
    let s = d.open();
    assert_eq!(ids, (1..=20).collect::<Vec<_>>());
    assert_eq!(open(&s), ids);
}

#[test]
fn sees_other_programs_changes() {
    let d = Dir::new();
    let (mut mine, mut other) = (d.open(), d.open());
    let v = mine.outside_changes().unwrap();
    add(&mut mine, "我记的");
    assert_eq!(mine.outside_changes().unwrap(), v);
    add(&mut other, "Agent 记的");
    assert_ne!(mine.outside_changes().unwrap(), v);
    assert_eq!(open(&mine).len(), 2);
}

#[test]
fn images() {
    let d = Dir::new();
    let s = d.open();
    let png = [&[0x89, b'P', b'N', b'G'][..], &[0; 20]].concat();
    let one = s.save_image(&png).unwrap();
    assert_ne!(one, s.save_image(&png).unwrap());
    assert_eq!(s.read_image(one.strip_prefix("uploads/").unwrap()).unwrap(), (png, "image/png"));
    assert!(matches!(s.save_image(b"<svg onload=alert(1)>"), Err(Error::BadImage)));
    assert!(matches!(s.save_image(&[&[0xff, 0xd8, 0xff][..], &vec![0; 10 * 1024 * 1024]].concat()), Err(Error::BadImage)));
    for bad in ["../plane.db", "..%2f.png", "a/b.png", "plane.db", ""] {
        assert!(s.read_image(bad).is_err(), "{bad}");
    }
}

#[test]
fn backup_and_versions() {
    let d = Dir::new();
    let mut s = d.open();
    add(&mut s, "甲");
    s.save_image(b"GIF89a").unwrap();
    let to = Dir::new();
    s.backup(&to.0).unwrap();
    assert!(s.backup(&to.0).is_err());
    assert_eq!(open(&to.open()).len(), 1);
    assert_eq!(std::fs::read_dir(to.0.join("uploads")).unwrap().count(), 1);

    rusqlite::Connection::open(d.0.join("plane.db")).unwrap().pragma_update(None, "user_version", 99).unwrap();
    assert!(matches!(Store::open(&d.0), Err(Error::Newer)));
}

#[test]
fn opens_and_upgrades_old_databases() {
    let d = Dir::new();
    std::fs::create_dir_all(&d.0).unwrap();
    let raw = || rusqlite::Connection::open(d.0.join("plane.db")).unwrap();
    raw().execute_batch(include_str!("v1.sql")).unwrap();
    raw().execute_batch("PRAGMA journal_mode = WAL").unwrap(); // 用过的清单都是 WAL
    // 两个程序同时来升级，也只升一次
    let dir = d.0.clone();
    let other = std::thread::spawn(move || Store::open(dir).map(drop));
    let mut s = d.open();
    other.join().unwrap().unwrap();
    assert_eq!(open(&s), [3, 2]);

    // 升级前删掉的，升级后照样能撤销，步骤和过程也回来
    undo(&mut s).unwrap();
    let t = s.detail(1).unwrap();
    assert_eq!((t.row.title.as_str(), t.log.len()), ("买灯泡", 1));
    assert_eq!(s.row(3).unwrap().waits_for, Some(1));
    // 以前的步骤和项目还是原来的先后，新加的接在后面
    me(&mut s, Op::StepAdd { id: 1, text: "装上".into() });
    project(&mut s, "爸妈家", &[]);
    let steps: Vec<String> = s.detail(1).unwrap().steps.into_iter().map(|x| x.text).collect();
    assert_eq!(steps, ["量尺寸", "下单", "装上"]);
    let names: Vec<String> = s.snapshot().unwrap().projects.into_iter().map(|p| p.name).collect();
    assert_eq!(names, ["家里", "公司", "爸妈家"]);

    // 升级来的和新建的，每张表都一样
    let shape = |db: rusqlite::Connection| -> Vec<String> {
        let mut q = db.prepare("SELECT m.name || '.' || c.name || ' ' || c.type || ' ' || c.\"notnull\" || ' ' || ifnull(c.dflt_value, '') FROM sqlite_master m, pragma_table_info(m.name) c WHERE m.type = 'table' ORDER BY m.name, c.cid").unwrap();
        let rows = q.query_map([], |r| r.get(0)).unwrap();
        rows.map(|r| r.unwrap()).collect()
    };
    let new = Dir::new();
    new.open();
    assert_eq!(shape(raw()), shape(rusqlite::Connection::open(new.0.join("plane.db")).unwrap()));
}

#[test]
fn a_failed_upgrade_changes_nothing() {
    let d = Dir::new();
    std::fs::create_dir_all(&d.0).unwrap();
    let raw = rusqlite::Connection::open(d.0.join("plane.db")).unwrap();
    raw.execute_batch(include_str!("v1.sql")).unwrap();
    // 升级到一半会出错：第二条要加的列已经有了
    raw.execute_batch("ALTER TABLE steps ADD COLUMN created_at TEXT").unwrap();
    assert!(Store::open(&d.0).is_err());
    let version: i64 = raw.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    let half: i64 = raw.query_row("SELECT count(*) FROM pragma_table_info('projects') WHERE name = 'created_at'", [], |r| r.get(0)).unwrap();
    assert_eq!((version, half), (1, 0));
}
