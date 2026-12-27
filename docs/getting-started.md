# 安装和使用

> 给用的人看。改代码的看 [AGENTS.md](../AGENTS.md)。

## 1. 安装

需要 Apple 芯片的 Mac，macOS 14.5 以上。不用装 Rust 和 Node。

仓库现在是私有的，要先用有权限的 GitHub 账号登录一次。没有 `gh` 就先装：`brew install gh`，或者从 [cli.github.com](https://cli.github.com) 下载。

```bash
gh auth login
```

然后安装，**以后更新也是这一条**：

```bash
gh api repos/sundllyq/Plane-Lite/contents/scripts/install.sh -H 'Accept: application/vnd.github.raw' | zsh
```

它会下载最新的一版，放进“应用程序”，装好命令行 `pl`，然后打开主窗口。

不要从网页上下载安装包双击打开：App 没有苹果的付费签名，从浏览器下载的会被系统拦下。用上面的命令装就没有这个问题。

### 装好先做两件事

1. 按 `⌥空格`，写一句，按回车。看到“记下了”就是好的。
2. 点菜单栏里的清单图标，勾上**开机自动打开**。不勾的话，重启后 `⌥空格` 和自动同步都不工作。

## 2. 每天怎么用

### 记

在哪个 App 里都行，按 `⌥空格`，写一句，按回车。时间、人和项目会自动认，认错了点一下标签就去掉。

| 写 | 会记成 |
| :--- | :--- |
| `周五前问一下网关日志` | 时间是周五 |
| `@周工 明天给样例` | 交给周工，时间是明天 |
| `约体检` | 没有时间，也会一直留在清单里 |

全部写法见[界面与交互的“记一句话”](./ui-and-interaction.md)。

### 看

打开 Plane Lite，没做完的事都在一张清单里，按先后排好，分“我来做”和“交给别人”。拖动可以自己挪，挪过的以后重新排也不会动。

![清单](./images/list.png)

### 做

点开一件事，写备注、贴截图、拆步骤、记进展。做完点前面的圆圈。做错了按 `⌘Z`。

![点开一件事](./images/item.png)

## 3. 在终端里跟 Agent 说

用 Claude Code 之类的 Agent，可以直接说“记一下……”“今天先做什么”“帮我排一下”。

把[命令行与 Agent 接入的“在终端里跟 Agent 说”](./cli-and-agents.md)里那段说明，复制到 `~/.claude/CLAUDE.md`，再新开一个 Claude Code 就行。每台 Mac 都要放一次。

自己在终端里也能用：`pl add '约体检'`、`pl list`，全部命令看 `pl help`。

## 4. 几台 Mac 用同一张清单

不打开就完全不联网。打开后，用一张飞书多维表格在几台 Mac 之间传改动，每台都有完整的一份，断网也能照常记。内容不加密，公司的飞书管理员可能看得到。

**每台 Mac** 先装 [Node](https://nodejs.org) 和飞书的命令行，用同一个飞书账号登录：

```bash
npm install -g @larksuite/cli
lark-cli config init --new
lark-cli auth login --domain base --domain drive
```

**第一台**运行下面这行，最后会打印出其余几台要用的那一行，带着链接：

```bash
pl sync setup
```

**其余几台**运行打印出来的那一行。原来记的不会丢，会接在后面：

```bash
pl sync join '第一台打印的链接'
```

之后就不用管了，改完几秒会自己传。飞书里的那张表格不要手工改，也不要删里面的行。碰到问题看[命令行与 Agent 接入的“几台 Mac 同步”](./cli-and-agents.md)。

## 5. 更新、备份、卸载

**更新**：关掉主窗口，再运行一次安装的那条命令。它会先备份清单，再换成新版；中间出错就放回原来的。

**备份**：`pl backup ~/Desktop/清单备份`。更新前的自动备份在 `~/Library/Application Support/Plane Lite/backups/`。

**从备份恢复**：

1. 关掉主窗口，在菜单栏图标里点“退出浮窗”。
2. 把 `~/Library/Application Support/Plane Lite` 改个名字留着，再新建一个同名的文件夹，把备份里的 `plane.db` 和 `uploads` 放进去。
3. 打开 Plane Lite。用了同步的，再运行一次 `pl sync join '链接'`。

**卸载**：

1. 在菜单栏图标里去掉“开机自动打开”，再点“退出浮窗”。
2. 把“应用程序”里的 Plane Lite 拖进废纸篓，再运行 `rm ~/.local/bin/pl`。
3. 清单还留在 `~/Library/Application Support/Plane Lite`，确定不要了再自己删。

## 6. 常见问题

| 碰到什么 | 怎么办 |
| :--- | :--- |
| 安装时说“下载不了安装包” | 运行 `gh auth status`，看登录的是不是有权限的账号 |
| 说主窗口开着 | 关掉 Plane Lite 的窗口，再运行一次 |
| 按 `⌥空格` 没反应 | 看菜单栏有没有清单图标，没有就打开一次 Plane Lite。图标的菜单里写着“被别的 App 占用了”，就去那个 App 里换掉它的快捷键 |
| 运行 `pl` 出来一段英文，开头是 `Reads ASCII PL` | 叫到的是 macOS 自带的同名程序。开一个新终端再试；还不行，就把 `export PATH="$HOME/.local/bin:$PATH"` 加到 `~/.zshrc` 最后 |
| 系统说“无法打开”或“已损坏” | 多半是从浏览器下载的。删掉它，用安装的那条命令重装 |
| 另一台记的没出现 | 运行 `pl sync`，它会说清楚是断网、登录过期还是别的 |
