---
paths:
  - "crates/core/**"
---

# 改 core 的规则

> 必须一直成立的规则见 `docs/architecture.md` 的同名小节，改 `store.rs`、`order.rs` 前先看。

- **新的 `Op`**：改 `op.rs` 和 `store.rs` 的 `apply`；需要时加上 `pl` 的命令和 `HELP`。
- **给 `Row` 等结构加字段**：`model.rs`、`store.rs` 的 `ROW` 查询和 `row()`、`web/src/types.ts`（手写的，不会自动生成）要一起改。
- **加新表**：在 `store.rs` 的 `UNDOABLE` 里登记，不然这张表的改动撤销不了。要同步到别的 Mac 的，还要登记到 `sync.rs` 的 `TABLES` 和 `SHARED`。
- **给要同步的表加列**：`sync.rs` 的 `TABLES` 跟着加，`FORMAT` 加一，不然别的 Mac 收不到，或者新旧版本合出来的不一样。
- **改合并规则**（`sync.rs` 的 `follow_*`）：结果只能由“已经确认”的内容和这次改动决定，不能用 `now()`、`fresh()` 和本机的设置。规则变了，`FORMAT` 也要加一。改完多跑几十组随机测试：`SYNC_SEED=100 SYNC_RUNS=40 cargo test -p plane-core --test sync always`。
- **新建一行**：编号用 `self.fresh(表名)`，不要让数据库自己编，不然几台 Mac 会撞。
- **改表结构**：在 `store.rs` 的 `STEPS` 最后加一步，版本号会自己加一。新建和升级走的是同一串步骤，**已经合并的步骤不能再改**，不然旧库和新库的表会不一样。加列只能加在最后，并给默认值，这样升级前的改动还能撤销。测试从 `crates/core/tests/v1.sql`（旧版真正写出来的库）打开，再检查新加的东西。
- **给人看的话都在这里写好**：`Row` 的 `due_words`、`late`、`why`，还有 `Error` 和 `Reply.message`，都要能直接显示，界面和命令行原样拿去用。
- **当前时间一律用 `Store` 的 `now()`、`today()`**，不直接读系统时间。测试用 `Store::open(临时目录)` 和 `.at(时间)` 定住，不碰正式数据。
- **一件事改了时间、进展、在等的事或位置**，要清空它的 `reason`，免得留着过时的理由。
- 认时间、认人的规则变了，`docs/ui-and-interaction.md` 的“记一句话”和 `parse.rs` 里的测试一起改，不该认成时间的几种也要测。
- 不在 `core` 里联网，也不引入 Tauri 或界面的依赖。`pl` 和浮窗都要用它，会拖慢启动、多占内存。
