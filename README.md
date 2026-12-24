# Plane Lite

面向个人与小研发团队自用的本地轻量研发任务追踪系统。设计灵感源自开源项目管理工具 [Plane](https://plane.so)，将原版重度分布式组件栈收敛为 **Python 3.11 (`uv`) + FastAPI + SQLite + React/Vite/Tailwind** 单进程、单文件数据库架构，兼顾高密度键盘流体验与脚本 / AI Agent 通过 REST API 直连读写任务的协同需求。

---

## 核心特性

- **零中间件单进程运行**：后端 FastAPI 单端口统一托管 `/api/*`、本地附件 `/uploads/*` 与前端静态构建产物；所有持久化数据（`data/plane_lite.db` 与 `data/uploads/`）统一收口在 `data/` 目录，直接复制目录即可完成全量备份。
- **双层状态机（5 大状态组 + 自定义子状态）**：系统底层固定 `backlog / unstarted / started / completed / cancelled` 五大状态组以保证进度口径一致，每个项目可按需增删改子状态名称、颜色与列顺序（例如在 `started` 组下拆分「开发中」与「回测验证」）。
- **多项目严格隔离**：每个项目配置唯一短前缀（如 `CORE` → 自动递增生成 `CORE-1`、`CORE-2`），项目内的状态、标签与自定义视图彼此独立，互不干扰。
- **List 与 Kanban 双布局流转**：固定按项目状态分组展示，支持看板跨列拖拽流转、同列上下手动排序（浮点数权重持久化）以及按优先级、截止日期、最近更新排序。
- **项目级自定义 Views**：支持按状态、优先级、负责人、标签、逾期状态与关键词组合筛选，连同默认布局与排序规则一键保存至当前项目侧栏。
- **真父子 Issue 与阻塞关联**：子任务作为完整 Issue 拥有独立编号、状态与负责人，父卡片实时聚合子任务完成进度；支持双向同步的 `blocks / blocked_by / relates_to` 任务依赖。
- **右侧滑出抽屉与 Markdown 贴图**：点击任务默认从右侧滑出详情抽屉（支持一键展开为独立全页路由），内置纯 Markdown 编辑/预览、剪贴板粘贴截图直存本地、评论与字段变更时间线。
- **免登录成员体系与 Agent 直连 API**：无需账号密码，内置成员名录支持随时切换当前操作人；REST API 原生支持按人类可读编号直接寻址（如 `PATCH /api/issues/CORE-12`），并通过 `actor` 字段记录脚本或 AI Agent 署名。
- **轻量核心快捷键与双色主题**：提供 `Cmd/Ctrl + K` 全局命令面板、`C` 快速建单与 `Esc` 关闭面板，支持跟随系统、浅色与深色三态外观切换。

---

## 快速体验交互原型

仓库内已附带零构建依赖的交互式 HTML 原型：[prototype/index.html](./prototype/index.html)。直接在浏览器中打开（或执行 `python3 -m http.server 8080 -d prototype` 后访问 `http://127.0.0.1:8080`）即可体验完整核心流程，所有修改保存在浏览器本地 `localStorage`，随时可点击左下角「重置」恢复初始数据。

建议体验路径：

1. **体验双层状态机**：点击左侧「项目设置 (状态 / 标签)」，在 5 大状态组下新增或调整子状态，观察主界面列表与看板列的联动变化。
2. **切换布局与拖拽流转**：在顶部切换「列表」与「看板」，拖拽任务卡片跨状态列流转或同列排序。
3. **验证项目隔离与自定义视图**：点击左侧预设的「进行中看板」「高优与逾期追踪」，自行筛选后点击「保存为视图」；切换到 `EMS` 项目验证状态、标签与视图的独立隔离。
4. **拆解子任务与查看阻塞关系**：点开 `CORE-1` 查看子任务进度条并直接行内新建子任务；查看 `CORE-3`/`CORE-4` 与 `CORE-5`/`CORE-6` 的双向阻塞跳转。
5. **体验抽屉全页切换与 Agent API 回写**：点开 `CORE-3`，点击右上角「全页展开」对比两种详情形态；在 Markdown 编辑模式下直接 `Cmd+V` 贴图或插入模拟截图；点击「模拟 Agent API 回写」观察自动化结果写入时间线的效果。
6. **测试快捷键与外观**：按 `Cmd/Ctrl + K` 跨项目搜索任务编号与标题，按 `C` 快速建单，左下角切换操作人与浅色/深色主题。

---

## 文档索引

| 文档 | 内容说明 |
| :--- | :--- |
| [01-plane-overview-and-prd.md](./docs/01-plane-overview-and-prd.md) | Plane 原版核心机制拆解、Plane Lite v1 轻量化边界定义、协同场景与功能需求规格（PRD） |
| [02-architecture-and-data-model.md](./docs/02-architecture-and-data-model.md) | 单进程架构、SQLite WAL 并发策略、ER 关系图、完整建表 DDL 与核心业务不变式 |
| [03-api-and-agent-integration.md](./docs/03-api-and-agent-integration.md) | REST API 端点规格、`CORE-12` 可读编号直连协议、`actor` 署名规范与 Python / Agent 调用示例 |
| [04-frontend-interaction-spec.md](./docs/04-frontend-interaction-spec.md) | 前端布局骨架、List/Kanban 拖拽交互、项目级 Views、Markdown 贴图、快捷键矩阵与主题 Token |
| [05-implementation-roadmap.md](./docs/05-implementation-roadmap.md) | 目标工程目录蓝图、依赖选型清单与 M1–M5 分阶段开发及验收 checklist |

---

## 目标工程目录规划

当前仓库已完成需求规格、架构设计与交互原型定稿，后续代码落地将在本仓库根目录按如下结构展开：

```text
Plane-Lite/
├── README.md
├── pyproject.toml                  # uv 项目配置与 plane-lite 单命令入口
├── docs/                           # 架构、接口、交互与研发路线文档
├── prototype/                      # 独立可交互 HTML 原型
│   └── index.html
├── backend/                        # FastAPI 服务端与 SQLite 数据访问层
├── frontend/                       # React + TypeScript + Vite + Tailwind 前端工程
└── data/                           # 运行期持久化目录（Git 忽略，备份即拷贝此目录）
    ├── plane_lite.db
    └── uploads/
```
