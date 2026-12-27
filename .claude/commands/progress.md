---
description: 看 Plane Lite 做到哪了：进行中 / 等本人决定 / 等本人在真机上试 / 推荐的下一步
---

盘点这个项目的开发进度。只读，不改文件，用中文回答。这里说的是开发进度，不是 `pl` 里的清单。

1. 读 `docs/exec-plans/README.md`，再打开 `active/` 里的每个计划，看“步骤与状态”里没做完的。
2. 读 `docs/05-implementation-roadmap.md` 第 3 节没打勾的，和 `docs/01-plane-overview-and-prd.md` 第 6 节还没定的。
3. 用 `git status`、`git log --oneline main..HEAD`、`gh pr list --state open` 看没提交的改动、没合并的提交和 PR。
4. 分四块输出，每块最多 5 条，每条一行，没有就写“无”：
   - **进行中**：计划、分支或 PR，卡在哪一步
   - **等你决定**：每条带推荐和一句理由
   - **等你在真机上试**：怎么试，试到什么算过
   - **推荐的下一步**：前三项，每项一句理由，标明是小改动还是要先写计划
