//! 什么时候自动同步。真正联网的是 `pl sync --auto`，用完就退；这里只管到时候把它叫起来。
//! 浮窗和主窗口都用这一份。两边同时叫也不要紧：`pl` 会排队，没事做就马上退出。
use crate::Store;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

struct Pace {
    /// 改完等一会儿，连着改几次就并成一次
    calm: Duration,
    /// 一直在改，也不能一直等
    most: Duration,
    /// 放着不动时，隔多久取一次
    every: Duration,
}

const PACE: Pace = Pace { calm: Duration::from_secs(2), most: Duration::from_secs(10), every: Duration::from_secs(600) };

enum Why {
    Changed,
    Looked,
}

pub struct Auto(Sender<Why>);

impl Auto {
    /// 在后台线程里等着。没打开同步时只看一眼文件在不在，什么也不启动
    pub fn start() -> Auto {
        let (tell, told) = channel();
        let changed = tell.clone();
        crate::notify::listen(move || drop(changed.send(Why::Changed)));
        std::thread::spawn(move || {
            let (dir, pl) = (Store::default_dir(), find_pl(&std::env::current_exe().unwrap_or_default()));
            turns(told, PACE, || {
                if dir.join("sync.json").exists() {
                    let quiet = Stdio::null;
                    let _ = Command::new(&pl).args(["sync", "--auto"]).stdin(quiet()).stdout(quiet()).stderr(quiet()).status();
                }
            })
        });
        Auto(tell)
    }

    /// 打开或切回窗口、叫出浮窗时说一声
    pub fn look(&self) {
        let _ = self.0.send(Why::Looked);
    }
}

fn turns(told: Receiver<Why>, pace: Pace, mut run: impl FnMut()) {
    let mut due = Instant::now();
    // 这一轮里第一次改动的时候
    let mut first: Option<Instant> = None;
    loop {
        let now = Instant::now();
        match told.recv_timeout(due.saturating_duration_since(now)) {
            Ok(Why::Looked) => due = Instant::now(),
            Ok(Why::Changed) => {
                let now = Instant::now();
                let from = *first.get_or_insert(now);
                // 本来就快轮到了的，不往后推
                let calm = (now + pace.calm).min(from + pace.most);
                due = if from == now { due.min(calm) } else { calm };
            }
            Err(RecvTimeoutError::Timeout) => {
                first = None;
                run();
                due = Instant::now() + pace.every;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// `pl` 在最外面那个 App 里。没打包时，就在旁边
fn find_pl(exe: &Path) -> PathBuf {
    match exe.ancestors().filter(|p| p.extension().is_some_and(|e| e == "app")).last() {
        Some(app) => app.join("Contents/MacOS/pl"),
        None => exe.with_file_name("pl"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_changes_make_one_turn() {
        let ms = Duration::from_millis;
        let (tell, told) = channel();
        let (ran, runs) = channel();
        let pace = Pace { calm: ms(150), most: ms(600), every: Duration::from_secs(60) };
        std::thread::spawn(move || turns(told, pace, || {
            let _ = ran.send(Instant::now());
        }));
        let next = |most: u64| runs.recv_timeout(ms(most));
        next(2000).expect("一启动先同步一次");

        // 连着改几次，停下来以后才同步，而且只有一次
        for _ in 0..4 {
            tell.send(Why::Changed).unwrap();
            std::thread::sleep(ms(20));
        }
        let last = Instant::now();
        assert!(next(2000).expect("改完要同步") - last >= ms(100));
        assert!(next(400).is_err(), "只要一次");

        // 一直在改，也不会一直等
        let from = Instant::now();
        let mut at = None;
        while at.is_none() && from.elapsed() < ms(5000) {
            tell.send(Why::Changed).unwrap();
            at = next(30).ok();
        }
        assert!(at.expect("一直在改也要同步") - from >= ms(500));

        // 切回窗口，马上取
        while next(400).is_ok() {}
        let from = Instant::now();
        tell.send(Why::Looked).unwrap();
        assert!(next(2000).expect("切回来要同步") - from < ms(140));
    }

    #[test]
    fn finds_pl() {
        let at = |s: &str| find_pl(Path::new(s)).display().to_string();
        assert_eq!(at("/Applications/Plane Lite.app/Contents/Library/Plane Lite Float.app/Contents/MacOS/pl-float"), "/Applications/Plane Lite.app/Contents/MacOS/pl");
        assert_eq!(at("/Applications/Plane Lite.app/Contents/MacOS/plane-lite"), "/Applications/Plane Lite.app/Contents/MacOS/pl");
        assert_eq!(at("/x/target/debug/pl-float"), "/x/target/debug/pl");
    }
}
