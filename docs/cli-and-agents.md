# 命令行与 Agent 接入

> 没有 HTTP 接口。Agent、脚本和“快捷指令”都用命令行 `pl`，主窗口开不开都能用。数据规则见[架构与数据](./architecture.md)。

## 1. 安装

`pl` 在打包好的 App 里。把 App 放到固定的位置（例如“应用程序”）后运行一次：

```bash
scripts/build.sh --link    # 链接到 ~/.local/bin/pl
```

以后更新 App，`pl` 跟着更新，两边版本永远一致。

macOS 自带一个同名的 `/usr/bin/pl`，和这个没有关系。运行 `command -v pl`，看到的应该是 `~/.local/bin/pl`。如果是 `/usr/bin/pl`，把下面这行加到 `~/.zshrc` 最后，再开一个新终端：

```bash
export PATH="$HOME/.local/bin:$PATH"
```

叫错了会打印一段英文用法，以 `Reads ASCII PL` 开头，并且报错退出，什么都不会记下。

别的 Mac 上没有这份代码，就把 App 拷过去，放进“应用程序”，再运行：

```bash
mkdir -p ~/.local/bin && ln -sfn "/Applications/Plane Lite.app/Contents/MacOS/pl" ~/.local/bin/pl
command -v pl
```

## 2. 命令

