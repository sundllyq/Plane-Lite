#!/bin/zsh
# 发一版到 GitHub，别的 Mac 用 scripts/install.sh 装。需要 Rust、Node、Chrome 和登录好的 gh。
#   release.sh             检查、打包、试装，只准备好，不发
#   release.sh --publish   都过了就打 tag 并发出去。要先问本人
set -e
cd "${0:A:h}/.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
TAG=v$VERSION
[[ $(plutil -extract version raw crates/app/tauri.conf.json) == $VERSION ]] || { echo "Cargo.toml 和 tauri.conf.json 的版本号不一样"; exit 1 }

if [[ $1 == --publish ]]; then
  git fetch -q origin main --tags
  [[ -z $(git status --porcelain) && $(git rev-parse HEAD) == $(git rev-parse origin/main) ]] || { echo "只能从最新的 main 发，而且不能有没提交的改动"; exit 1 }
  git rev-parse -q --verify "refs/tags/$TAG" > /dev/null && { echo "$TAG 已经发过了，先改版本号"; exit 1 }
fi

scripts/check.sh
scripts/build.sh
rm -f dist/Plane-Lite.zip dist/Plane-Lite.zip.sha256
(cd dist && ditto -c -k --keepParent "Plane Lite.app" Plane-Lite.zip && shasum -a 256 Plane-Lite.zip > Plane-Lite.zip.sha256)
scripts/test-install.sh dist

[[ $1 == --publish ]] || { echo "$TAG 准备好了：dist/Plane-Lite.zip。还没有发"; exit }
gh release create $TAG dist/Plane-Lite.zip dist/Plane-Lite.zip.sha256 --target $(git rev-parse HEAD) --title $TAG --generate-notes
