//! 从一句话里认出人、时间和项目。认不出就只留原话，不追问。
use crate::model::Project;
use crate::words::due_words;
use jiff::{civil::Date, ToSpan};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub title: String,
    pub who: Vec<String>,
    pub due: Option<Date>,
    pub project: Option<i64>,
}

/// 输入框右边的标签。`key` 传回来就表示“这个认错了，不要”。
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Chip {
    pub key: String,
    pub text: String,
    pub hint: String,
}

impl Found {
    pub fn chips(&self, today: Date, projects: &[Project]) -> Vec<Chip> {
        let mut out: Vec<Chip> = self
            .who
            .iter()
            .map(|w| Chip { key: format!("@{w}"), text: format!("@{w}"), hint: format!("不交给{w}") })
            .collect();
        if let Some(d) = self.due {
            out.push(Chip { key: "due".into(), text: due_words(d, today), hint: "不设时间".into() });
        }
        if let Some(p) = self.project.and_then(|id| projects.iter().find(|p| p.id == id)) {
            out.push(Chip { key: "project".into(), text: p.name.clone(), hint: "不归项目".into() });
        }
        out
    }
}

pub fn read(raw: &str, today: Date, projects: &[Project], people: &[String], mute: &[String]) -> Found {
    let muted = |k: &str| mute.iter().any(|m| m == k);
    let raw = raw.trim();
    let (who, text) = read_people(raw, today, people, mute);
    let mut title = text.clone();
    let mut due = None;

    if !muted("due") {
        let t: Vec<char> = text.chars().collect();
        let hits: Vec<Hit> = dates(&t, today)
            .into_iter()
            .filter(|h| h.due.is_some() && t.get(h.end) != Some(&'的') && !(h.at > 0 && "上每".contains(t[h.at - 1])))
            .collect();
        // 在句首，或者在句尾而且前面有空格、逗号隔开
        let loose = |h: &Hit| h.at == 0 || (h.end == t.len() && is_gap(t[h.at - 1]));
        if let Some(h) = hits.iter().find(|h| loose(h)).or(hits.first()) {
            due = h.due;
            if loose(h) {
                title = trim_edges(&t[..h.at].iter().chain(&t[h.end..]).collect::<String>());
            }
        }
    }

    let mut project = None;
    if !muted("project") {
        let words: Vec<&str> = title.split_whitespace().collect();
        let named = (words.len() > 1)
            .then(|| projects.iter().find(|p| p.name == words[0] || p.name == words[words.len() - 1]))
            .flatten();
        if let Some(p) = named {
            project = Some(p.id);
            let last = words.len() - 1;
            title = words
                .iter()
                .enumerate()
                .filter(|(i, w)| !(**w == p.name && (*i == 0 || *i == last)))
                .map(|(_, w)| *w)
                .collect::<Vec<_>>()
                .join(" ");
        } else {
            project = projects
                .iter()
                .find(|p| std::iter::once(&p.name).chain(&p.keywords).any(|k| mentions(&text, k)))
                .map(|p| p.id);
        }
    }

    let title = [title, text, raw.to_string()].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
    Found { title, who, due, project }
}

/// 句子里有没有这个词。英文词要是完整的一个词，“SOC”不会命中“social”。
fn mentions(text: &str, word: &str) -> bool {
    let (text, word) = (text.to_lowercase(), word.trim().to_lowercase());
    if word.is_empty() {
        return false;
    }
    let part = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    text.match_indices(&word).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let after = text[i + word.len()..].chars().next();
        !(part(before) && part(word.chars().next()) || part(after) && part(word.chars().next_back()))
    })
}

fn is_gap(c: char) -> bool {
    c.is_whitespace() || c == '，' || c == ','
}

fn is_cjk(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
}

fn trim_edges(s: &str) -> String {
    s.trim_matches(|c: char| c.is_whitespace() || "，,、：:".contains(c)).to_string()
}

