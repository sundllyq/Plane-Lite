# 05 · 工程目录蓝图与分阶段落地计划

## 1. 目标工程目录结构

在当前 `Plane-Lite` 仓库中落地全栈代码时，推荐采用以下简洁扁平的单仓库结构：

```text
Plane-Lite/
├── README.md
├── pyproject.toml                       # uv 依赖锁定 + plane-lite 启动脚本入口
├── docs/                                # 本套设计规格文档
├── prototype/
│   └── index.html                       # 独立交互式 HTML 原型
├── backend/
│   ├── app/
│   │   ├── main.py                      # FastAPI 实例、路由挂载、静态 SPA 托管与 CLI 入口
│   │   ├── config.py                    # 数据目录、端口、上传大小限制配置
│   │   ├── db.py                        # SQLite WAL 连接管理、幂等建表与初始化 Seed
│   │   ├── schemas.py                   # Pydantic v2 请求与响应模型
│   │   ├── services/
│   │   │   ├── issue_service.py         # CORE-12 解析、原子序号、防环校验、关联归一化、排序重排
│   │   │   └── state_service.py         # 双层状态机校验与删除迁移逻辑
│   │   └── routers/
│   │       ├── members.py
│   │       ├── projects.py              # 项目 + states + labels + views 路由
│   │       ├── issues.py                # issues + comments + relations + search 路由
│   │       └── uploads.py               # 本地截图与附件上传路由
│   └── tests/
│       ├── conftest.py                  # 临时 SQLite 测试夹具
│       └── test_api.py                  # 核心业务不变式与 Agent 直连用例测试
├── frontend/
│   ├── package.json
│   ├── vite.config.ts                   # 开发期代理 /api 与 /uploads 到 :8765
│   ├── index.html
│   └── src/
│       ├── main.tsx
│       ├── App.tsx
│       ├── api/client.ts                # 统一封装 X-Actor-Name 与 REST 请求
│       ├── types/index.ts               # 与后端 Pydantic 对齐的 TypeScript 类型
│       ├── hooks/
│       │   ├── useTheme.ts              # auto/light/dark 三态切换
│       │   └── useShortcuts.ts          # Cmd+K / C / Esc 键盘监听
│       └── components/
│           ├── Sidebar.tsx
│           ├── ToolbarAndFilters.tsx
│           ├── ListView.tsx
│           ├── KanbanView.tsx
│           ├── IssueDrawer.tsx          # 抽屉 / 全页双态 + Markdown 贴图 + 子任务/关联/时间线
│           ├── ProjectSettingsModal.tsx # 双层状态机与标签配置
│           ├── MembersModal.tsx
│           ├── QuickCreateModal.tsx
│           └── CommandPalette.tsx
└── data/                                # 运行期生成（加入 .gitignore）
    ├── plane_lite.db
    └── uploads/
```

---

## 2. 技术栈与极简依赖清单

保持依赖克制，避免重型 ORM 与复杂状态管理框架：

### 后端（Python 3.11+，`uv` 管理）
- `fastapi`：REST 路由与自动 `/docs` OpenAPI 文档
- `uvicorn[standard]`：ASGI 服务进程
- `pydantic`：请求校验与响应序列化
- `python-multipart`：支持 `/api/uploads` 文件上传
- 测试依赖：`pytest`、`httpx`
- 数据库访问：直接使用 Python 标准库 `sqlite3` 配合轻量上下文管理器封装（零 Alembic 迁移复杂度，代码透明可控）。

### 前端（Node 20+ / Vite + React 18 + TypeScript）
- `tailwindcss`：高密度样式与语义主题变量绑定
- `react-router-dom`：支持 `/projects/:identifier` 与 `/projects/:identifier/issues/:issueKey` 独立全页路由
- `lucide-react`：统一线性图标
- `react-markdown` + `remark-gfm`：纯 Markdown 安全渲染（含 GFM 表格与任务清单）
- `@dnd-kit/core` + `@dnd-kit/sortable`：看板跨列流转与列内平滑拖拽排序

