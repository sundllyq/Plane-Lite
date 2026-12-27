---
paths:
  - "web/**"
  - "crates/app/**"
  - "crates/core/examples/dev_server.rs"
---

# 改主窗口的规则

> 布局、键盘和颜色见 `docs/04-frontend-interaction-spec.md`。

**网页和 Rust 之间**

- 只走 `web/src/bridge.ts`。它有两个后端：App 里是 Tauri 命令，浏览器里是 `dev_server`，界面测试走的是后者。
- 加一个网页要调的命令，要改三处：`crates/app/src/main.rs`（函数和 `generate_handler!`）、`dev_server.rs` 的 `call`、`bridge.ts`。界面测试走的是预览服务，漏了 `main.rs` 时测试照样全过，App 里却会坏。
- `types.ts` 是手写的，和 `crates/core/src/model.rs` 对着改。

**状态**

- 状态和操作集中在 `main.tsx` 的 `App` 类。改动都经过 `App.run` 排队，一件一件执行，每次拿回整份 `Snapshot`，不要在网页里自己改数据。
- 关窗时主窗口发 `closing`，网页存好再退出，最多等两秒。新增会丢草稿的输入框，要接上 `useDraft` 或失焦就存。
- 没记上时，原话要放回输入框。

**输入和安全**

- 处理键盘前先判断 `composing()`，中文输入法选字时的回车和方向键不能触发操作。
- 备注直接生成界面元素（`note.tsx`），不拼 HTML，不用 `dangerouslySetInnerHTML`。图片只显示 `uploads/` 里自己存的。
- 不加载外部资源，不放宽 `tauri.conf.json` 里的 `csp`。
- 新的 Tauri 命令要当作参数不可信来检查，例如 `open_link` 只放行网页链接。

**界面测试**

- 分三组：“清单”“点开的卡片”“看板、深色和窄窗口”。组内的步骤前后相连，前一步没过，后面的会跳过，所以只能按组挑，不能单挑一步：

  ```bash
  (cd web && node --test --test-name-pattern='点开的卡片' test/ui.test.mjs)   # 不会重新编译，改过代码要先跑一次 npm --prefix web test
  ```

- 改了界面行为，在对应那组里加一步。测试跑在 Chrome 里，App 用的是系统的 WebKit，两边可能不一样的样式要在 App 里看一眼。
