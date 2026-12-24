# 03 · REST API 接口规范与脚本 / AI Agent 直连协议

## 1. 核心设计约定

1. **人类可读编号优先寻址**：
   - 所有单任务路由 `/api/issues/{issue_ref}` 同时支持传入可读编号（如 `CORE-12`，不区分大小写，自动转大写）与内部主键 `id`。
   - 所有单项目路由 `/api/projects/{project_ref}` 同时支持项目前缀（如 `CORE`）与内部主键 `id`。
2. **操作人署名协议（`actor`）**：
   - 免登录模式下，写接口支持通过 HTTP Header `X-Actor-Name` 或 JSON 请求体中的可选字段 `actor` 传递操作人署名（Body 优先级高于 Header，均未传时默认记为 `"System"`）。
   - 若请求带 Header `X-Actor-Source: api` 或请求体显式传 `is_api: true`（或未匹配 UI 成员名录的外部署名），时间线记录自动标记 `is_api = 1`，前端展示 `API` 徽标。
3. **语义化状态与标签写入（面向脚本优化）**：
   - `POST /api/projects/{project_ref}/issues` 与 `PATCH /api/issues/{issue_ref}` 除接受 `state_id` / `assignee_id` / `label_ids` 外，还支持直接传入语义字段 `state_name`（如 `"回测验证"`）、`assignee_name`（如 `"陈工"`）与 `label_names`（如 `["算法模型", "Agent协同"]`）。脚本无需先查一遍 ID 映射即可单次请求完成状态流转。
4. **统一错误响应格式**：
   - 所有 4xx/5xx 均返回 `{"detail": "错误说明", "code": "ERROR_CODE"}`；常见错误码：`NOT_FOUND`、`DUPLICATE_IDENTIFIER`、`INVALID_STATE_TRANSITION`、`CYCLE_DETECTED`、`LAST_STATE_FORBIDDEN`。

---

## 2. 端点清单

### 2.1 成员名录（Members）

| 方法 | 路径 | 说明 |
| :--- | :--- | :--- |
| `GET` | `/api/members` | 获取全部成员列表 |
| `POST` | `/api/members` | 新增成员（`name`, `role`, `color`） |
| `PATCH` | `/api/members/{member_id}` | 修改成员姓名、角色备注或标识色 |
| `DELETE` | `/api/members/{member_id}` | 移除成员（关联任务的 `assignee_id` 自动置空） |

### 2.2 项目、双层状态、标签与视图（Projects）

| 方法 | 路径 | 说明 |
| :--- | :--- | :--- |
| `GET` | `/api/projects` | 获取项目列表（附带每个项目的任务总数与各状态组计数） |
| `POST` | `/api/projects` | 新建项目（`name`, `identifier`, `description`），自动初始化 5 组默认状态 |
| `GET` | `/api/projects/{project_ref}` | 获取项目详情（含 `states`, `labels`, `views`） |
| `PATCH` | `/api/projects/{project_ref}` | 修改项目名称或简介 |
| `DELETE` | `/api/projects/{project_ref}` | 级联删除项目及其全部任务、状态、标签与视图 |
| `POST` | `/api/projects/{project_ref}/states` | 在指定 `state_group` 下新增子状态 |
| `PATCH` | `/api/projects/{project_ref}/states/{state_id}` | 修改子状态名称、颜色或排序权重 `position` |
| `DELETE` | `/api/projects/{project_ref}/states/{state_id}` | 删除子状态（Body 可选 `fallback_state_id` 迁移原任务） |
| `POST` | `/api/projects/{project_ref}/labels` | 新增项目标签（`name`, `color`） |
| `DELETE` | `/api/projects/{project_ref}/labels/{label_id}` | 删除项目标签 |
| `POST` | `/api/projects/{project_ref}/views` | 保存项目自定义视图（`name`, `layout`, `sort_by`, `show_sub_issues`, `filters`） |
| `PATCH` | `/api/projects/{project_ref}/views/{view_id}` | 更新自定义视图名称或筛选配置 |
| `DELETE` | `/api/projects/{project_ref}/views/{view_id}` | 删除自定义视图 |

### 2.3 工作项与全局搜索（Issues & Search）

| 方法 | 路径 | 说明 |
| :--- | :--- | :--- |
| `GET` | `/api/projects/{project_ref}/issues` | 查询项目下任务列表，支持多维过滤与排序 |
| `POST` | `/api/projects/{project_ref}/issues` | 创建任务或子任务（可选传 `parent_ref` 如 `"CORE-1"`） |
| `GET` | `/api/issues/{issue_ref}` | 获取任务完整详情（含父摘要、子任务列表与完成统计、双向关联与完整时间线） |
| `PATCH` | `/api/issues/{issue_ref}` | 部分更新字段、拖拽更新 `state_id` + `sort_order`，自动记录 `field_change` 时间线 |
| `DELETE` | `/api/issues/{issue_ref}` | 删除任务（子任务的 `parent_id` 自动置空，横向关联级联清除） |
| `GET` | `/api/search?q=...` | 全局命令面板检索（跨项目匹配任务编号、标题、Markdown 正文与项目名） |

#### `GET /api/projects/{project_ref}/issues` 查询参数