/// 认出 @名字：在句首句尾就从标题里拿掉，在句子中间就只去掉 @
fn read_people(raw: &str, today: Date, known: &[String], mute: &[String]) -> (Vec<String>, String) {
    let t: Vec<char> = raw.chars().collect();
    let at = |c: char| c == '@' || c == '＠';
    let mut who: Vec<String> = vec![];
    let mut out = String::new();
    let mut last = 0;
    let mut i = 0;
    while i < t.len() {
        // 前面是字母数字的是邮箱，不是人
        let mail = i > 0 && (t[i - 1].is_ascii_alphanumeric() || t[i - 1] == '.' || t[i - 1] == '_');
        if !at(t[i]) || mail {
            i += 1;
            continue;
        }
        let from = i;
        let mut end = i + 1;
        while end < t.len() && !t[end].is_whitespace() && !at(t[end]) && !"，,。；;、：:！!？?".contains(t[end]) {
            end += 1;
        }
        i = end;
        let run = &t[from + 1..end];
        let Some(name) = name_of(run, today, known) else { continue };
        if mute.contains(&format!("@{name}")) {
            continue;
        }
        let to = from + 1 + name.chars().count();
        let before: String = t[last..from].iter().collect();
        let rest = &t[to..];
        let edge = (out.trim().is_empty() && before.trim().is_empty()) || only_people(rest);
        if edge {
            out += &before;
        } else {
            let cut = before.trim_end();
            out += if cut.chars().next_back().is_some_and(is_cjk) { cut } else { &before };
            out += &name;
        }
        last = to;
        if !edge {
            let gap = rest.iter().take_while(|c| c.is_whitespace()).count();
            if gap > 0 && rest.get(gap).copied().is_some_and(is_cjk) {
                last += gap;
            }
        }
        i = i.max(last);
        if !who.contains(&name) {
            who.push(name);
        }
    }
    out.extend(&t[last..]);
    (who, trim_edges(&out))
}

/// @ 后面这一串里哪一段是名字：先认见过的人，再看是不是紧跟着时间
fn name_of(run: &[char], today: Date, known: &[String]) -> Option<String> {
    let s: String = run.iter().collect();
    if let Some(k) = known.iter().filter(|k| !k.is_empty() && s.starts_with(*k)).max_by_key(|k| k.len()) {
        return Some(k.clone());
    }
    let cut = dates(run, today).first().map(|h| h.at).filter(|at| *at > 0).unwrap_or(run.len());
    let name = &run[..cut];
    // 没见过的中文名超过四个字，多半是名字和后面的话连着写了，猜不准就不认
    let most = if name.iter().any(|c| !c.is_ascii()) { 4 } else { 16 };
    (!name.is_empty() && name.len() <= most).then(|| name.iter().collect())
}

fn only_people(rest: &[char]) -> bool {
    let mut i = 0;
    loop {
        while i < rest.len() && rest[i].is_whitespace() {
            i += 1;
        }
        if i == rest.len() {
            return true;
        }
        if rest[i] != '@' && rest[i] != '＠' {
            return false;
        }
        i += 1;
        let from = i;
        while i < rest.len() && !rest[i].is_whitespace() && rest[i] != '@' && rest[i] != '＠' {
            i += 1;
        }
        if i == from {
            return false;
        }
    }
}

struct Hit {
    at: usize,
    end: usize,
    due: Option<Date>,
}

fn dates(t: &[char], today: Date) -> Vec<Hit> {
    let mut out = vec![];
    let mut i = 0;
    while i < t.len() {
        match date_at(t, i, today) {
            Some((mut end, due)) => {
                if starts(t, end, "之前") || starts(t, end, "以前") {
                    end += 2;
                } else if starts(t, end, "前") && !t.get(end + 1).is_some_and(|c| "台面端后提".contains(*c)) {
                    end += 1;
                }
                out.push(Hit { at: i, end, due });
                i = end;
            }
            None => i += 1,
        }
    }
    out
}

fn starts(t: &[char], at: usize, word: &str) -> bool {
    word.chars().enumerate().all(|(k, c)| t.get(at + k) == Some(&c))
}

