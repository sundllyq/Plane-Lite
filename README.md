# Plane Lite

**让突然冒出来的念头有个地方落下，之后不会漏掉。**

给一个人和他的 AI Agent 用的本地清单。一句话就能记下，所有的事排好先后放在一张清单里，要做的时候再点开写备注、拆步骤。数据存在自己的电脑上。

第一次来，先看**[通俗的介绍](https://sundllyq.github.io/Plane-Lite/)**，里面能动手试。

![清单](./docs/images/list.png)

## 安装

需要 Apple 芯片的 Mac，macOS 14.5 以上。打开终端，运行：

```bash
curl -fsSL https://raw.githubusercontent.com/sundllyq/Plane-Lite/main/scripts/install.sh | zsh
```

装好后按 `⌥空格` 就能记一件。以后更新，再运行一次这一行。

怎么用、怎么接 Agent、几台 Mac 怎么用同一张清单、怎么卸载，见 **[安装和使用](./docs/getting-started.md)**。

## 它怎么用

- **记**：在主窗口里、在别的 App 里按 `⌥空格`，或者在终端里跟 Agent 说，都只要一句话。写“@周工 周五前给网关日志的样例”，会自动认出人、时间和项目，没有必填项。主窗口没开也能记。
- **看**：没做完的事都在一张清单里，分“我来做”和“交给别人”，按先后排好。没定时间的念头也一直在。先后可以由 Agent 排，亲手挪过的不会被改动。侧边栏可以只看一个项目。
- **做**：点开一件事，写备注、贴截图、拆步骤、记过程，标出在等哪件事。也可以换成看板，只有要做、在做、做完三列。

不做账号、优先级、标签、自定义状态和自定义视图。原因见 [需求文档](./docs/requirements.md)。

## 从代码编译

需要 macOS、[Rust](https://rustup.rs) 和 Node 20 以上。

```bash
scripts/build.sh                 # 生成 dist/Plane Lite.app
scripts/install.sh --from dist   # 装进“应用程序”，已经装了的会先备份再换
```

## 技术方案

全部用 Rust 写：一个常驻的小浮窗（约 17 MB）、一个打开时才在的主窗口（Tauri 2）、一个命令行 `pl`，共用一份核心代码，直接读写本机的同一个 SQLite 文件。没有服务，没有端口。不打开同步就完全不联网；打开后用飞书多维表格在几台 Mac 之间传改动，见[命令行与 Agent 接入的“几台 Mac 同步”](./docs/cli-and-agents.md)。

## 文档

| 文档 | 内容 |
| :--- | :--- |
| [安装和使用](./docs/getting-started.md) | 给用的人看：安装、每天怎么用、同步、更新、卸载、常见问题 |
| [需求](./docs/requirements.md) | 要解决什么、第一版做什么和不做什么、还没定的事。文档之间有冲突时以它为准 |
| [架构与数据](./docs/architecture.md) | 三个程序怎么配合、存了什么、必须一直成立的规则 |
| [命令行与 Agent 接入](./docs/cli-and-agents.md) | `pl` 的全部命令、给 Agent 的说明 |
| [界面与交互](./docs/ui-and-interaction.md) | 布局、认时间和认人的规则、清单和看板、键盘、颜色 |
| [开发与进度](./docs/development.md) | 怎么构建、怎么发版、验收到哪一步 |
| [技术选择和实测](./docs/tech-decisions.md) | 为什么这样选、量出来是多少 |
| [执行计划](./docs/exec-plans/README.md) | 分几步做的改动，做到哪了 |
| [AGENTS.md](./AGENTS.md) | 给写代码的 Agent 看的项目地图和规则 |

## 原型

`prototype/index.html` 是旧方向的原型，按团队项目管理设计，和现在的需求不一致，只作参考。

新的设计稿在本机的 `artifacts/plane-lite-苹果风-ui-ux/`，默认不进 git。

## 许可证

[MIT](./LICENSE)。最初受 [Plane](https://plane.so) 启发，但没有用它的代码，也不是它的官方产品。
