//! Plane Lite 的全部规则：认话、排先后、读写、撤销。
//! 主窗口、命令行和浮窗都只调用这里，不各写一份。

pub mod auto;
mod error;
mod model;
pub mod notify;
mod op;
mod order;
mod parse;
mod store;
mod sync;
mod words;

pub use error::{Error, Result};
pub use model::*;
pub use op::{Op, Placed, Reply};
pub use parse::{Chip, Found};
pub use store::Store;
pub use sync::{Archive, Joined, Line, Merged, Stop, SyncStatus};
pub use words::{due_words, who_words};