fn date_at(t: &[char], i: usize, today: Date) -> Option<(usize, Option<Date>)> {
    let add = |n: i32| today.checked_add(n.days()).ok();
    let next = |k: usize| t.get(k).copied();
    let monday = today.weekday().to_monday_zero_offset() as i32;

    for (word, n) in [("大后天", 3), ("后天", 2), ("明天", 1), ("明早", 1), ("明晚", 1), ("今天", 0), ("今晚", 0)] {
        if starts(t, i, word) {
            let end = i + word.chars().count();
            // “说明天气”“以后天天”
            let wrong = (word == "明天" && next(end) == Some('气')) || (word == "后天" && next(end) == Some('天'));
            return (!wrong).then(|| (end, add(n)));
        }
    }

    for (word, months) in [("下个月底", 1), ("下月底", 1), ("月底", 0)] {
        if starts(t, i, word) {
            let end = today.first_of_month().checked_add(months.months()).ok().map(|d| d.last_of_month());
            return Some((i + word.chars().count(), end));
        }
    }

    // 周五、这周五、下周五、下下周五、下周、周末
    let mut k = i;
    let this = matches!(next(k), Some('这' | '本'));
    if this {
        k += 1;
    }
    let mut weeks = 0;
    while !this && next(k) == Some('下') && weeks < 2 {
        weeks += 1;
        k += 1;
    }
    if let Some(len) = ["星期", "礼拜", "周"].iter().find(|w| starts(t, k, w)).map(|w| w.chars().count()) {
        let end = k + len;
        // “两周一次”不是周一
        let counted = k == i && i > 0 && (t[i - 1].is_ascii_digit() || "一二两三四五六七八九十几每半".contains(t[i - 1]));
        let day = next(end).and_then(|c| "一二三四五六日天末".chars().position(|d| d == c)).map(|n| match n {
            7 => 6, // 天
            8 => 5, // 末
            n => n as i32,
        });
        return match day {
            Some(_) if counted => None,
            Some(d) if weeks > 0 => Some((end + 1, add(7 * weeks - monday + d))),
            Some(d) if this && d >= monday => Some((end + 1, add(d - monday))),
            Some(d) => Some((end + 1, add((d - monday).rem_euclid(7)))),
            None if weeks > 0 => Some((end, add(7 * weeks - monday))),
            None => None,
        };
    }

    // 12月31日、28号前
    let digits = |at: usize| (at..t.len().min(at + 3)).take_while(|k| t[*k].is_ascii_digit()).count();
    let number = |at: usize, n: usize| t[at..at + n].iter().collect::<String>().parse::<i8>().ok();
    if i > 0 && (t[i - 1].is_ascii_alphanumeric() || t[i - 1] == '.' || t[i - 1] == '-') {
        return None;
    }
    let n = digits(i);
    if !(1..=2).contains(&n) {
        return None;
    }
    let first = number(i, n)?;
    match next(i + n)? {
        '月' => {
            let at = i + n + 1;
            let m = digits(at);
            if !(1..=2).contains(&m) {
                return None;
            }
            let end = at + m + usize::from(matches!(next(at + m), Some('日' | '号')));
            let on = |y: i16| Date::new(y, first, number(at, m)?).ok();
            let due = on(today.year()).filter(|d| *d >= today).or_else(|| on(today.year() + 1));
            Some((end, due))
        }
        '号' => {
            let end = i + n + 1;
            let whole = end == t.len() || is_gap(t[end]) || starts(t, end, "前") || starts(t, end, "之前") || starts(t, end, "以前");
            if !whole {
                return None;
            }
            let on = |d: Date| Date::new(d.year(), d.month(), first).ok();
            let due = on(today).filter(|d| *d >= today).or_else(|| on(today.first_of_month().checked_add(1.month()).ok()?));
            Some((end, due))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-23 是周三，和原型一致
    const TODAY: Date = jiff::civil::date(2026, 12, 23);

    fn projects() -> Vec<Project> {
        let p = |id, name: &str, keys: &[&str]| Project { id, name: name.into(), color: String::new(), keywords: keys.iter().map(|k| k.to_string()).collect() };
        vec![p(1, "排程引擎", &["排程", "需量", "回测", "求解"]), p(2, "边缘网关", &["网关", "PCS", "SOC", "Modbus"])]
    }

    fn see(s: &str) -> Found {
        read(s, TODAY, &projects(), &["陈工".into(), "周工".into()], &[])
    }

    #[track_caller]
    fn due(s: &str, title: &str, day: &str) {
        let f = see(s);
        assert_eq!((f.title.as_str(), f.due.map(|d| d.to_string()).unwrap_or_default().as_str()), (title, day), "{s}");
    }

    #[test]
    fn times_at_the_edge_leave_the_title() {
        due("今天交报告", "交报告", "2026-12-23");
        due("今晚交报告", "交报告", "2026-12-23");
        due("明天交报告", "交报告", "2026-12-24");
        due("明早交报告", "交报告", "2026-12-24");
        due("明晚交报告", "交报告", "2026-12-24");
        due("后天交报告", "交报告", "2026-12-25");
        due("大后天交报告", "交报告", "2026-12-26");
        due("周五前问一下日志", "问一下日志", "2026-12-25");
        due("星期五之前问一下日志", "问一下日志", "2026-12-25");
        due("礼拜五以前问一下日志", "问一下日志", "2026-12-25");
        due("周三交报告", "交报告", "2026-12-23");
        due("周一交报告", "交报告", "2026-12-28");
        due("周日交报告", "交报告", "2026-12-27");
        due("星期天交报告", "交报告", "2026-12-27");
        due("这周五交报告", "交报告", "2026-12-25");
        due("下周五交报告", "交报告", "2027-01-01");
        due("下下周一交报告", "交报告", "2027-01-04");
        due("下周交报告", "交报告", "2026-12-28");
        due("下周末交报告", "交报告", "2027-01-02");
        due("周末交报告", "交报告", "2026-12-26");
        due("月底交报告", "交报告", "2026-12-31");
        due("下个月底交报告", "交报告", "2027-01-31");
        due("12月31日交报告", "交报告", "2026-12-31");
        due("12月31号前交报告", "交报告", "2026-12-31");
        due("3月1日交报告", "交报告", "2027-03-01");
        due("28号前交报告", "交报告", "2026-12-28");
        due("5号之前交报告", "交报告", "2027-01-05");
        due("交报告 明天", "交报告", "2026-12-24");
        due("交报告，周五前", "交报告", "2026-12-25");
    }

    #[test]
    fn times_in_the_middle_keep_the_words() {
        due("把周五的会改到下周一", "把周五的会改到下周一", "2026-12-28");
        due("记得明天交报告", "记得明天交报告", "2026-12-24");
    }

    #[test]
    fn not_a_time() {
        for s in ["今天的日报", "看上周五那版", "每周五开例会", "3号机组检修", "两周一次的复盘", "写份说明天气的文档", "以后天天跑步", "13月40日的数", "v1.5号称更快", "2月30日交报告"] {
            assert_eq!((see(s).due, see(s).title.as_str()), (None, s), "{s}");
        }
        // “前台”不是“……之前”
        due("明天前台值班", "前台值班", "2026-12-24");
    }

    #[test]
    fn only_a_time_keeps_the_words() {
        due("明天", "明天", "2026-12-24");
    }

    #[test]
    fn people() {
        let who = |s: &str| (see(s).who.join(","), see(s).title);
        assert_eq!(who("@周工 周五前给网关日志的样例"), ("周工".into(), "给网关日志的样例".into()));
        assert_eq!(who("@周工周五前给样例"), ("周工".into(), "给样例".into()));
        assert_eq!(who("给出结果 @陈工"), ("陈工".into(), "给出结果".into()));
        assert_eq!(who("@陈工 @周工 对一下口径"), ("陈工,周工".into(), "对一下口径".into()));
        assert_eq!(who("@陈工@周工 对一下口径"), ("陈工,周工".into(), "对一下口径".into()));
        assert_eq!(who("等 @陈工 给结果"), ("陈工".into(), "等陈工给结果".into()));
        assert_eq!(who("＠小李 看日志"), ("小李".into(), "看日志".into()));
        assert_eq!(who("@小李明天看日志"), ("小李".into(), "看日志".into()));
        assert_eq!(who("@Bob review the PR"), ("Bob".into(), "review the PR".into()));
        // 认不准就不认，话要留着
        assert_eq!(who("@小李把日志发我一份"), ("".into(), "@小李把日志发我一份".into()));
        assert_eq!(who("发到 a@b.com"), ("".into(), "发到 a@b.com".into()));
        assert_eq!(who("@"), ("".into(), "@".into()));
        assert_eq!(who("@陈工"), ("陈工".into(), "@陈工".into()));
        let f = see("@周工 周五前给网关日志的样例");
        assert_eq!((f.due.unwrap().to_string().as_str(), f.project), ("2026-12-25", Some(2)));
    }

    #[test]
    fn projects_by_name_and_keyword() {
        let p = |s: &str| (see(s).project, see(s).title);
        assert_eq!(p("排程引擎 改个参数"), (Some(1), "改个参数".into()));
        assert_eq!(p("改个参数 边缘网关"), (Some(2), "改个参数".into()));
        assert_eq!(p("给 pcs 加上重连"), (Some(2), "给 pcs 加上重连".into()));
        assert_eq!(p("SOC上送的缩放"), (Some(2), "SOC上送的缩放".into()));
        assert_eq!(p("看看 social 登录"), (None, "看看 social 登录".into()));
        assert_eq!(p("约体检"), (None, "约体检".into()));
    }

    #[test]
    fn muted_chips_stay_in_the_title() {
        let m = |k: &str| read("@周工 周五前给网关样例", TODAY, &projects(), &["周工".into()], &[k.into()]);
        assert_eq!((m("due").due, m("due").title.as_str()), (None, "周五前给网关样例"));
        assert_eq!(m("project").project, None);
        assert_eq!((m("@周工").who.len(), m("@周工").title.as_str()), (0, "@周工 周五前给网关样例"));
        let keys: Vec<String> = see("@周工 周五前给网关样例").chips(TODAY, &projects()).into_iter().map(|c| format!("{}={}", c.key, c.text)).collect();
        assert_eq!(keys, ["@周工=@周工", "due=周五", "project=边缘网关"]);
    }
}