- `state_id`：单个或多个状态 ID（逗号分隔）
- `state_group`：按顶层状态组过滤（如 `started`）
- `priority`：`urgent` / `high` / `medium` / `low` / `none`
- `assignee_id`：成员 ID 或 `__unassigned__`
- `label_id`：项目标签 ID
- `due`：`overdue`（已逾期）/ `soon`（3 天内到期）/ `has_due`
- `q`：编号、标题或正文关键词模糊匹配
- `include_sub_issues`：`true`（默认）或 `false`（仅返回顶层任务）
- `sort_by`：`manual`（默认）/ `priority` / `due_date` / `updated_at`

### 2.4 评论、横向关联与附件上传

| 方法 | 路径 | 说明 |
| :--- | :--- | :--- |
| `POST` | `/api/issues/{issue_ref}/comments` | 发表 Markdown 评论（`body`, 可选 `actor`, `is_api`） |
| `DELETE` | `/api/comments/{activity_id}` | 删除指定评论 |
| `POST` | `/api/issues/{issue_ref}/relations` | 添加关联（`target_ref`: `"CORE-6"`, `relation_type`: `"blocks" \| "blocked_by" \| "relates_to"`） |
| `DELETE` | `/api/relations/{relation_id}` | 移除指定横向关联 |
| `POST` | `/api/uploads` | `multipart/form-data` 上传截图或附件，返回本地访问 URL 与 Markdown 插入片段 |

---

## 3. 核心请求与响应示例

### 3.1 获取单个任务详情：`GET /api/issues/CORE-3`

```json
{
  "id": "iss_c3",
  "project_id": "p_core",
  "project_identifier": "CORE",
  "seq_id": 3,
  "issue_key": "CORE-3",
  "title": "15分钟滚动窗口尖峰负荷突增的裕度惩罚项校准",
  "description": "针对预测误差超过 12% 的偶发大功率启动场景...",
  "state": {
    "id": "st_core_4",
    "name": "回测验证",
    "state_group": "started",
    "color": "#8b5cf6"
  },
  "priority": "urgent",
  "assignee": {
    "id": "m_chen",
    "name": "陈工",
    "color": "#059669"
  },
  "due_date": "2026-12-24",
  "is_overdue": false,
  "labels": [
    { "id": "lb_c1", "name": "算法模型", "color": "#3b82f6" },
    { "id": "lb_c5", "name": "Agent协同", "color": "#10b981" }
  ],
  "parent": {
    "id": "iss_c1",
    "issue_key": "CORE-1",
    "title": "两部制电价下月度最大需量（MD）动态阈值寻优"
  },
  "sub_issues": [],
  "sub_issue_summary": { "total": 0, "completed": 0 },
  "relations": [
    {
      "id": "rel_1",
      "relation_type": "blocks",
      "issue": {
        "id": "iss_c4",
        "issue_key": "CORE-4",
        "title": "边缘端通信断连 30min 降级本地需量兜底联调"
      }
    }
  ],
  "activities": [
    {
      "id": "act_4",
      "activity_type": "field_change",
      "actor": "陈工",
      "is_api": false,
      "field_name": "state",
      "old_value": "开发中",
      "new_value": "回测验证",
      "body": "将状态从 开发中 改为 回测验证",
      "created_at": "2026-12-22T16:05:00Z"
    }
  ],
  "sort_order": 1000.0,
  "updated_at": "2026-12-23T08:40:00Z"
}
```

### 3.2 剪贴板粘贴图片上传：`POST /api/uploads`

- **限制规则**：允许常见图片及文档后缀（`.png`, `.jpg`, `.jpeg`, `.webp`, `.gif`, `.svg`, `.pdf`, `.csv`, `.txt`, `.log`），单文件上限默认 `10 MB`；文件名由服务端重写为 `<uuid>.<ext>` 防止路径穿越。
- **响应**：

```json
{
  "filename": "pasted-image.png",
  "url": "/uploads/2026-12/8a91f3e2c4b0.png",
  "markdown": "![pasted-image.png](/uploads/2026-12/8a91f3e2c4b0.png)",
  "size_bytes": 48291
}
```

---

## 4. Python 脚本 / AI Agent 闭环调用示例

以下示例展示自动化回测脚本完成后，直接通过人类可读编号 `CORE-3` 贴入 Markdown 指标对比表并推进状态：

```python
import httpx

BASE_URL = "http://127.0.0.1:8765"
HEADERS = {"X-Actor-Name": "Backtest-Agent", "X-Actor-Source": "api"}

report_md = """
已完成 30 天高负荷园区滚动回测：

| 策略版本 | 月度最高需量 (kW) | 套利净收益 (元) | 求解耗时 P95 |
| --- | --- | --- | --- |
| Baseline v2.1 | 1,264 | 48,210 | 0.42s |
| New Margin v2.2 | 1,192 (-5.7%) | 51,040 (+5.9%) | 0.46s |
""".strip()

with httpx.Client(base_url=BASE_URL, headers=HEADERS, timeout=10.0) as client:
    # 1. 回写回测结论评论
    client.post("/api/issues/CORE-3/comments", json={"body": report_md}).raise_for_status()

    # 2. 按状态名称直接推进任务状态（无需预查 state_id）
    resp = client.patch(
        "/api/issues/CORE-3",
        json={"state_name": "回测验证", "actor": "Backtest-Agent"},
    )
    resp.raise_for_status()
    print("Updated:", resp.json()["issue_key"], "->", resp.json()["state"]["name"])
```
