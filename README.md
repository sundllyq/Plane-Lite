# Plane Lite

**让突然冒出来的念头有个地方落下，之后不会漏掉。**

给一个人和他的 AI Agent 用的本地清单。一句话就能记下，所有的事排好先后放在一张清单里，要做的时候再点开写备注、拆步骤。数据只存在自己的电脑上。

> **现在的状态：** 第一版已经写好，可以打包成 macOS App。还有几项要在真机上由人来试，见 [05 第 3 节](./docs/05-implementation-roadmap.md)。

## 它怎么用

- **记**：在主窗口里、在别的 App 里按 `⌥空格`，或者在终端里跟 Agent 说，都只要一句话。写“@周工 周五前给网关日志的样例”，会自动认出人、时间和项目，没有必填项。主窗口没开也能记。
- **看**：没做完的事都在一张清单里，分“我来做”和“交给别人”，按先后排好。没定时间的念头也一直在。先后可以由 Agent 排，亲手挪过的不会被改动。侧边栏可以只看一个项目。
- **做**：点开一件事，写备注、贴截图、拆步骤、记过程，标出在等哪件事。也可以换成看板，只有要做、在做、做完三列。

不做账号、优先级、标签、自定义状态和自定义视图。原因见 [需求文档](./docs/01-plane-overview-and-prd.md)。

## 构建

需要 macOS、[Rust](https://rustup.rs) 和 Node 20 以上。

```bash
scripts/build.sh          # 生成 dist/Plane Lite.app，把它拖进“应用程序”
scripts/build.sh --link   # 链接命令行 pl，给 Agent 和脚本用
```

然后把 [03 第 4 节](./docs/03-api-and-agent-integration.md) 的说明放进 `~/.claude/CLAUDE.md`，就能在终端里说“记一下……”。

## 技术方案

全部用 Rust 写：一个常驻的小浮窗（约 17 MB）、一个打开时才在的主窗口（Tauri 2）、一个命令行 `pl`，共用一份核心代码，直接读写本机的同一个 SQLite 文件。没有服务，没有端口，也不联网。

## 文档

| 文档 | 内容 |
| :--- | :--- |
| [01 需求](./docs/01-plane-overview-and-prd.md) | 要解决什么、第一版做什么和不做什么、还没定的事。文档之间有冲突时以它为准 |
| [02 架构与数据](./docs/02-architecture-and-data-model.md) | 三个程序怎么配合、存了什么、必须一直成立的规则 |
| [03 命令行与 Agent 接入](./docs/03-api-and-agent-integration.md) | `pl` 的全部命令、给 Agent 的说明 |
| [04 界面与交互](./docs/04-frontend-interaction-spec.md) | 布局、认时间和认人的规则、清单和看板、键盘、颜色 |
| [05 开发与进度](./docs/05-implementation-roadmap.md) | 怎么构建、验收到哪一步 |
| [06 技术选择和实测](./docs/06-technical-plan.md) | 为什么这样选、量出来是多少 |
| [执行计划](./docs/exec-plans/README.md) | 分几步做的改动，做到哪了 |
| [AGENTS.md](./AGENTS.md) | 给写代码的 Agent 看的项目地图和规则 |

## 原型

`prototype/index.html` 是旧方向的原型，按团队项目管理设计，和现在的需求不一致，只作参考。

新的设计稿在本机的 `artifacts/plane-lite-苹果风-ui-ux/`，默认不进 git。
