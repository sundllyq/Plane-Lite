# AGENTS.md

> Claude Code、Codex 等 Agent 的项目入口，只放两类内容：**项目地图和规则**。`CLAUDE.md` 用 `@AGENTS.md` 引用本文件，项目说明只在这里维护。
> 细节在 `docs/`，要用时再读。**不要用 `@` 引用 `docs/` 里的文件**，那样每次开工都会把全文读进来。

Plane Lite 是给一个人和他的 AI Agent 用的本地清单，macOS App（Rust、Tauri 2、Preact、SQLite）。下面说的“本人”就是用它的那个人，也是这个项目的主人。

代码注释、界面文字、错误信息和文档都用中文大白话写。回复本人也用中文。

## 1. 先注意：不要碰到正式数据

`pl`、主窗口和浮窗默认都读写本人真正在用的清单（`~/Library/Application Support/Plane Lite/`）。开发和试验时，每条命令前都用 `PL_DATA` 指到临时目录：

```bash
PL_DATA=/tmp/pl-dev cargo run -p pl -- list
```

- `PL_DATA` 只加在单条命令前面，不要 `export`，也不要写进 `.claude/settings.json` 的 `env`。本人在这个目录里说“记一下”时，要记进正式清单；记到临时目录里就等于漏了。
- 在 Claude Code 里运行 `pl`，会因为环境变量 `CLAUDECODE` 自动署名 Claude，而撤销只撤同一个署名的改动。要模拟本人操作，用 `env -u CLAUDECODE`。
- `pl sync` 默认连的是本人真的飞书，`setup` 会在里面建表格。试验和测试都要写 `PL_LARK=假的 lark-cli 的路径`；要连真的飞书，先问本人。
- `scripts/build.sh` 只生成 `dist/`。`scripts/install.sh` 会替换“应用程序”里正在用的 App，运行前要先问本人；`scripts/release.sh --publish` 会打 tag 并发版，也一样。

## 2. 怎么配合

**直接做，还是先问**

- 有推荐的做法就直接按推荐做，汇报时说一声。
- 这些先问，问的时候也带上推荐和理由：改表结构；删功能；做[需求](docs/requirements.md)里写明不做的；动正式数据；在电脑上装东西；要本人亲自操作的；合并、打 tag、发版。

**一次改动怎么走**

1. 要改表结构、要分几次才能做完、或者会改变几个程序之间怎么配合的，先在 `docs/exec-plans/active/` 写计划，本人同意后再动手。写法见 [执行计划](docs/exec-plans/README.md)。
2. 改了行为，在同一次提交里改对应的那篇文档。文档之间有冲突时，以[需求](docs/requirements.md)为准。
3. 收尾前运行 `scripts/check.sh`，全过才提交；没过就不提交，把输出告诉本人。只改文档可以不跑，汇报时说明。
4. 每轮只要改了文件，结束前都提交到功能分支，不直接提交到 `main`。只 `git add` 本轮改的文件，不用 `git add -A`；不是本轮改的不要提交，说明一下就行。`.claude/settings.json` 里有个 hook，还有没提交的改动时会提醒一次。
5. 提交信息照现有的写法：英文，标题一句话说做了什么，正文写为什么；修 bug 要写根因。
6. 提交后直接推送、开 PR，不用问本人。合并由本人来做。
   - 一个 PR 只做一件事：修 bug、加功能、改说明分开。都从最新的 `main` 切分支，尽量做到先合哪个都行。
   - 目标都设成 `main`。用到了还没合并的 PR，就在描述里写明先合哪个；不要把目标设成另一个功能分支，不然合并后改动进不了 `main`。
   - 还没合并的，补改推到它原来的分支；已经合并的，另开一个。
   - 描述用中文，写清楚改了什么、为什么、哪些验证过、哪些没有。

**汇报**：一句结论；要本人做什么（没有就写“无”）；哪些验证过、哪些没有；下一步建议。快捷键、焦点、真的中文输入法、重启电脑这几样，Agent 自己试不了，要写成“没验证”，并记进[开发与进度](docs/development.md)的“验收”。

## 3. 项目地图

