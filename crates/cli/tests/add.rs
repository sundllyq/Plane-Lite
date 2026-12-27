use std::process::{Command, Output};

/// 数据目录的位置上放一个文件，这样一定写不进去
fn fails(name: &str, args: &[&str]) -> Output {
    let file = std::env::temp_dir().join(format!("pl-test-{}-{name}", std::process::id()));
    std::fs::write(&file, "").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_pl")).args(args).env("PL_DATA", &file).output().unwrap();
    std::fs::remove_file(&file).unwrap();
    out
}

#[test]
fn words_are_never_lost() {
    let cases: [(&[&str], &str); 8] = [
        (&["add", "明天 开会"], "明天 开会"),
        (&["add", "明天开会", "--project", "网关", "--due", "2026-12-31"], "明天开会"),
        (&["add", "--project", "网关", "明天开会"], "明天开会"),
        (&["add", "--due", "2026-12-31", "明天开会"], "明天开会"),
        (&["add", "--json", "明天开会"], "明天开会"),
        (&["--as", "Backtest", "add", "明天开会"], "明天开会"),
        (&["add", "明天", "开会"], "明天 开会"),
        (&["add", "明天开会", "--due"], "明天开会"),
    ];
    for (i, (args, words)) in cases.into_iter().enumerate() {
        let out = fails(&i.to_string(), args);
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(!out.status.success(), "{args:?}");
        assert!(err.lines().any(|l| l == format!("没记上的原话：{words}")), "{args:?} 打印的是：{err}");
    }
}

#[test]
fn only_add_prints_words() {
    for (i, args) in [&["log", "1", "add"][..], &["add"], &["add", "--json"]].into_iter().enumerate() {
        let err = String::from_utf8(fails(&format!("other-{i}"), args).stderr).unwrap();
        assert!(!err.contains("没记上的原话"), "{args:?} 打印的是：{err}");
    }
}
