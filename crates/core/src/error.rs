use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

/// 显示出来的都是可以直接给人看的话。
#[derive(Debug)]
pub enum Error {
    Empty,
    NoItem(i64),
    NoStep,
    NoProject(String),
    NameTaken(String),
    Circle,
    BadDate(String),
    BadImage,
    NothingToUndo,
    ChangedSince(String),
    Newer,
    Sync(&'static str),
    Db(rusqlite::Error),
    Io(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Empty => write!(f, "内容是空的"),
            Error::NoItem(id) => write!(f, "没有 #{id} 这件事"),
            Error::NoStep => write!(f, "这一步已经不在了"),
            Error::NoProject(name) => write!(f, "没有“{name}”这个项目"),
            Error::NameTaken(name) => write!(f, "已经有“{name}”了"),
            Error::Circle => write!(f, "它也在等这件事，不能互相等"),
            Error::BadDate(s) => write!(f, "“{s}”不是日期，要写成 2026-12-31 这样"),
            Error::BadImage => write!(f, "只能放 10 MB 以内的 PNG、JPEG、WebP 或 GIF 图片"),
            Error::NothingToUndo => write!(f, "没有可以撤销的了"),
            Error::ChangedSince(what) => write!(f, "“{what}”之后又改过，不能撤销"),
            Error::Newer => write!(f, "数据是更新的版本写的，请先更新 Plane Lite"),
            Error::Sync(what) => write!(f, "同步停下了：{what}"),
            Error::Db(e) => write!(f, "数据库出错：{e}"),
            Error::Io(e) => write!(f, "读写文件出错：{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Db(e)
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Io(e.into())
    }
}