---

## 3. 分阶段开发与验收清单

### Milestone 1：后端骨架、SQLite 存储与 API 单元测试
- **交付内容**：
  - 初始化 `pyproject.toml`，配置 `uv` 环境与 `plane-lite` 启动脚本。
  - 实现 `db.py`（WAL 配置、10 张表幂等建表、`app_meta` 幂等示例数据 Seed）。
  - 实现全部 `/api/members`、`/api/projects`（含 `states`/`labels`/`views`）、`/api/issues`（含 `CORE-12` 寻址、语义 `state_name` 写入、`comments`、`relations`、`search`）与 `/api/uploads`。
- **验收标准**：
  - `uv run pytest backend/tests` 全量通过，覆盖：并发建单序号连续性、父子防环、`blocked_by` 归一化与双向投影、删除状态迁移保护、`CORE-12` 大小写无关直连读写与 `actor` 时间线写入。

### Milestone 2：前端基础框架、成员/项目管理与双层状态机配置
- **交付内容**：
  - 脚手架搭建 React + Vite + Tailwind，配置语义 CSS 主题变量（`auto / light / dark`）与开发态代理。
  - 实现可折叠左侧栏（项目切换、新建项目、成员名录弹窗、当前操作人切换）与「项目设置」弹窗（5 大状态组下子状态增删改、颜色与组内排序、标签管理、项目删除）。
- **验收标准**：
  - 前端修改成员、项目或子状态后刷新页面完全持久化；`npm run build` 零 TypeScript 错误。

### Milestone 3：List / Kanban 双布局、拖拽流转与项目级自定义 Views
- **交付内容**：
  - 实现 List 可折叠状态分组列表与 Kanban 横向拖拽看板（跨列流转 + 同列手动排序 + 乐观更新）。
  - 实现多维筛选栏（关键词、状态、优先级、负责人、标签、逾期筛选）、子任务展开开关与「保存为视图」闭环。
- **验收标准**：
  - 看板拖拽跨列后状态更新且时间线自动生成变更记录；同列拖拽刷新页面后顺序保持不变；切换不同项目时状态与自定义视图完全隔离。

### Milestone 4：任务详情抽屉/全页路由、层级关联、Markdown 贴图与快捷键
- **交付内容**：
  - 实现右侧滑出抽屉与 `/projects/:identifier/issues/:issueKey` 全页路由无缝切换。
  - 实现 Markdown 编辑/预览切换与 `Cmd+V` 剪贴板粘贴图片直传 `/api/uploads` 并回显。
  - 实现行内新增真子任务、父卡片进度汇总、横向阻塞/相关关联、评论与变更时间线（含 `API` 徽标展示）。
  - 实现 `Cmd/Ctrl + K` 命令面板、`C` 速建任务弹窗与 `Esc` 关闭栈（验证中文输入法合成态不误触）。
- **验收标准**：
  - 剪贴板粘贴截图落盘到 `data/uploads/YYYY-MM/` 并在预览中正常加载；外部 `curl` / `httpx` 脚本通过 `PATCH /api/issues/CORE-3` 回写后，界面刷新可见带 `API` 标识的评论与状态流转。

### Milestone 5：单进程合一打包与日常交付验证
- **交付内容**：
  - 构建 `frontend/dist`，在 `backend/app/main.py` 中配置静态文件托管与 SPA 路由回退。
  - 完善 `uv run plane-lite --port 8765` 启动入口与 `README.md` 启动说明。
- **验收标准**：
  - 仅启动单个 FastAPI 进程访问 `http://127.0.0.1:8765`，全流程（首页、直达 `/projects/CORE/issues/CORE-3`、上传图片回显、`/docs` Swagger 调试）均正常可用；删除示例项目后重启服务不再重复生成演示数据。
