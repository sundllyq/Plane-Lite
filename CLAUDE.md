# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

Plane Lite 是给一个人和他的 AI Agent 用的本地清单，macOS App。代码注释、界面文字、错误信息和文档都用中文大白话写。

## 先注意：不要碰到正式数据

`pl`、主窗口和浮窗默认都读写用户真正在用的清单（`~/Library/Application Support/Plane Lite/`）。开发和试验时一律用 `PL_DATA` 指到临时目录：

```bash
PL_DATA=/tmp/pl-dev cargo run -p pl -- list
```

在 Claude Code 里运行 `pl` 会因为环境变量 `CLAUDECODE` 自动署名 Claude，而撤销只撤同一个署名的改动。要模拟本人操作，用 `env -u CLAUDECODE`。

## 命令

第一次先装依赖、打包网页。`crates/app` 编译时要读 `web/dist`，没有它，整个工作区的 `cargo build` 和 `cargo test` 都会失败：

```bash
(cd web && npm ci && npm run build)
```

```bash
cargo test                                               # 全部 Rust 测试
cargo test -p plane-core --test store undo_only_your_own # 单个：读写、撤销、先后（crates/core/tests/store.rs）
cargo test -p plane-core --lib parse::                   # 一组：认时间、人和项目；先后规则用 order::

npm --prefix web run check                               # TypeScript 类型检查
npm --prefix web test                                    # 界面测试：打包网页、编译 pl 和预览服务，再用本机的 Chrome 跑
(cd web && node --test --test-name-pattern='点开的卡片' test/ui.test.mjs)   # 只跑一组，不会重新编译，改过代码要先跑一次上面那条

scripts/build.sh                                         # 类型检查、编译、签名，生成 dist/Plane Lite.app
```

界面测试分三组：“清单”“点开的卡片”“看板、深色和窄窗口”。组内的步骤前后相连，前一步没过，后面的会跳过，所以只能按组挑，不能单挑一步。

在浏览器里预览界面，数据走真正的 `core`。预览服务从当前目录读 `web/dist`，要在仓库根目录运行，改了网页要重新 `build`：

```bash
npm --prefix web run build && PL_DATA=/tmp/pl-dev cargo run -p plane-core --example dev_server   # http://127.0.0.1:8766
```

没有 rustfmt 配置，现有代码有很多超过默认宽度的长行。不要对整个仓库跑 `cargo fmt`，照着周围的写法来。

## 架构

三个独立的程序共用 `crates/core`，直接读写同一个 SQLite 文件。没有服务，也没有端口。

- `crates/cli`（`pl`）：给 Agent 和脚本用，用完就退。
- `crates/app`（`plane-lite`）：Tauri 2 主窗口，里面是 `web/` 的 Preact 网页。关窗就整个退出。
- `crates/float`（`pl-float`）：常驻的菜单栏图标和 `⌥空格` 浮窗，用 objc2 直接画原生控件。单独成一个程序是为了省内存，打包时放在主 App 里面。

**规则只在 `core` 里写一份。** 认时间、认人、排先后、写理由都在那里；`Row` 里连 `due_words`、`late`、`why` 这些要显示的内容都已算好，`Error` 和 `Reply.message` 也都是可以直接给人看的话。界面和命令行不要自己再推断。

**一次改动的路径**：`Op`（`op.rs`）→ `Store::run`（`store.rs`）→ 一个 `BEGIN IMMEDIATE` 事务 → 用 SQLite session 录下变化，存进 `undo_log` → `notify::post()` 发系统通知 → 打开着的主窗口用 `PRAGMA data_version` 确认是别的程序改的，再重新读。绕开 `Store::run` 直接写库，就撤销不了，别的窗口也看不到。撤销只录 `projects`、`items`、`steps`、`log_entries` 四张表，加了新表要在 `Store::record` 里登记。

**网页和 Rust 之间只走 `web/src/bridge.ts`。** 它有两个后端：App 里是 Tauri 命令，浏览器里是 `dev_server`，界面测试走的是后者。网页的状态和所有操作集中在 `web/src/main.tsx` 的 `App` 类，改动都经过 `App.run` 排队，一件一件执行，每次拿回整份 `Snapshot`。

### 要几处一起改的

- 新的 `Op`：`op.rs`、`store.rs` 的 `apply`，需要时加上 `pl` 的命令和 `HELP`。
- 给 `Row` 等结构加字段：`model.rs`、`store.rs` 的 `ROW` 查询和 `row()`、`web/src/types.ts`（手写的，不会自动生成）。
- 网页要调的新命令：`crates/app/src/main.rs`（函数和 `generate_handler!`）、`crates/core/examples/dev_server.rs` 的 `call`、`bridge.ts`。
- 改表结构：`SCHEMA` 只在新建数据库时执行，`migrate` 里还没有升级旧库的步骤。提高 `VERSION` 时要一起写上。

### 容易改坏的

- 记一件事不能失败：项目名不存在、日期写错，都照样记下。真没写成功时，原话要留在输入框里，或由 `pl` 打印出来。
- 本人挪过的事（`pinned`），重新排时不动，不管是按内置规则还是由 Agent 排。
- 中文输入法选字时，回车和方向键不能触发操作：网页里用 `composing()`，浮窗里用 `hasMarkedText`。浮窗遇到这种情况要吞掉命令，交回系统会丢掉整句草稿。
- 备注直接生成界面元素，不拼 HTML；图片只显示 `uploads/` 里自己存的。
- 性能底线：`pl add` 不超过 30 毫秒；浮窗第一次叫出来不超过 100 毫秒，之后不超过 30 毫秒；没开主窗口时，常驻内存不超过 30 MB。

## 文档

`docs/` 写明了产品要什么、规则是什么。有冲突时以 `docs/01-plane-overview-and-prd.md` 为准。改了行为，要同时改对应的那篇：

- 01 需求，包括明确不做的：账号、优先级、标签、自定义状态和自定义视图。加功能前先看它。
- 02 数据表和必须一直成立的规则。改 `store.rs`、`order.rs` 前先看第 3 节。
- 03 `pl` 的命令，以及给 Agent 的说明。
- 04 界面，包括认时间、认人的完整规则和颜色。
- 05 构建和验收清单。
- 06 为什么这样选、实测数字。动浮窗前先看第 3 节，动撤销前先看第 4 节。

`prototype/index.html` 是旧方向的原型，和现在的需求不一致，不要照着它做。