| 命令 | 作用 |
| :--- | :--- |
| `pl add "原话" [--project 名字] [--due 2026-12-31]` | 记一件，时间、人和项目会自动认；写了 `--project`、`--due` 就以写的为准 |
| `pl list [--project 名字] [--done] [--json]` | 按先后列出来，分“我来做”和“交给别人”，带理由。`--project 无` 看没归项目的 |
| `pl show 12 [--json]` | 一件事的全部内容 |
| `pl log 12 "结论"` | 记进展或结论，支持 Markdown |
| `pl step 12 "一步"` | 加一步 |
| `pl done 12` | 做完；做完的再来一次就是重新打开 |
| `pl set 12 …` | 改一件事，见下面 |
| `pl order < order.json` | 写回排好的先后和理由 |
| `pl rm 12` | 删掉 |
| `pl project [add / rename / keys / rm]` | 看项目，或者新建、改名、设关键词、删除 |
| `pl undo [编号]` | 撤销某一次改动；不写编号，就撤销自己最近一次 |
| `pl backup 目录` | 备份数据库和截图 |
| `pl sync` | 和别的 Mac 同步一次，见[“几台 Mac 同步”](#6-几台-mac-同步) |
| `pl sync setup / join 链接 / off / on / clear` | 第一台打开同步；其余几台加入；先停下；重新打开；没合上的看过了，清掉 |

`pl set` 可以一次改几样，清空就写 `无`：

```bash
pl set 12 --title 新标题 --state 在做 --due 2026-12-30 --project 边缘网关 --who 陈工,周工 --wait 2 --note "备注"
pl set 12 --due 无 --who 无 --wait 无
```

`pl order` 从标准输入读先后，理由只在顺序不明显时写：

```bash
echo '[{"id":2,"reason":"另一件在等它"},{"id":1}]' | pl order
```

- 没列出来的事不会丢，本人挪过的留在原位，输出里会说明是哪几件。
- 做完的、删掉的编号会跳过，不算错。

`keys` 设的是认项目用的关键词，界面上不提供入口。想加的时候跟 Agent 说“以后提到 SOC 都归边缘网关”，由它运行 `pl project keys 边缘网关 网关,PCS,SOC`。这条命令会整个换掉原来的关键词，所以要连原来的一起写。

## 3. 约定

- **署名**：在 Claude Code 里运行时自动署名 Claude（靠环境变量 `CLAUDECODE` 判断），其他脚本加 `--as 名字`。没有署名就算本人写的。
- **成功**：输出一句可以直接给人看的话，如“记下了，在周工手里，周五要，归到边缘网关。#13”。改动类的命令会带上撤销的编号。
- **失败**：退出码不为 0，原因写到标准错误。`pl add` 失败时会把原话一起打印出来。
- **JSON**：`list`、`show`、`add`、`project` 可以加 `--json`。

## 4. 在终端里跟 Agent 说

把下面这段放进 Agent 的全局说明，例如 `~/.claude/CLAUDE.md`，这样在任何项目里都能用：

```markdown
## Plane Lite（我的清单）

用命令行 `pl`，不清楚用法就运行 `pl help`。

- 我说“记一下……”：运行 `pl add '我的原话'`。不要追问时间和项目，不要改写我的话。
  用单引号包原话，免得里面的 `$` 和反引号被终端改掉；`pl log` 也一样。
  用一句话告诉我归到了哪、定了什么时间，然后接着做手上的事。
  没记上时要如实告诉我，并把原话留在回复里。
- 我问“今天先做什么”：`pl list`，告诉我前三件和理由，再说后面还有几件；“交给别人”里有该问的也提一句。
- 我说“帮我排一下”：`pl list --json`，想好先后，用 `pl order` 写回去。理由只在顺序不明显时写，不超过 30 个字。
- 我说“#12 ……”：指编号 12 的那件事，用 `pl show 12` 看。有进展或结论时，`pl log 12 '……'`。
- 没有我的要求，不要把事标成做完，也不要删除。
```

Agent 开了沙箱时，要把 `~/Library/Application Support/Plane Lite` 加进允许写入的目录。

自动化脚本也一样，例如回测跑完后写回结论：

```bash
pl log 1 "30 天回测跑完，超需量次数降到 0。" --as Backtest
```

## 5. 在别的 App 里记

平时用浮窗：按 `⌥空格`，写一句，按回车。

也可以用系统自带的“快捷指令”或 Raycast 调用 `pl add`。注意它们不读终端的设置，要写完整路径：

```bash
"$HOME/.local/bin/pl" add "$1"
```

## 6. 几台 Mac 同步

打开以后就自动同步：改完约 2 秒后传；打开或切回主窗口、叫出浮窗时取；放着不动时每 10 分钟取一次。运行 `pl list`、`pl show` 时，如果超过 30 秒没取过，会先取一次再显示，一般多等 2–4 秒；只取不传，所以刚改完马上看不用等。截图还不会传。怎么传、怎么合见[架构与数据的“几台 Mac 同步”](./architecture.md)。

每台 Mac 先装好 `lark-cli`，用同一个飞书账号登录：

```bash
npm install -g @larksuite/cli
lark-cli config init --new
lark-cli auth login --domain base --domain drive
```

然后：

```bash
pl sync setup             # 第一台。会在飞书里建一张表格，把现有的清单传上去，最后打印出下一行要用的链接
pl sync join '链接'       # 其余几台。原有的事不会丢，编号换新的接在后面，并列出新旧编号
pl sync                   # 想马上同步，或者浮窗和主窗口都没开时，手动来一次
```

`setup` 和 `join` 会把这台的电脑名写进表格，好认出是哪一台。不想用电脑名就加 `--name 名字`。

| 碰到什么 | 会怎样 |
| :--- | :--- |
| 断网 | 改动留在这台，下次再传。退出码不为 0。主窗口的侧边栏底下会说有几次没传 |
| 飞书登录过期 | 自动换成应用身份接着传，会慢几秒。主窗口和 `pl list` 会提醒重新登录 |
| `pl list`、`pl show` 等了 5 秒还没取完 | 先显示这台的，在标准错误里说一声，后台接着取 |
| 正有另一个 `pl sync` 在跑 | 说一声就退出，不算失败 |
| 两台改了同一处 | 按先后合。没合上的内容一直列着，看过后在主窗口点“看过了，清掉”，或者运行 `pl sync clear` |
| 数据是从别的 Mac 或旧备份拷来的 | 停下来，要求运行 `pl sync join` 重新加入。这台没传成的会带过去，换上新编号 |
| `setup`、`join` 做到一半断了 | 再运行一次就接着做 |
| 暂时不想同步 | `pl sync off`。改动照样攒着，`pl sync on` 以后接着传 |

`pl sync --auto` 是浮窗和主窗口用的：刚同步过、又没有新改动时什么也不做，也不打印。`pl sync --fetch` 是 `pl list`、`pl show` 用的，只取不传。

表格只给程序写，不要手工改，也不要删里面的行。
