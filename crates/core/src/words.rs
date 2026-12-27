//! 给人看的短句
use jiff::{civil::Date, tz::TimeZone, Timestamp, Zoned};

pub const WEEK: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];

pub fn days_between(from: Date, to: Date) -> i32 {
    from.until(to).map(|s| s.get_days()).unwrap_or(0)
}

pub fn due_words(due: Date, today: Date) -> String {
    match days_between(today, due) {
        -1 => "昨天".into(),
        0 => "今天".into(),
        1 => "明天".into(),
        2..=6 => format!("周{}", WEEK[due.weekday().to_monday_zero_offset() as usize]),
        _ if due.year() != today.year() && days_between(today, due).abs() > 180 => {
            format!("{}年{}月{}日", due.year(), due.month(), due.day())
        }
        _ => format!("{}月{}日", due.month(), due.day()),
    }
}

pub fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    s.chars().take(n - 1).chain(['…']).collect()
}

pub fn who_words(who: &[String]) -> String {
    if who.len() > 2 {
        format!("{}等 {} 人", who[0], who.len())
    } else {
        who.join("、")
    }
}

fn local(ts: &str) -> Option<Zoned> {
    Some(ts.parse::<Timestamp>().ok()?.to_zoned(TimeZone::system()))
}

/// 别的 Mac 的钟可能快一点，看着像是以后的，也算刚刚
const AHEAD: i64 = -120;

/// 过程记录的时间：“刚刚”“12-21 17:30”
pub fn log_time(ts: &str, now: &Zoned) -> String {
    let Some(t) = local(ts) else { return String::new() };
    if (AHEAD..60).contains(&(now.timestamp().as_second() - t.timestamp().as_second())) {
        return "刚刚".into();
    }
    let day = if t.year() == now.year() { String::new() } else { format!("{}-", t.year()) };
    format!("{day}{:02}-{:02} {:02}:{:02}", t.month(), t.day(), t.hour(), t.minute())
}

/// 上次排先后的时间：“刚刚”“今早 8:30”“昨天 21:05”“12月3日”
pub fn sort_time(ts: &str, now: &Zoned) -> String {
    let Some(t) = local(ts) else { return String::new() };
    if (AHEAD..120).contains(&(now.timestamp().as_second() - t.timestamp().as_second())) {
        return "刚刚".into();
    }
    let clock = format!("{}:{:02}", t.hour(), t.minute());
    match days_between(t.date(), now.date()) {
        0 if t.hour() < 11 => format!("今早 {clock}"),
        0 => format!("今天 {clock}"),
        1 => format!("昨天 {clock}"),
        _ => format!("{}月{}日", t.month(), t.day()),
    }
}
