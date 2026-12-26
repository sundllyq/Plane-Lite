use crate::model::{Row, State};
use serde::{Deserialize, Serialize};

/// 能做的全部改动。每一种都是一个事务，都可以撤销。
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// 记一句话
    Add {
        text: String,
        /// 点掉的标签
        #[serde(default)]
        mute: Vec<String>,
        /// 正在看哪个项目；认不出项目时就归到它
        #[serde(default)]
        view: String,
        /// 指明项目名，比自动识别优先
        #[serde(default)]
        project: Option<String>,
        #[serde(default)]
        due: Option<String>,
    },
    /// 点圆圈：做完，或者重新打开
    Check { id: i64 },
    State { id: i64, state: State },
    Title { id: i64, text: String },
    Note { id: i64, text: String },
    Due { id: i64, due: Option<String> },
    Project { id: i64, project: Option<i64> },
    /// 新建项目并归进去；已经有同名的就直接归进去
    ProjectNew { id: i64, name: String },
    Give { id: i64, who: Vec<String> },
    Wait { id: i64, on: Option<i64> },
    /// 位置交回给 Agent 排
    Unpin { id: i64 },
    Remove { id: i64 },
    StepAdd { id: i64, text: String },
    StepFlip { step: i64 },
    StepRemove { step: i64 },
    Log { id: i64, text: String },
    /// 拖动：放在 before 前面；没有 before 就放在 after 后面
    Place {
        id: i64,
        #[serde(default)]
        before: Option<i64>,
        #[serde(default)]
        after: Option<i64>,
        #[serde(default)]
        state: Option<State>,
    },
    /// 按内置规则重新排
    Resort,
    /// Agent 写回排好的先后
    Order { order: Vec<Placed> },
    AddProject { name: String },
    RenameProject { id: i64, name: String },
    DropProject { id: i64 },
    Keywords { id: i64, keywords: Vec<String> },
    /// 不写编号就撤销自己最近一次改动
    Undo {
        #[serde(default)]
        id: Option<i64>,
    },
}

#[derive(Clone, Debug, Deserialize)]
pub struct Placed {
    pub id: i64,
    #[serde(default)]
    pub reason: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Reply {
    /// 可以直接给人看的一句话；什么都没变就是空的
    pub message: String,
    pub undo: Option<i64>,
    /// 新建出来的那件事或那个项目的编号
    pub id: Option<i64>,
    /// 新记的那件事
    pub item: Option<Row>,
}