三个独立的程序共用 `crates/core`，直接读写同一个 SQLite 文件。没有服务，也没有端口。

| 路径 | 管什么 |
| :--- | :--- |
| `crates/core/` | 全部规则和数据。`parse.rs` 认时间、人和项目；`order.rs` 排先后；`op.rs` 能做的全部改动；`store.rs` 建表、升级、读写、撤销、截图、备份；`sync.rs` 几台 Mac 同步里不联网的部分；`auto.rs` 什么时候自动同步；`model.rs` 给界面和命令行的数据；`words.rs` 给人看的短句；`notify.rs` 改动通知；`error.rs` 错误和说法 |
| `crates/core/tests/` | `store.rs` 读写、撤销、升级、先后的测试；`sync.rs` 同步的测试，信箱是假的。认话和先后规则的测试写在各自的源文件里 |
| `crates/core/examples/dev_server.rs` | 开发时用浏览器预览界面，界面测试也走它。不进 App |
| `crates/sync/` | 同步里联网的部分，只有 `pl` 用。`lib.rs` 什么时候传和取、出了问题怎么说；`feishu.rs` 用 `lark-cli` 读写飞书表格 |
| `crates/cli/` | 命令行 `pl`，给 Agent 和脚本用，用完就退。`tests/add.rs` 查没记上时原话有没有打印出来；`tests/sync.rs` 从头到尾测同步，用的是 `examples/fake_lark.rs` 这个假的 `lark-cli` |
| `crates/app/` | 主窗口 `plane-lite`，Tauri 2，里面是 `web/` 的网页。关窗就整个退出 |
| `crates/float/` | 浮窗 `pl-float`，常驻的菜单栏图标和 `⌥空格` 输入框，用 objc2 直接画原生控件。单独成一个程序是为了省内存 |
| `web/src/` | 主窗口里的网页。`main.tsx` 状态和全部操作；`bridge.ts` 和 Rust 之间唯一的通道；`types.ts` 手写的类型；其余是各块界面 |
| `web/test/ui.test.mjs` | 界面测试，用本机的 Chrome 跑 |
| `scripts/` | `check.sh` 提交前的检查，`build.sh` 打包，`install.sh` 安装和更新（别的 Mac 从 GitHub 直接运行它），`test-install.sh` 测安装，`release.sh` 发一版到 GitHub |
| `docs/` | 安装和使用（给用的人看）、需求、架构、命令行、界面、开发、技术选择各一篇，`exec-plans/` 是执行计划 |
| `docs/index.html`、`docs/page/` | 给外人看的介绍页，由 GitHub Pages 从 `main` 的 `docs/` 直接发布，不用打包。`page/read.js` 是认话和排先后的演示版，照 `parse.rs`、`order.rs` 写的，不进 App |
| `.claude/rules/` | 改某一块时要守的规则，见第 7 节 |
| `prototype/index.html` | 旧方向的原型，和现在的需求不一致，不要照着它做 |

`store.rs` 比较长，改之前先通读。

**一次改动的路径**：`Op` → `Store::run` → 一个 `BEGIN IMMEDIATE` 事务 → 用 SQLite session 录下变化，存进 `undo_log` → `notify::post()` 发系统通知 → 打开着的主窗口用 `PRAGMA data_version` 确认是别的程序改的，再重新读。

## 4. 哪里都不能破的几条

- **规则只在 `core` 里写一份。** 认时间、认人、排先后、写理由都在那里，要显示的内容也已经算好。界面和命令行不要自己再推断。唯一的例外是介绍页的演示 `docs/page/read.js`，改了规则要跟着改它。
- **改动都走 `Store::run`。** 绕开它直接写库，就撤销不了，别的窗口也看不到。
- **记一件事不能失败。** 项目名不存在、日期写错，都照样记下。真没写成功时，原话要留在输入框里，或由 `pl` 打印出来。
- **本人挪过的事（`pinned`），重新排时不动**，不管是按内置规则还是由 Agent 排。
- **中文输入法选字时，回车和方向键不能触发操作。**
- **性能底线**：`pl add` 不超过 30 毫秒；浮窗第一次叫出来不超过 100 毫秒，之后不超过 30 毫秒；没开主窗口时，常驻内存不超过 30 MB。

