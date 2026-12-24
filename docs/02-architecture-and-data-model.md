# 02 · 系统架构与 SQLite 数据模型设计

## 1. 单进程系统架构

Plane Lite 采用「单进程、单端口、本地文件持久化」架构，彻底去除消息队列、缓存中间件与独立对象存储。

```mermaid
flowchart LR
    Browser["浏览器前端 SPA (React + Vite + Tailwind)"]
    Agent["外部脚本 / AI Agent (HTTP JSON)"]
    API["FastAPI 单进程服务 (:8765)"]
    Static["前端构建静态包 (frontend/dist)"]
    DB["SQLite WAL 数据库 (data/plane_lite.db)"]
    Uploads["本地附件目录 (data/uploads/YYYY-MM/)"]

    Browser -->|"REST /api/* & /uploads/*"| API
    Browser -->|"SPA 页面加载"| API
    Agent -->|"GET/PATCH /api/issues/CORE-12"| API
    API --> Static
    API --> DB
    API --> Uploads
```

### 运行模式

1. **生产自用模式（单命令单端口）**：
   - 执行 `uv run plane-lite`（默认监听 `127.0.0.1:8765`，支持通过 `--host`、`--port`、`--data-dir` 参数覆盖）。
   - FastAPI 挂载顺序：
     1. `/api/*` — 业务 REST 路由与自动生成的 `/docs`、`/openapi.json`
     2. `/uploads/*` — `StaticFiles` 挂载 `data/uploads/` 目录
     3. `/` 与任意前端客户端路由（如 `/projects/CORE/issues/CORE-3`）— 命中静态资源文件直接返回，否则回退至 `frontend/dist/index.html` 交由前端路由接管。
2. **开发联调模式（热更新）**：
   - 终端 1：`uv run uvicorn backend.app.main:app --reload --port 8765`
   - 终端 2：`cd frontend && npm run dev`（Vite 监听 `:5173`，将 `/api` 和 `/uploads` 反向代理至 `http://127.0.0.1:8765`）。

---

## 2. SQLite 并发与可靠性配置

由于日常存在「前端界面操作 + 后台 Python 脚本/Agent 并发调 API」的场景，数据库连接初始化必须显式开启 WAL 模式与锁等待超时：

```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;
```

- **WAL 模式**：读写并发互不阻塞，前端频繁刷新视图时不会影响后台脚本写评论或改状态。
- **`busy_timeout = 5000`**：写操作短时竞争时自动等待最多 5 秒，避免直接抛出 `database is locked`。
- **`foreign_keys = ON`**：确保项目删除、任务删除等级联约束由数据库层严格兜底。

---

## 3. 数据库 ER 关系图

```mermaid
erDiagram
    PROJECTS ||--o{ STATES : "has"
    PROJECTS ||--o{ LABELS : "has"
    PROJECTS ||--o{ ISSUES : "contains"
    PROJECTS ||--o{ PROJECT_VIEWS : "saves"
    STATES ||--o{ ISSUES : "categorizes"
    MEMBERS ||--o{ ISSUES : "assigned_to"
    ISSUES ||--o{ ISSUES : "parent_of"
    ISSUES ||--o{ ISSUE_LABELS : "tagged_with"
    LABELS ||--o{ ISSUE_LABELS : "applied_to"
    ISSUES ||--o{ ISSUE_RELATIONS : "source"
    ISSUES ||--o{ ISSUE_RELATIONS : "target"
    ISSUES ||--o{ ISSUE_ACTIVITIES : "logs"

    PROJECTS {
        text id PK
        text identifier UK
        text name
        int next_seq
    }
    STATES {
        text id PK
        text project_id FK
        text name
        text state_group
        real position
    }
    ISSUES {
        text id PK
        text project_id FK
        int seq_id
        text issue_key UK
        text state_id FK
        text priority
        text assignee_id FK
        text parent_id FK
        text due_date
        real sort_order
    }
    ISSUE_ACTIVITIES {
        text id PK
        text issue_id FK
        text activity_type
        text actor
        int is_api
    }
    PROJECT_VIEWS {
        text id PK
        text project_id FK
        text name
        text layout
        text sort_by
        text filters_json
    }
```

