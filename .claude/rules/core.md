---
paths:
  - "crates/core/**"
---

# 改 core 的规则

> 必须一直成立的规则见 `docs/02-architecture-and-data-model.md` 第 3 节，改 `store.rs`、`order.rs` 前先看。

- **新的 `Op`**：改 `op.rs` 和 `store.rs` 的 `apply`；需要时加上 `pl` 的命令和 `HELP`。
- **给 `Row` 等结构加字段**：`model.rs`、`store.rs` 的 `ROW` 查询和 `row()`、`web/src/types.ts`（手写的，不会自动生成）要一起改。
- **加新表**：在 `Store::record` 里登记，不然这张表的改动撤销不了。现在录的是 `projects`、`items`、`steps`、`log_entries`。
- **改表结构**：`SCHEMA` 只在新建数据库时执行。`migrate` 里还没有升级旧库的步骤，只提高 `VERSION` 的话，旧库会照常打开，但表还是旧的。所以要一起写上升级步骤，并加一个从旧版本打开的测试。
- **给人看的话都在这里写好**：`Row` 的 `due_words`、`late`、`why`，还有 `Error` 和 `Reply.message`，都要能直接显示，界面和命令行原样拿去用。
- **当前时间一律用 `Store` 的 `now()`、`today()`**，不直接读系统时间。测试用 `Store::open(临时目录)` 和 `.at(时间)` 定住，不碰正式数据。
- **一件事改了时间、进展、在等的事或位置**，要清空它的 `reason`，免得留着过时的理由。
- 认时间、认人的规则变了，`docs/04-frontend-interaction-spec.md` 第 3 节和 `parse.rs` 里的测试一起改，不该认成时间的几种也要测。
- 不在 `core` 里联网，也不引入 Tauri 或界面的依赖。`pl` 和浮窗都要用它，会拖慢启动、多占内存。
