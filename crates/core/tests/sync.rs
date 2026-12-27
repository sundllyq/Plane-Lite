//! 几台 Mac 同步的规则。信箱是假的，不联网。
use plane_core::{Archive, Error, Line, Merged, Op, Placed, Reply, State, Stop, Store};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 一台 Mac：自己的数据目录和清单
struct Mac {
    s: Store,
    dir: Dir,
}
impl Mac {
    fn new(minute: u32) -> Mac {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = Dir(std::env::temp_dir().join(format!("plane-sync-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst))));
        let now = format!("2026-12-23T09:{minute:02}[UTC]").parse().unwrap();
        Mac { s: Store::open(&dir.0).unwrap().at(now), dir }
    }
    #[track_caller]
    fn run(&mut self, op: Op) -> Reply {
        self.s.run(op, "").unwrap()
    }
    fn add(&mut self, text: &str) -> i64 {
        self.run(add(text)).id.unwrap()
    }
    fn undo(&mut self) -> Result<Reply, Error> {
        self.s.run(Op::Undo { id: None }, "")
    }
    fn at(&self) -> i64 {
        self.s.sync_status().unwrap().unwrap().at
    }
    fn missed(&self) -> String {
        self.s.sync_status().unwrap().unwrap().missed.join("\n")
    }
    fn titles(&self) -> Vec<String> {
        self.s.snapshot().unwrap().open.into_iter().map(|t| t.title).collect()
    }
    fn raw(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.dir.0.join("plane.db")).unwrap()
    }
}

fn add(text: &str) -> Op {
    Op::Add { text: text.into(), mute: vec![], view: String::new(), project: None, due: None }
}
fn note(id: i64, text: &str) -> Op {
    Op::Note { id, text: text.into() }
}
fn title(id: i64, text: &str) -> Op {
    Op::Title { id, text: text.into() }
}

/// 假的飞书表格：只管按先后编号
#[derive(Default)]
struct Mailbox(Vec<Line>);
impl Mailbox {
    fn put(&mut self, lines: Vec<Line>) {
        for mut line in lines {
            line.seq = self.0.len() as i64 + 1;
            self.0.push(line);
        }
    }
    fn send(&mut self, mac: &mut Mac) {
        self.put(mac.s.outgoing().unwrap());
    }
    #[track_caller]
    fn fetch(&self, mac: &mut Mac) {
        assert_eq!(mac.s.merge(&self.0).unwrap().stop, None);
    }
    #[track_caller]
    fn sync(&mut self, mac: &mut Mac) {
        self.send(mac);
        self.fetch(mac);
    }
    /// 别的 Mac 传上去的存档。取回来时可能带着更早的一份
    fn archive(&self, mac: &mut Mac) -> Archive {
        let mut lines = mac.s.archive_lines().unwrap();
        lines.insert(0, Line { body: "{}".into(), ..lines[0].clone() });
        for (i, line) in lines.iter_mut().enumerate() {
            line.seq = i as i64 + 1;
        }
        Archive::newest(&lines).unwrap()
    }
    fn join(&mut self, mac: &mut Mac, archive: Option<&Archive>) -> Vec<(i64, i64)> {
        let uid = format!("join-{}", self.0.len());
        self.put(vec![mac.s.join_line(&uid, "测试").unwrap()]);
        mac.s.join(&uid, archive, &self.0).unwrap().renumbered
    }
    /// 都传完、都取完，再看是不是一字不差
    #[track_caller]
    fn settle(&mut self, macs: &mut [&mut Mac]) {
        for _ in 0..3 {
            for mac in macs.iter_mut() {
                self.sync(mac);
            }
        }
        let mut all = vec![];
        for mac in macs.iter_mut() {
            let mut seen = mac.s.snapshot().unwrap();
            seen.sorted.clear(); // “刚刚”是按各自的钟说的
            seen.sync = Default::default(); // 没合上的只留在一台上
            all.push((mac.s.archive().unwrap(), serde_json::to_string(&seen).unwrap()));
        }
        for (archive, seen) in &all[1..] {
            assert_eq!(*archive, all[0].0);
            assert_eq!(*seen, all[0].1);
        }
        for mac in macs {
            assert_eq!(mac.s.sync_status().unwrap().unwrap().waiting, 0);
        }
    }
}

/// 两台已经加入的 Mac，都有 #1 甲、#2 乙
fn pair() -> (Mailbox, Mac, Mac) {
    let (mut m, mut a, mut b) = (Mailbox::default(), Mac::new(0), Mac::new(1));
    a.add("甲");
    a.add("乙");
    m.join(&mut a, None);
    let archive = m.archive(&mut a);
    m.join(&mut b, Some(&archive));
    m.settle(&mut [&mut a, &mut b]);
    (m, a, b)
}

#[test]
fn both_ways() {
    let (mut m, mut a, mut b) = pair();
    assert_eq!(b.titles(), ["甲", "乙"]);
    // 各记各的，编号不会撞，记下的那一刻就定了
    let (x, y) = (a.add("明天丙"), b.add("丁"));
    assert_ne!(x, y);
    b.run(Op::Log { id: 1, text: "里面有 <at user_id=x>、\"引号\"\n换行 👍".into() });
    b.s.run(Op::Order { order: vec![Placed { id: 2, reason: "先做".into() }] }, "Claude").unwrap();
    m.settle(&mut [&mut a, &mut b]);
    assert_eq!((a.s.row(x).unwrap().title, a.s.row(y).unwrap().title), ("丙".into(), "丁".into()));
    assert_eq!(a.s.detail(1).unwrap().log[0].body, "里面有 <at user_id=x>、\"引号\"\n换行 👍");
    assert!(m.0.iter().all(|l| !l.body.contains('<')), "飞书会改写 <at>");
    assert_eq!(a.s.snapshot().unwrap().sorted, "Claude 刚刚排过先后", "那台的钟快一分钟");
    assert_eq!(a.s.row(2).unwrap().why, "先做");
}

#[test]
fn automatic_ones_know_when_to_run() {
    let (mut m, mut a, _b) = pair();
    let later = |a: &mut Mac, clock: &str| a.s = Store::open(&a.dir.0).unwrap().at(format!("2026-12-{clock}[UTC]").parse().unwrap());
    let note = |a: &Mac| a.s.sync_note().unwrap();
    later(&mut a, "23T09:10");
    m.sync(&mut a);
    assert!(!a.s.sync_due().unwrap(), "刚同步过");
    a.add("新的");
    assert!(a.s.sync_due().unwrap(), "有新改动");
    assert!(!a.s.fetch_due().unwrap(), "刚取过，有没传的也不用再取");
    a.s.fetched().unwrap();
    assert!(a.s.sync_due().unwrap(), "只取没传，还是要传的");
    let lines = a.s.outgoing().unwrap();
    assert!(!a.s.sync_due().unwrap(), "传过一次了，没成也先歇一会儿");
    later(&mut a, "23T09:11");
    assert!(a.s.sync_due().unwrap());
    later(&mut a, "23T08:00");
    assert!(a.s.sync_due().unwrap(), "时间往回调过");

    // 断网：有没传的才轻轻说一句；一直没好，才要本人看看
    later(&mut a, "23T09:12");
    a.s.sync_ended("连不上飞书", false).unwrap();
    assert_eq!((note(&a).words.as_str(), note(&a).act), ("连不上飞书，1 次改动等着传", false));
    m.put(lines);
    m.fetch(&mut a);
    assert_eq!((note(&a).words.as_str(), note(&a).act), ("", false));
    later(&mut a, "24T09:11");
    a.s.sync_ended("飞书没有答应", false).unwrap();
    assert!(!note(&a).act);
    later(&mut a, "24T09:13");
    assert_eq!((note(&a).words.as_str(), note(&a).act), ("飞书没有答应", true));

    // 要本人处理的，马上就说
    a.s.sync_ended("", false).unwrap();
    assert_eq!(note(&a).words, "");
    a.s.sync_ended("要更新", true).unwrap();
    assert_eq!((note(&a).words.as_str(), a.s.snapshot().unwrap().sync.act), ("要更新", true));
    // 没打开同步的，什么都没有
    assert_eq!(Mac::new(5).s.snapshot().unwrap().sync.words, "");
}

#[test]
fn nothing_changes_when_sync_is_off() {
    let mut a = Mac::new(0);
    a.add("甲");
    assert!(a.s.sync_status().unwrap().is_none());
    assert!(a.s.outgoing().unwrap().is_empty());
    assert!(matches!(a.s.merge(&[]), Err(Error::Sync(_))));
    let n: i64 = a.raw().query_row("SELECT count(*) FROM outbox", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
}

#[test]
fn different_cells_both_stay_and_the_later_one_wins() {
    let (mut m, mut a, mut b) = pair();
    a.run(title(1, "甲甲"));
    a.run(Op::Due { id: 2, due: Some("2026-12-30".into()) });
    b.run(Op::State { id: 1, state: State::Doing });
    b.run(Op::Due { id: 2, due: Some("2026-12-31".into()) });
    m.send(&mut b);
    m.settle(&mut [&mut a, &mut b]);
    let (one, two) = (b.s.row(1).unwrap(), b.s.row(2).unwrap());
    assert_eq!((one.title.as_str(), one.state), ("甲甲", State::Doing));
    assert_eq!(two.due.as_deref(), Some("2026-12-30"), "后传的为准");
    // 一台做完，另一台改成在做：完成时间不留着
    a.run(Op::Check { id: 2 });
    b.run(Op::State { id: 2, state: State::Doing });
    m.send(&mut a);
    m.settle(&mut [&mut a, &mut b]);
    let done_at: Option<String> = a.raw().query_row("SELECT done_at FROM items WHERE id = 2", [], |r| r.get(0)).unwrap();
    assert_eq!((a.s.row(2).unwrap().state, done_at), (State::Doing, None));
}

#[test]
fn a_covered_note_goes_to_the_log() {
    let (mut m, mut a, mut b) = pair();
    a.run(note(1, "这台写的"));
    b.run(note(1, "那台写的"));
    b.run(note(1, "那台又改了一次"));
    m.send(&mut a);
    m.settle(&mut [&mut a, &mut b]);
    for mac in [&a, &b] {
        let t = mac.s.detail(1).unwrap();
        assert_eq!(t.note, "那台又改了一次");
        assert_eq!(t.log.len(), 1);
        assert!(t.log[0].body.ends_with("\n\n这台写的"));
    }
    // 看过对方的再改，就不算同时改
    a.run(note(1, "看过以后改的"));
    m.settle(&mut [&mut a, &mut b]);
    assert_eq!(b.s.detail(1).unwrap().log.len(), 1);
}

#[test]
fn deleting_wins_but_the_words_are_kept() {
    let (mut m, mut a, mut b) = pair();
    // 先删，后改：改的那台留着没合上的内容
    a.run(Op::Remove { id: 1 });
    b.run(note(1, "写了半天的备注"));
    b.run(Op::Log { id: 1, text: "重要结论".into() });
    b.run(Op::Wait { id: 2, on: Some(1) });
    b.run(Op::Place { id: 1, before: None, after: Some(2), state: None });
    m.send(&mut a);
    m.settle(&mut [&mut a, &mut b]);
    assert!(matches!(a.s.row(1), Err(Error::NoItem(1))));
    assert_eq!(b.s.row(2).unwrap().waits_for, None);
    assert_eq!(b.missed(), "#1 已经在别的 Mac 上删掉了，没改成：备注改成“写了半天的备注”\n#1 已经在别的 Mac 上删掉了，没加上的过程：重要结论");
    assert_eq!(a.missed(), "");

    // 先改，后删：删的那台没见过这些内容，由它留着，撤销就能找回来
    b.run(Op::StepAdd { id: 2, text: "没见过的步骤".into() });
    a.run(Op::Remove { id: 2 });
    m.send(&mut b);
    m.settle(&mut [&mut a, &mut b]);
    assert_eq!((b.s.forget_missed().unwrap(), b.missed()), (2, String::new()));
    assert_eq!(a.missed(), "删掉的 #2“乙”，别的 Mac 刚改过，删的时候还没看到。步骤：没见过的步骤");
    a.undo().unwrap();
    m.settle(&mut [&mut a, &mut b]);
    assert_eq!(b.s.detail(2).unwrap().steps[0].text, "没见过的步骤");
}

#[test]
fn projects_with_the_same_name_become_one() {
    let (mut m, mut a, mut b) = pair();
    let pa = a.run(Op::ProjectNew { id: 1, name: "家里".into() }).id.unwrap();
    let pb = b.run(Op::ProjectNew { id: 2, name: "家里".into() }).id.unwrap();
    m.send(&mut a);
    m.send(&mut b);
    // 还没看到对方的，接着用自己那个编号
    b.run(Op::Project { id: 1, project: Some(pb) });
    b.run(Op::Keywords { id: pb, keywords: vec!["灯".into()] });
    m.settle(&mut [&mut a, &mut b]);
    let seen = b.s.snapshot().unwrap();
    assert_eq!((seen.projects.len(), seen.projects[0].id, seen.projects[0].keywords.clone()), (1, pa, vec!["灯".to_string()]));
    assert_eq!((b.s.row(1).unwrap().project_id, b.s.row(2).unwrap().project_id), (Some(pa), Some(pa)));

    // 改名撞上了就不改
    let q = b.run(Op::AddProject { name: "公司".into() }).id.unwrap();
    m.settle(&mut [&mut a, &mut b]);
    a.run(Op::RenameProject { id: pa, name: "办公室".into() });
    b.run(Op::RenameProject { id: q, name: "办公室".into() });
    m.send(&mut a);
    m.settle(&mut [&mut a, &mut b]);
    let mut names: Vec<String> = a.s.snapshot().unwrap().projects.into_iter().map(|p| p.name).collect();
    names.sort();
    assert_eq!(names, ["公司", "办公室"]);
    assert_eq!(b.missed(), "已经有“办公室”这个项目了，改名没合上");
}

#[test]
fn undoing_a_merged_project_keeps_the_first_one() {
    let (mut m, mut a, mut b) = pair();
    let pa = a.run(Op::ProjectNew { id: 1, name: "家里".into() }).id.unwrap();
    b.run(Op::ProjectNew { id: 2, name: "家里".into() });
    b.undo().unwrap();
    m.send(&mut a);
    m.settle(&mut [&mut a, &mut b]);
    assert_eq!((b.s.row(1).unwrap().project_id, b.s.row(2).unwrap().project_id), (Some(pa), None));
}

#[test]
fn dropping_a_project_does_not_undo_a_later_choice() {
    let (mut m, mut a, mut b) = pair();
    let old = a.run(Op::ProjectNew { id: 1, name: "旧的".into() }).id.unwrap();
    let new = a.run(Op::AddProject { name: "新的".into() }).id.unwrap();
    m.settle(&mut [&mut a, &mut b]);
    b.run(Op::Project { id: 1, project: Some(new) });
    b.run(Op::Project { id: 2, project: Some(old) });
    a.run(Op::DropProject { id: old });
    m.send(&mut b);
    m.settle(&mut [&mut a, &mut b]);
    assert_eq!((a.s.row(1).unwrap().project_id, a.s.row(2).unwrap().project_id), (Some(new), None));
}

#[test]
fn never_waits_in_a_circle() {
    let (mut m, mut a, mut b) = pair();
    a.run(Op::Wait { id: 1, on: Some(2) });
    b.run(Op::Wait { id: 2, on: Some(1) });
    m.send(&mut a);
    m.settle(&mut [&mut a, &mut b]);
    assert_eq!((b.s.row(1).unwrap().waits_for, b.s.row(2).unwrap().waits_for), (Some(2), None));
    assert_eq!(b.missed(), "#2 等 #1 会绕成一圈，没标上");
}

#[test]
fn undo_after_a_merge() {
    let (mut m, mut a, mut b) = pair();
    // 别的 Mac 的改动撤不了
    b.run(title(1, "那台改的"));
    m.settle(&mut [&mut a, &mut b]);
    a.undo().unwrap(); // 撤的是自己记下的“乙”
    assert!(matches!(a.s.row(2), Err(Error::NoItem(2))));
    m.settle(&mut [&mut a, &mut b]);
    assert!(matches!(b.s.row(2), Err(Error::NoItem(2))));

    // 还没传的，合进别人的以后再撤，退回到别人改的样子
    a.run(title(1, "这台改的"));
    b.run(title(1, "那台又改"));
    m.send(&mut b);
    m.fetch(&mut a);
    assert_eq!(a.s.row(1).unwrap().title, "这台改的");
    a.undo().unwrap();
    assert_eq!(a.s.row(1).unwrap().title, "那台又改");
    m.settle(&mut [&mut a, &mut b]);
    assert_eq!(b.s.row(1).unwrap().title, "那台又改");

    // 同一处后来被别的 Mac 改过，就不撤
    a.run(title(1, "这台"));
    m.settle(&mut [&mut a, &mut b]);
    b.run(title(1, "那台"));
    m.settle(&mut [&mut a, &mut b]);
    assert!(matches!(a.undo(), Err(Error::ChangedSince(_))));
}

#[test]
fn resent_missing_and_newer_lines() {
    let (mut m, mut a, mut b) = pair();
    a.add("丙");
    m.send(&mut a);
    m.send(&mut a); // 没收到回信，又传了一遍
    m.settle(&mut [&mut a, &mut b]);
    assert_eq!(b.titles(), ["甲", "乙", "丙"]);

    // 中间缺了号：前面的合好，停在缺的地方，补上再接着
    let from = b.at();
    for text in ["丁", "戊", "己"] {
        a.add(text);
    }
    m.send(&mut a);
    let mut some = m.0.clone();
    some.remove(from as usize + 1);
    assert_eq!(b.s.merge(&some).unwrap(), Merged { applied: 1, stop: Some(Stop::Missing { from: from + 2, to: from + 2 }) });
    assert_eq!(b.titles(), ["甲", "乙", "丙", "丁"]);
    m.fetch(&mut b);

    // 更新的写法：停下，本机照常能记，待传的留着
    let mut newer = m.0.clone();
    newer.push(Line { seq: m.0.len() as i64 + 1, format: 99, ..m.0[0].clone() });
    b.add("庚");
    assert_eq!(b.s.merge(&newer).unwrap().stop, Some(Stop::Newer));
    assert_eq!(b.s.outgoing().unwrap().len(), 1);
    m.settle(&mut [&mut a, &mut b]);
}

#[test]
fn long_changes_are_split() {
    let (mut m, mut a, mut b) = pair();
    let long = "长<👍\"\\".repeat(30_000);
    a.run(note(1, &long));
    a.add("后面的");
    m.send(&mut a);
    let parts = m.0.last().map(|_| m.0[m.0.len() - 2].parts).unwrap();
    assert!(parts > 2 && m.0.iter().all(|l| serde_json::to_string(&l.body).unwrap().encode_utf16().count() < 99_000));
    // 几段没到齐，就停在它前面
    let at = b.at();
    let some = &m.0[..m.0.len() - 2];
    assert_eq!(b.s.merge(some).unwrap(), Merged { applied: 0, stop: Some(Stop::Partial) });
    assert_eq!(b.at(), at);
    m.settle(&mut [&mut a, &mut b]);
    assert_eq!(b.s.detail(1).unwrap().note, long);
}

#[test]
fn hand_made_lines_are_skipped() {
    let (mut m, mut a, mut b) = pair();
    let line = |uid: &str, body: &str| Line {
        seq: 0,
        uid: uid.into(),
        part: 1,
        parts: 1,
        format: 1,
        author: String::new(),
        summary: String::new(),
        created_at: String::new(),
        body: body.into(),
    };
    m.put(vec![
        line("", ""),
        line("8-1", r#"[{"t":"items","id":1,"set":{"title":"没加入过的 Mac"}}]"#),
        Line { part: 2, parts: 3, ..line("1-90", "[]") },
    ]);
    m.settle(&mut [&mut a, &mut b]);
    assert_eq!(b.titles(), ["甲", "乙"]);

    // 内容不合规矩的地方跳过，不认识的表和列不写，别的照样合
    let bad = r#"[{"t":"items","id":1,"set":{"title":" "}},{"t":"items","id":1,"set":{"rank":[1],"nope":2,"note":"好的"}},
        {"t":"undo_log","id":1,"del":true},{"t":"items","id":"1; DROP TABLE items","del":true},{"t":"meta","id":"别的","new":{"value":"x"}}, 5]"#;
    let mac = b.s.sync_status().unwrap().unwrap().machine;
    m.put(vec![line(&format!("{mac}-500"), bad)]);
    m.fetch(&mut a);
    let t = a.s.detail(1).unwrap();
    assert_eq!((t.row.title.as_str(), t.note.as_str()), ("甲", "好的"));
    assert!(a.undo().is_ok(), "撤销记录还在");
    // 自己不记得传过的，说明这份数据被拷过
    assert_eq!(b.s.merge(&m.0).unwrap().stop, Some(Stop::Twin));
    assert_eq!(b.titles(), ["甲", "乙"]);
}

#[test]
fn a_copied_database_is_noticed() {
    let (mut m, mut a, mut b) = pair();
    let twin = Mac::new(2);
    let to = twin.dir.0.join("copy");
    b.s.backup(&to).unwrap();
    let mut c = Mac { s: Store::open(&to).unwrap().at("2026-12-23T09:02[UTC]".parse().unwrap()), dir: twin.dir };
    b.add("原来那台");
    c.add("拷出来那台");
    m.send(&mut b);
    m.send(&mut c);
    m.fetch(&mut b);
    m.fetch(&mut a);
    assert_eq!(c.s.merge(&m.0).unwrap().stop, Some(Stop::Twin));
    assert_eq!(c.s.outgoing().unwrap().len(), 1, "没传成的还留着");
    m.settle(&mut [&mut a, &mut b]);

    // 重新加入：没传成的换上新编号带过去，先后和内容都在
    let x = c.add("又记一件");
    c.run(Op::StepAdd { id: x, text: "一步".into() });
    c.run(Op::Wait { id: x, on: Some(1) });
    c.run(note(2, "备注"));
    let p = c.run(Op::ProjectNew { id: x, name: "拷来的项目".into() }).id.unwrap();
    c.run(Op::Remove { id: 1 });
    c.undo().unwrap();
    let archive = m.archive(&mut a);
    let renumbered = m.join(&mut c, Some(&archive));
    assert_eq!(renumbered.len(), 2, "原来就有的 #1 编号照旧");
    m.settle(&mut [&mut a, &mut b, &mut c]);
    let new = renumbered.iter().find(|(old, _)| *old == x).unwrap().1;
    let t = a.s.detail(new).unwrap();
    assert_eq!((t.row.title.as_str(), t.row.waits_for, t.steps.len()), ("又记一件", Some(1), 1));
    assert!(t.row.project_id.is_some_and(|id| id != p));
    assert_eq!(a.s.detail(2).unwrap().note, "备注");
    for title in ["原来那台", "拷出来那台"] {
        assert_eq!(a.titles().iter().filter(|t| *t == title).count(), 1, "{title}");
    }
    c.add("以后照常");
    m.settle(&mut [&mut a, &mut b, &mut c]);
}

#[test]
fn numbers_run_out_offline() {
    let (mut m, mut a, mut b) = pair();
    let me = b.s.sync_status().unwrap().unwrap().machine;
    let ids: Vec<i64> = (0..60).map(|i| b.add(&format!("第 {i} 件"))).collect();
    assert!(ids[..50].iter().all(|id| *id < 1000));
    assert_eq!(ids[50], me * 1_000_000 + 1);
    // 领一段编号只传一次，领到以后接着用小的
    assert_eq!(b.s.outgoing().unwrap().len(), 61);
    assert_eq!(b.s.outgoing().unwrap().len(), 61);
    m.settle(&mut [&mut a, &mut b]);
    let (x, y) = (b.add("接着记"), a.add("那台也记"));
    assert!(x < 1000 && !ids.contains(&x) && x != y);
    m.settle(&mut [&mut a, &mut b]);
    assert_eq!(a.titles().len(), 64);
}

#[test]
fn joining_with_a_list_of_its_own() {
    let (mut m, mut a, mut b) = pair();
    let mut c = Mac::new(2);
    let home = a.run(Op::ProjectNew { id: 1, name: "家里".into() }).id.unwrap();
    m.settle(&mut [&mut a, &mut b]);
    let [x, y] = ["自己的一", "@陈工 自己的二"].map(|t| c.add(t));
    c.run(Op::ProjectNew { id: x, name: "家里".into() });
    c.run(Op::Wait { id: x, on: Some(y) });
    c.run(Op::StepAdd { id: x, text: "一步".into() });
    c.run(Op::Log { id: y, text: "结论".into() });
    let archive = m.archive(&mut a);
    let renumbered = m.join(&mut c, Some(&archive));
    let new = |old: i64| renumbered.iter().find(|(o, _)| *o == old).unwrap().1;
    assert!(new(x) > 2 && new(y) > 2);
    m.settle(&mut [&mut a, &mut b, &mut c]);
    assert_eq!(b.s.snapshot().unwrap().open.len(), 4);
    let t = b.s.detail(new(x)).unwrap();
    assert_eq!((t.row.project_id, t.row.waits_for, t.steps.len()), (Some(home), Some(new(y)), 1));
    assert_eq!(b.s.detail(new(y)).unwrap().log[0].body, "结论");
    // 加入前的样子留了一份
    let kept = std::fs::read_dir(c.dir.0.join("backups")).unwrap().next().unwrap().unwrap().path();
    assert_eq!(Store::open(kept).unwrap().snapshot().unwrap().open.len(), 2);
    // 加入以后，两边都能撤自己的
    c.run(title(new(x), "改了"));
    c.undo().unwrap();
    m.settle(&mut [&mut a, &mut b, &mut c]);
}

#[test]
fn a_failed_join_changes_nothing() {
    let (m, mut a, _) = pair();
    let mut c = Mac::new(2);
    c.add("自己的");
    let archive = m.archive(&mut a);
    assert!(c.s.join("没写过这行", Some(&archive), &m.0).is_err());
    // 存档只到一半，或者内容被改过，就不用它
    let mut lines = a.s.archive_lines().unwrap();
    lines[0].body.pop();
    assert!(Archive::newest(&lines).is_none());
    assert_eq!((c.titles(), c.s.sync_status().unwrap().is_none()), (vec!["自己的".to_string()], true));
}

// ---------------------------------------------------------------- 随机

/// 固定种子的随机数，失败了能照着重来
struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
    fn pick<T: Copy>(&mut self, from: &[T]) -> Option<T> {
        (!from.is_empty()).then(|| from[self.roll(from.len())])
    }
}

fn any_op(d: &mut Dice, mac: &Mac, n: usize) -> Option<Op> {
    let seen = mac.s.snapshot().unwrap();
    let ids: Vec<i64> = seen.open.iter().chain(&seen.done).map(|t| t.id).collect();
    let projects: Vec<i64> = seen.projects.iter().map(|p| p.id).collect();
    let name = ["家里", "公司", "爸妈家"][d.roll(3)].to_string();
    let what = d.roll(24);
    if what < 4 {
        return Some(add(["写周报", "@陈工 给样例", "明天寄快递", "@周工 @陈工 对数"][what]).tagged(n));
    }
    if what == 4 {
        return Some(Op::Resort);
    }
    if what == 5 {
        return Some(Op::AddProject { name });
    }
    if let (6..=8, Some(id)) = (what, d.pick(&projects)) {
        return Some(match what {
            6 => Op::RenameProject { id, name },
            7 => Op::DropProject { id },
            _ => Op::Keywords { id, keywords: vec![format!("词{n}")] },
        });
    }
    let (id, other) = (d.pick(&ids)?, d.pick(&ids)?);
    let steps: Vec<i64> = mac.s.detail(id).unwrap().steps.iter().map(|s| s.id).collect();
    Some(match what {
        6 | 9 => Op::Check { id },
        7 | 10 => Op::State { id, state: [State::Todo, State::Doing, State::Done][d.roll(3)] },
        8 | 11 => title(id, &format!("标题{n}")),
        12 | 13 => note(id, &format!("备注{n}")),
        14 => Op::Due { id, due: [None, Some("2026-12-25".to_string()), Some("2026-12-28".into())][d.roll(3)].clone() },
        15 => Op::Project { id, project: d.pick(&projects) },
        16 => Op::ProjectNew { id, name },
        17 => Op::Give { id, who: [vec![], vec!["陈工".to_string()], vec![format!("新人{}", n % 5)]][d.roll(3)].clone() },
        18 => Op::Wait { id, on: Some(other).filter(|_| d.roll(4) > 0) },
        19 => Op::Remove { id },
        20 => Op::StepAdd { id, text: format!("步骤{n}") },
        21 => match d.pick(&steps)? {
            step if d.roll(3) == 0 => Op::StepRemove { step },
            step => Op::StepFlip { step },
        },
        22 => Op::Log { id, text: format!("过程{n}") },
        _ => Op::Place { id, before: Some(other).filter(|o| *o != id), after: None, state: None },
    })
}

trait Tagged {
    fn tagged(self, n: usize) -> Op;
}
impl Tagged for Op {
    /// 每件事的标题都不一样，最后好对账
    fn tagged(mut self, n: usize) -> Op {
        if let Op::Add { text, .. } = &mut self {
            text.push_str(&format!(" 第{n}件"));
        }
        self
    }
}

fn scramble(seed: u64, rounds: usize) {
    let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let (mut m, mut a, b) = pair();
    let mut c = Mac::new(2);
    c.add("第三台原来的");
    let archive = m.archive(&mut a);
    m.join(&mut c, Some(&archive));
    let mut macs = [a, b, c];
    let mut added = HashSet::new();
    for n in 0..rounds {
        let mac = &mut macs[d.roll(3)];
        match d.roll(20) {
            // 传了，不取；下次会再传一遍
            0 | 1 => m.send(mac),
            // 传到一半断网：只有前几次改动进去了
            2 => {
                let mut lines = mac.s.outgoing().unwrap();
                lines.truncate(d.roll(lines.len() + 1));
                m.put(lines);
            }
            // 只取到一部分
            3 | 4 => {
                let to = mac.at() as usize + d.roll(m.0.len() + 1);
                assert_eq!(mac.s.merge(&m.0[..to.min(m.0.len())]).unwrap().stop, None);
            }
            5 | 6 => m.sync(mac),
            // 关掉再打开
            7 => mac.s = Store::open(&mac.dir.0).unwrap().at("2026-12-23T10:00[UTC]".parse().unwrap()),
            8 | 9 => match mac.undo() {
                Ok(_) | Err(Error::NothingToUndo | Error::ChangedSince(_)) => {}
                Err(e) => panic!("种子 {seed} 第 {n} 步撤销：{e}"),
            },
            _ => {
                let Some(op) = any_op(&mut d, mac, n) else { continue };
                let is_add = matches!(op, Op::Add { .. });
                match mac.s.run(op.clone(), ["", "Claude"][d.roll(2)]) {
                    Ok(r) if is_add => drop(added.insert(r.id.unwrap())),
                    Ok(_) | Err(Error::Circle | Error::NameTaken(_)) => {}
                    Err(e) => panic!("种子 {seed} 第 {n} 步 {op:?}：{e}"),
                }
            }
        }
    }
    let [a, b, c] = &mut macs;
    m.settle(&mut [a, b, c]);

    // 一件不少：记下的每一件都在，除非有人删过它
    let deleted = |id: i64| m.0.iter().any(|l| l.body.contains(&format!(r#""id":{id},"t":"items","was""#)) && l.body.contains(r#""del":true"#));
    let seen = macs[0].s.snapshot().unwrap();
    let there: HashSet<i64> = seen.open.iter().chain(&seen.done).map(|t| t.id).collect();
    for id in &added {
        assert!(there.contains(id) || deleted(*id), "种子 {seed}：#{id} 不见了");
    }
    // 待传的每一次都到了信箱里
    for mac in &macs {
        let me = mac.s.sync_status().unwrap().unwrap().machine;
        let sent: i64 = mac.raw().query_row("SELECT value FROM sync_state WHERE key = 'sent'", [], |r| r.get::<_, String>(0)).unwrap().parse().unwrap();
        for n in 1..=sent {
            assert!(m.0.iter().any(|l| l.uid == format!("{me}-{n}")), "种子 {seed}：{me}-{n} 没传出去");
        }
        // 没有绕成一圈的，也没有指着空处的
        let circles: i64 = mac
            .raw()
            .query_row(
                "WITH RECURSIVE w(start, at, far) AS (SELECT id, waits_for, 1 FROM items UNION ALL
                 SELECT start, waits_for, far + 1 FROM w JOIN items ON id = at WHERE far < 500) SELECT count(*) FROM w WHERE at = start",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(circles, 0);
        assert!(!mac.raw().prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap());
    }
}

#[test]
fn always_ends_up_the_same() {
    let from: u64 = std::env::var("SYNC_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let many: u64 = std::env::var("SYNC_RUNS").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    std::thread::scope(|s| {
        for k in 0..4 {
            s.spawn(move || (from..from + many).filter(|n| n % 4 == k).for_each(|seed| scramble(seed, 250)));
        }
    });
}