---

## 4. 完整建表 DDL（SQLite）

应用启动时以幂等 `CREATE TABLE IF NOT EXISTS` 执行初始化，不引入重量级迁移框架：

```sql
-- 1. 系统元数据（记录首次初始化状态与 schema 版本）
CREATE TABLE IF NOT EXISTS app_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- 2. 成员名录（免登录指派体系）
CREATE TABLE IF NOT EXISTS members (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL UNIQUE,
    role       TEXT NOT NULL DEFAULT '',
    color      TEXT NOT NULL DEFAULT '#3b82f6',
    created_at TEXT NOT NULL
);

-- 3. 项目表
CREATE TABLE IF NOT EXISTS projects (
    id          TEXT PRIMARY KEY,
    identifier  TEXT NOT NULL UNIQUE, -- 2~6 位大写字母/数字，如 CORE
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    next_seq    INTEGER NOT NULL DEFAULT 1,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

-- 4. 双层状态表（固定 5 大状态组 + 项目自定义子状态）
CREATE TABLE IF NOT EXISTS states (
    id          TEXT PRIMARY KEY,
    project_id  TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    state_group TEXT NOT NULL CHECK (
        state_group IN ('backlog', 'unstarted', 'started', 'completed', 'cancelled')
    ),
    color       TEXT NOT NULL DEFAULT '#64748b',
    position    REAL NOT NULL DEFAULT 100.0,
    created_at  TEXT NOT NULL,
    UNIQUE (project_id, name)
);
CREATE INDEX IF NOT EXISTS idx_states_project_pos ON states(project_id, position);

-- 5. 项目标签表
CREATE TABLE IF NOT EXISTS labels (
    id         TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    color      TEXT NOT NULL DEFAULT '#3b82f6',
    created_at TEXT NOT NULL,
    UNIQUE (project_id, name)
);

-- 6. 工作项（Issue）核心表
CREATE TABLE IF NOT EXISTS issues (
    id          TEXT PRIMARY KEY,
    project_id  TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    seq_id      INTEGER NOT NULL,
    issue_key   TEXT NOT NULL UNIQUE, -- 如 CORE-12
    title       TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '', -- 纯 Markdown 文本
    state_id    TEXT NOT NULL REFERENCES states(id) ON DELETE RESTRICT,
    priority    TEXT NOT NULL DEFAULT 'none' CHECK (
        priority IN ('urgent', 'high', 'medium', 'low', 'none')
    ),
    assignee_id TEXT REFERENCES members(id) ON DELETE SET NULL,
    due_date    TEXT, -- ISO 日期 YYYY-MM-DD，可为空
    parent_id   TEXT REFERENCES issues(id) ON DELETE SET NULL,
    sort_order  REAL NOT NULL DEFAULT 1000.0,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    UNIQUE (project_id, seq_id)
);
CREATE INDEX IF NOT EXISTS idx_issues_project_state_order ON issues(project_id, state_id, sort_order);
CREATE INDEX IF NOT EXISTS idx_issues_parent ON issues(parent_id);
CREATE INDEX IF NOT EXISTS idx_issues_assignee ON issues(assignee_id);
CREATE INDEX IF NOT EXISTS idx_issues_due_date ON issues(due_date);

-- 7. 任务与标签多对多关联表
CREATE TABLE IF NOT EXISTS issue_labels (
    issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    label_id TEXT NOT NULL REFERENCES labels(id) ON DELETE CASCADE,
    PRIMARY KEY (issue_id, label_id)
);

-- 8. 横向任务关联表（规范化存储，消除双向重复）
CREATE TABLE IF NOT EXISTS issue_relations (
    id              TEXT PRIMARY KEY,
    source_issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    target_issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    relation_type   TEXT NOT NULL CHECK (relation_type IN ('blocks', 'relates_to')),
    created_at      TEXT NOT NULL,
    CHECK (source_issue_id <> target_issue_id),
    UNIQUE (source_issue_id, target_issue_id)
);
CREATE INDEX IF NOT EXISTS idx_relations_target ON issue_relations(target_issue_id);

-- 9. 评论与字段变更统一时间线表
CREATE TABLE IF NOT EXISTS issue_activities (
    id            TEXT PRIMARY KEY,
    issue_id      TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    activity_type TEXT NOT NULL CHECK (activity_type IN ('comment', 'field_change')),
    actor         TEXT NOT NULL,
    is_api        INTEGER NOT NULL DEFAULT 0,
    field_name    TEXT, -- 如 state / priority / assignee / due_date / relation
    old_value     TEXT,
    new_value     TEXT,
    body          TEXT, -- 评论 Markdown 正文或事件可读摘要
    created_at    TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_activities_issue_time ON issue_activities(issue_id, created_at);

-- 10. 项目级自定义视图表
CREATE TABLE IF NOT EXISTS project_views (
    id              TEXT PRIMARY KEY,
    project_id      TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name            TEXT NOT NULL,
    layout          TEXT NOT NULL DEFAULT 'list' CHECK (layout IN ('list', 'kanban')),
    sort_by         TEXT NOT NULL DEFAULT 'manual' CHECK (
        sort_by IN ('manual', 'priority', 'due_date', 'updated_at')
    ),
    show_sub_issues INTEGER NOT NULL DEFAULT 1,
    filters_json    TEXT NOT NULL DEFAULT '{}',
    position        REAL NOT NULL DEFAULT 100.0,
    created_at      TEXT NOT NULL
);
```