加功能前先问它帮的是“记”还是“做”。会让“记”多一步的，不加。

## 5. 先读什么

| 要做的事 | 先读 |
| :--- | :--- |
| 加功能，或者拿不准该不该做 | [需求](docs/requirements.md)，包括“第一版的范围”里明确不做的 |
| 改 `store.rs`、`order.rs` | [架构与数据](docs/architecture.md)的“必须一直成立的规则” |
| 改撤销 | [架构与数据](docs/architecture.md)的“撤销”，[技术选择和实测](docs/tech-decisions.md)的“撤销时要小心的一处” |
| 改表结构 | [架构与数据](docs/architecture.md)的“数据表”、`.claude/rules/core.md`，先写计划 |
| 改认时间、认人、认项目 | [界面与交互](docs/ui-and-interaction.md)的“记一句话” |
| 改 `pl` 的命令或输出 | [命令行与 Agent 接入](docs/cli-and-agents.md) |
| 改界面、键盘、颜色 | [界面与交互](docs/ui-and-interaction.md) |
| 改浮窗 | [技术选择和实测](docs/tech-decisions.md)里讲浮窗的两节 |
| 换技术、加依赖、动性能 | [技术选择和实测](docs/tech-decisions.md) |
| 几台 Mac 同步 | [计划](docs/exec-plans/active/2026-12-26-multi-mac-sync.md)、[架构与数据](docs/architecture.md)的“几台 Mac 同步”、[技术选择和实测](docs/tech-decisions.md)的“几台 Mac 怎么同步” |
| 改介绍页 | [开发与进度](docs/development.md)的“介绍页” |
| 改安装、打包，或者发版 | [开发与进度](docs/development.md)的“发一版”、[安装和使用](docs/getting-started.md) |
| 看现在做到哪了 | `/progress`，或者 [执行计划](docs/exec-plans/README.md) 和[开发与进度](docs/development.md)的“验收” |

文档按内容起名，用英文小写加连字符，不加编号；提到某一篇时写文档名和小节名，不写“见 02 第 3 节”。文档里不写会变的数字，例如行数和测试数。实测的数字放在“技术选择和实测”，写明日期和机器。

## 6. 常用命令

```bash
scripts/check.sh                                         # 提交前的检查：类型、Rust 测试、界面测试
scripts/build.sh                                         # 编译、签名，生成 dist/Plane Lite.app
scripts/test-install.sh dist                             # 测安装脚本，全在临时目录里

cargo test                                               # 全部 Rust 测试，要先有 web/dist
cargo test -p plane-core --test store undo_only_your_own # 单个：读写、撤销、先后
cargo test -p plane-core --lib parse::                   # 一组：认时间、人和项目；先后规则用 order::

npm --prefix web run check                               # TypeScript 类型检查
npm --prefix web test                                    # 界面测试，会先打包网页、编译 pl 和预览服务
```

新拉下来的代码要先 `(cd web && npm ci && npm run build)`。`crates/app` 编译时要读 `web/dist`，没有它，整个工作区的 `cargo build` 和 `cargo test` 都会失败。`check.sh` 和 `build.sh` 会自己处理。

在浏览器里预览界面，数据走真正的 `core`。要在仓库根目录运行，改了网页要重新 `build`：

```bash
npm --prefix web run build && PL_DATA=/tmp/pl-dev cargo run -p plane-core --example dev_server   # http://127.0.0.1:8766
```

没有 rustfmt 配置，现有代码有很多超过默认宽度的长行。不要对整个仓库跑 `cargo fmt`，照着周围的写法来。

## 7. 改哪块，守哪块的规则

`.claude/rules/` 里的规则，Claude Code 读到对应路径的文件时会自动加载；其他 Agent 改之前要自己先读。

| 规则 | 管哪些文件 |
| :--- | :--- |
| [core](.claude/rules/core.md) | `crates/core/` |
| [cli](.claude/rules/cli.md) | `crates/cli/`、`crates/sync/` |
| [web](.claude/rules/web.md) | `web/`、`crates/app/`、预览服务 |
| [float](.claude/rules/float.md) | `crates/float/` |
