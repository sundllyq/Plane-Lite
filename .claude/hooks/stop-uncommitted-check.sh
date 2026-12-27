#!/usr/bin/env bash
# 一轮结束时，如果还有没提交的改动，就提醒 Agent 按 AGENTS.md 第 2 节收尾。
# 每轮最多提醒一次：提醒过后再停，stop_hook_active 是 true，直接放行，免得没完没了。

input=$(cat)
if printf '%s' "$input" | grep -Eq '"stop_hook_active"[[:space:]]*:[[:space:]]*true'; then
  exit 0
fi

cd "${CLAUDE_PROJECT_DIR:-.}" 2>/dev/null || exit 0
changes=$(git -c core.quotePath=false status --porcelain 2>/dev/null)
[ -z "$changes" ] && exit 0

count=$(printf '%s\n' "$changes" | wc -l | tr -d ' ')
reason="还有 ${count} 处没提交的改动：
$(printf '%s\n' "$changes" | head -10)

按 AGENTS.md 第 2 节收尾：本轮改的，先检查再提交；检查没过，或者不是本轮改的，就不要提交，在回复里说明。"

node -e 'process.stdout.write(JSON.stringify({ decision: "block", reason: process.argv[1] }))' "$reason"
