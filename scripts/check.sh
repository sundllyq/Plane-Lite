#!/bin/zsh
# 提交前的检查：类型、Rust 测试、界面测试。需要 Rust、Node 和 Chrome，全用临时数据，不碰正式清单。
set -e
cd "${0:A:h}/.."
command -v cargo > /dev/null || { echo "没有找到 cargo。先装 Rust：https://rustup.rs，装好后重新打开终端"; exit 1 }

echo "== 类型"
(cd web && { [[ -d node_modules ]] || npm ci } && npm run -s check && npm run -s build) # 编译主窗口要读 web/dist
echo "== Rust 测试"
cargo test --quiet
echo "== 界面测试"
npm --prefix web run -s test
echo "都过了"