---

## 5. 核心数据一致性不变式

1. **任务编号原子递增**：创建 Issue 时必须在 `BEGIN IMMEDIATE` 事务内执行 `UPDATE projects SET next_seq = next_seq + 1 WHERE id = ? RETURNING next_seq - 1, identifier`，保证高并发脚本批量建单时 `CORE-1`、`CORE-2` 绝对连续且无唯一键冲突。
2. **关联方向归一化**：
   - 客户端请求为 `A blocked_by B` 时，服务端统一翻转存为 `(source=B, target=A, relation_type='blocks')`。
   - 请求为 `A relates_to B` 时，按字典序 `min(A,B) -> max(A,B)` 存储，防止 `(A,B)` 与 `(B,A)` 重复插入。
   - 查询任一任务详情时，服务端统一投影输出 `blocks`、`blocked_by`、`relates_to` 三种可读关系。
3. **拖拽排序权重与防精度退化**：
   - 插入两张卡片之间时取中点 `sort_order = (prev_order + next_order) / 2.0`；置顶取 `first_order / 2.0`；置底取 `last_order + 1000.0`。
   - 当检测到相邻卡片差值 `abs(next_order - prev_order) < 1e-5` 时，在事务内对该状态列下所有任务按当前序重新赋值为 `1000.0, 2000.0, 3000.0, ...`。
4. **父子关系防环校验**：更新 `parent_id` 时沿父链向上回溯，禁止指向自身或自身任意后代节点；且父子任务必须同属一个 `project_id`。
5. **状态删除迁移保护**：外键 `state_id` 使用 `ON DELETE RESTRICT`；业务层删除状态接口要求检测关联任务数，若非空则必须提供同项目下的 `fallback_state_id` 先迁移任务再删除，并禁止删除项目内最后一个状态。
6. **幂等演示数据初始化**：仅当 `app_meta` 中不存在 `initial_seed_done` 且 `projects` 表为空时写入默认示例项目，并置 `initial_seed_done = '1'`；之后即使用户删空示例项目，服务重启也不会重复回填。
