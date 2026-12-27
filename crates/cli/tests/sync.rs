//! `pl sync` 从头到尾走一遍：两个数据目录当两台 Mac，`lark-cli` 是假的（examples/fake_lark.rs）。
use std::path::PathBuf;
use std::process::Command;

struct World(PathBuf);
impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl World {
    fn new(name: &str) -> World {
        let dir = std::env::temp_dir().join(format!("pl-sync-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        World(dir)
    }
    fn fake() -> PathBuf {
        let fake = PathBuf::from(env!("CARGO_BIN_EXE_pl")).with_file_name("examples").join("fake_lark");
        assert!(fake.is_file(), "先编译假的 lark-cli：cargo build -p pl --example fake_lark");
        fake
    }
    /// 返回成没成功，和打印出来的话
    fn try_pl(&self, mac: &str, args: &[&str], trouble: &str) -> (bool, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_pl"))
            .args(args)
            .env_remove("CLAUDECODE")
            .env("PL_DATA", self.0.join(mac))
            // 只用假的。少了这一行会连上真的飞书，在里面建出表格来
            .env("PL_LARK", World::fake())
            .env("FAKE_LARK", self.0.join("feishu.json"))
            .env("FAKE_LARK_TROUBLE", trouble)
            .output()
            .unwrap();
        (out.status.success(), String::from_utf8([out.stdout, out.stderr].concat()).unwrap().trim().to_string())
    }
    #[track_caller]
    fn pl(&self, mac: &str, args: &[&str]) -> String {
        let (ok, said) = self.try_pl(mac, args, "");
        assert!(ok, "{args:?}：{said}");
        said
    }
    #[track_caller]
    fn same(&self, macs: &[&str]) {
        for _ in 0..2 {
            macs.iter().for_each(|m| drop(self.pl(m, &["sync"])));
        }
        for mac in &macs[1..] {
            assert_eq!(self.pl(mac, &["list", "--json"]), self.pl(macs[0], &["list", "--json"]));
        }
    }
}

const URL: &str = "https://fake/base/bas1";

#[test]
fn never_falls_back_to_the_real_one() {
    let w = World::new("no-lark");
    let out = Command::new(env!("CARGO_BIN_EXE_pl"))
        .args(["sync", "setup"])
        .env("PL_DATA", w.0.join("a"))
        .env("PL_LARK", w.0.join("没有这个文件"))
        .output()
        .unwrap();
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("lark-cli 没有装好"));
}

#[test]
fn two_macs() {
    let w = World::new("two");
    w.pl("a", &["add", "甲"]);
    assert!(!w.try_pl("a", &["sync"], "").0, "还没打开");
    assert!(w.pl("a", &["sync", "setup", "--name", "一"]).ends_with(&format!("pl sync join '{URL}'")));
    assert!(w.try_pl("a", &["sync", "setup"], "").1.contains("已经打开同步了"));
    assert_eq!(w.pl("a", &["sync"]), "没有新的改动");

    w.pl("b", &["add", "乙"]);
    let said = w.pl("b", &["sync", "join", URL, "--name", "二"]);
    assert!(said.contains("现在一共 2 件没做完。这台原有的 1 件换了编号：\n#1 → #"), "{said}");
    assert_eq!(w.pl("b", &["sync", "join"]), "这台 Mac 已经加入了，不用再加");
    assert_eq!(w.pl("a", &["sync"]), "收到 1 次");

    // 很长的、带 <at> 的，来回都不变
    let long = "<at user_id=\"x\">长👍</at> \\ [链](http://a.b)".repeat(6000);
    w.pl("a", &["set", "1", "--note", &long]);
    for i in 0..230 {
        if i % 46 == 0 {
            w.pl("b", &["log", "1", &format!("过程 {i}")]);
        }
    }
    assert_eq!(w.pl("a", &["sync"]), "传了 1 次改动");
    assert_eq!(w.pl("b", &["sync"]), "传了 5 次改动，收到 1 次");
    w.same(&["a", "b"]);
    assert_eq!(w.pl("b", &["show", "1", "--json"]), w.pl("a", &["show", "1", "--json"]));
    assert!(w.pl("b", &["show", "1"]).contains(&long));
}

#[test]
fn trouble_keeps_everything() {
    let w = World::new("trouble");
    w.pl("a", &["add", "甲"]);
    // 建到一半断网，再来一次就好，不会建出两张表格
    assert!(!w.try_pl("a", &["sync", "setup"], "network").0);
    w.pl("a", &["sync", "setup"]);
    w.pl("b", &["sync", "join", URL]);

    w.pl("a", &["add", "断网时记的"]);
    let (ok, said) = w.try_pl("a", &["sync"], "network");
    assert!(!ok && said.contains("连不上飞书，1 次改动等着传"), "{said}");
    // 登录过期：换成应用身份，照样传，并且说一声
    let (ok, said) = w.try_pl("a", &["sync"], "expired");
    assert!(ok && said.starts_with("传了 1 次改动。飞书登录过期了"), "{said}");

    // 停下时照样攒着，重新打开接着传
    w.pl("b", &["sync", "off"]);
    w.pl("b", &["add", "停着时记的"]);
    assert!(w.pl("b", &["sync"]).starts_with("同步停着"));
    w.pl("b", &["sync", "on"]);
    assert_eq!(w.pl("b", &["sync"]), "传了 1 次改动，收到 1 次");
    w.same(&["a", "b"]);

    // 没合上的一直列着，看过才清
    w.pl("a", &["rm", "1"]);
    w.pl("b", &["set", "1", "--note", "写了半天"]);
    w.pl("a", &["sync"]);
    for _ in 0..2 {
        assert!(w.pl("b", &["sync"]).contains("没合上的 1 条，看过后运行 pl sync clear：\n- #1 已经在别的 Mac 上删掉了，没改成：备注改成“写了半天”"));
    }
    w.pl("b", &["sync", "clear"]);
    assert_eq!(w.pl("b", &["sync"]), "没有新的改动");
}

/// 假的飞书一共被叫了几次
fn calls(w: &World) -> i64 {
    let text = std::fs::read_to_string(w.0.join("feishu.json")).unwrap_or_default();
    text.split_once("\"calls\":").map_or(0, |(_, rest)| rest.split([',', '}']).next().unwrap().parse().unwrap())
}

/// 浮窗和主窗口到时候叫起来的那种：没事不出声，也不去连飞书
#[test]
fn automatic() {
    let w = World::new("auto");
    w.pl("a", &["add", "甲"]);
    assert!(!w.try_pl("a", &["sync", "--auto"], "").0, "还没打开");
    w.pl("a", &["sync", "setup"]);
    w.pl("b", &["sync", "join", URL]);
    w.pl("b", &["sync", "--auto"]);
    let was = calls(&w);
    assert_eq!(w.pl("b", &["sync", "--auto"]), "");
    assert_eq!(calls(&w), was, "刚同步过，不用再连");
    w.pl("b", &["add", "自动传的"]);
    assert_eq!(w.pl("b", &["sync", "--auto"]), "");
    assert!(calls(&w) > was);
    assert_eq!(w.pl("a", &["sync"]), "收到 1 次");

    // 停着时不连，也不算出错
    w.pl("a", &["sync", "off"]);
    w.pl("a", &["add", "停着时记的"]);
    let was = calls(&w);
    assert_eq!((w.pl("a", &["sync", "--auto"]), calls(&w)), (String::new(), was));
    w.pl("a", &["sync", "on"]);

    // 几个同时叫起来：排着队来，一个没传完时又记的也不会漏
    std::thread::scope(|s| {
        for i in 0..6 {
            let w = &w;
            s.spawn(move || {
                w.pl("a", &["add", &format!("同时记的 {i}")]);
                w.pl("a", &["sync", "--auto"]);
            });
        }
    });
    assert_eq!(w.pl("a", &["sync"]), "没有新的改动");
    w.pl("b", &["sync"]);
    assert_eq!(w.pl("a", &["list", "--json"]), w.pl("b", &["list", "--json"]));

    // 断网不在清单里说；要本人处理的才说，好了就不说了
    w.pl("a", &["add", "断网"]);
    assert!(!w.try_pl("a", &["sync", "--auto"], "network").0);
    assert!(!w.pl("a", &["list"]).contains("同步："));
    w.try_pl("a", &["sync"], "expired");
    assert!(w.pl("a", &["list"]).contains("同步：飞书登录过期了"));
    w.pl("a", &["sync"]);
    assert!(!w.pl("a", &["list"]).contains("同步："));
}

/// 当作上次同步是很久以前
fn long_ago(w: &World, mac: &str) {
    let sql = "UPDATE sync_state SET value = json_set(value, '$.at', '2026-01-01T00:00:00Z') WHERE key = 'tried'";
    assert!(Command::new("/usr/bin/sqlite3").arg(w.0.join(mac).join("plane.db")).arg(sql).status().unwrap().success());
}

/// 在终端看清单时，别的 Mac 刚记的也要在；取不到不能影响看
#[test]
fn list_fetches_first() {
    let w = World::new("list");
    w.pl("a", &["add", "甲"]);
    w.pl("a", &["sync", "setup"]);
    w.pl("b", &["sync", "join", URL]);
    w.pl("a", &["sync"]);
    w.pl("b", &["add", "那台刚记的"]);
    w.pl("b", &["sync"]);

    // 刚同步过，自己又改了：马上就能看，不等它传
    w.pl("a", &["add", "这台记的"]);
    let was = calls(&w);
    assert!(w.pl("a", &["list"]).contains("这台记的"));
    assert_eq!(calls(&w), was, "刚同步过，不用再等");

    // 隔了一会儿再看：只取，不传，所以只问一次
    long_ago(&w, "a");
    assert!(w.pl("a", &["list"]).contains("那台刚记的"));
    assert_eq!(calls(&w), was + 1);
    w.pl("a", &["list", "--json"]);
    assert_eq!(calls(&w), was + 1, "刚取过，不用再等");
    // 没传的还在等着传，没有因为取过就忘了
    w.pl("a", &["sync", "--auto"]);
    w.pl("b", &["sync"]);
    assert!(w.pl("b", &["list"]).contains("这台记的"));

    // 看一件事也一样
    w.pl("b", &["set", "1", "--note", "那台写的"]);
    w.pl("b", &["sync"]);
    long_ago(&w, "a");
    assert!(w.pl("a", &["show", "1"]).contains("那台写的"));

    // 断网时照样能看，也不多说
    long_ago(&w, "a");
    let (ok, said) = w.try_pl("a", &["list"], "network");
    assert!(ok && said.contains("那台刚记的") && !said.contains("同步"), "{said}");
    // 太慢就先看本机的，说一声
    long_ago(&w, "a");
    let from = std::time::Instant::now();
    let (ok, said) = w.try_pl("a", &["list"], "slow");
    assert!(ok && said.contains("那台刚记的") && said.contains("还没取完"), "{said}");
    assert!(from.elapsed().as_secs_f32() < 6.5);
}

/// 打开和加入都要好几步，在每一步断一次网，再来一次都要能接上
#[test]
fn cut_at_every_step() {
    for kind in ["cut", "lost"] {
        let mut stopped = 0;
        for step in 1..20 {
            let w = World::new(&format!("{kind}-{step}"));
            w.pl("a", &["add", "甲"]);
            w.pl("b", &["add", "乙"]);
            let (opened, _) = w.try_pl("a", &["sync", "setup"], &format!("{kind}:{step}"));
            if !opened {
                let (ok, said) = w.try_pl("a", &["sync", "setup"], "");
                assert!(ok || said.contains("已经打开同步了"), "{kind} {step}：{said}");
            }
            let (joined, first) = w.try_pl("b", &["sync", "join", URL], &format!("{kind}:{}", calls(&w) + step));
            let said = if joined { first } else { w.pl("b", &["sync", "join", URL]) };
            assert!(said.contains("换了编号：\n#1 → #"), "{kind} {step}：{said}");
            w.same(&["a", "b"]);
            assert!(w.pl("a", &["list"]).contains("我来做 2 件"), "{kind} {step}");
            stopped += i32::from(!opened) + i32::from(!joined);
            if opened && joined && step > 12 {
                break;
            }
        }
        assert!(stopped > 8, "只断了 {stopped} 次");
    }
}

/// 从备份恢复的只有清单，没有 `sync.json`
#[test]
fn restored_from_a_backup() {
    let w = World::new("restored");
    w.pl("a", &["add", "甲"]);
    w.pl("a", &["sync", "setup"]);
    w.pl("a", &["backup", w.0.join("c").to_str().unwrap()]);
    assert!(w.try_pl("c", &["sync"], "").1.contains("pl sync join 链接"));
    assert_eq!(w.pl("c", &["sync", "join", URL]), "这台 Mac 已经加入了，不用再加");
    assert_eq!(w.pl("c", &["sync"]), "没有新的改动");
}

#[test]
fn copied_and_joined_again() {
    let w = World::new("copied");
    w.pl("a", &["add", "甲"]);
    w.pl("a", &["sync", "setup"]);
    w.pl("a", &["sync"]);
    w.pl("a", &["backup", w.0.join("c").to_str().unwrap()]);
    std::fs::copy(w.0.join("a/sync.json"), w.0.join("c/sync.json")).unwrap();
    w.pl("a", &["add", "原来那台"]);
    w.pl("c", &["add", "拷来那台"]);
    w.pl("a", &["sync"]);
    let (ok, said) = w.try_pl("c", &["sync"], "");
    assert!(!ok && said.contains("重新加入：pl sync join"), "{said}");
    let said = w.pl("c", &["sync", "join"]);
    assert!(said.contains("这台没传成的 1 件换了编号"), "{said}");
    w.same(&["a", "c"]);
    assert!(w.pl("a", &["list"]).contains("我来做 3 件"));
}

#[test]
fn many_syncs_at_once() {
    let w = World::new("many");
    w.pl("a", &["sync", "setup"]);
    w.pl("b", &["sync", "join", URL]);
    std::thread::scope(|s| {
        for mac in ["a", "b"] {
            for i in 0..4 {
                let w = &w;
                s.spawn(move || {
                    w.pl(mac, &["add", &format!("{mac} 记的第 {i} 件")]);
                    w.pl(mac, &["sync"]);
                });
            }
        }
    });
    w.same(&["a", "b"]);
    assert!(w.pl("a", &["list"]).contains("我来做 8 件"));
}
