use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Todo,
    Doing,
    Done,
}

impl State {
    pub fn key(self) -> &'static str {
        match self {
            State::Todo => "todo",
            State::Doing => "doing",
            State::Done => "done",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            State::Todo => "要做",
            State::Doing => "在做",
            State::Done => "做完",
        }
    }
    pub fn read(s: &str) -> Option<State> {
        [State::Todo, State::Doing, State::Done].into_iter().find(|x| x.key() == s || x.name() == s)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub keywords: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Person {
    pub name: String,
    pub color: String,
}

/// 清单里的一行。要显示的话都在这里算好，界面不再推断。
#[derive(Clone, Debug, Serialize)]
pub struct Row {
    pub id: i64,
    pub title: String,
    pub state: State,
    pub project_id: Option<i64>,
    pub due: Option<String>,
    pub due_words: String,
    /// 过期了还没做完
    pub late: bool,
    pub due_today: bool,
    /// 在谁手里；空就是自己做
    pub who: Vec<String>,
    pub waits_for: Option<i64>,
    /// 正被哪件没做完的事卡住（标题）
    pub stuck_on: Option<String>,
    pub why: String,
    pub pinned: bool,
    pub steps_total: i64,
    pub steps_left: i64,
    pub author: String,
}

impl Row {
    pub fn given(&self) -> bool {
        !self.who.is_empty()
    }
    /// 界面当前在看什么：""是全部，"people"是交给别人，"none"是没归项目，其余是项目编号
    pub fn shown_in(&self, view: &str) -> bool {
        match view {
            "" => true,
            "people" => self.given(),
            "none" => self.project_id.is_none(),
            id => self.project_id.is_some_and(|p| p.to_string() == id),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Step {
    pub id: i64,
    pub text: String,
    pub done: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct LogEntry {
    /// 空就是本人
    pub author: String,
    pub when: String,
    pub body: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Detail {
    #[serde(flatten)]
    pub row: Row,
    pub note: String,
    pub raw_text: String,
    pub steps: Vec<Step>,
    pub log: Vec<LogEntry>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct DoneCount {
    pub project_id: Option<i64>,
    pub given: bool,
    pub count: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Snapshot {
    pub today: String,
    /// 如“Claude 今早 8:30 排过先后”；没排过就是空的
    pub sorted: String,
    pub projects: Vec<Project>,
    pub people: Vec<Person>,
    /// 没做完的，按先后
    pub open: Vec<Row>,
    /// 最近做完的，最多 100 件
    pub done: Vec<Row>,
    pub done_counts: Vec<DoneCount>,
    pub sync: SyncNote,
}

/// 几台 Mac 同步得怎么样。没打开同步，或者一切正常，就都是空的
#[derive(Clone, Debug, Default, Serialize)]
pub struct SyncNote {
    pub words: String,
    /// 要本人处理。不用处理的只轻轻说一句
    pub act: bool,
    /// 没合上的改动，连内容一起
    pub missed: Vec<String>,
}
