#!/bin/zsh
# 测 scripts/install.sh：在临时目录里装一遍、更新一遍，再试几种该拦下的。不碰正在用的 App 和清单。
#   test-install.sh dist      dist 里要有打包好的 Plane Lite.app
set -e
cd "${0:A:h}/.."
FROM=${1:-dist}
T=$(mktemp -d)
trap 'kill $(jobs -p) 2> /dev/null; rm -rf "$T"' EXIT
mkdir -p "$T/apps" "$T/home" "$T/releases/latest/download"
export HOME="$T/home" PL_APPS="$T/apps" PL_DATA="$T/data" PL_RELEASES="file://$T/releases" SHELL=/bin/zsh
export PATH="/usr/bin:/bin:/usr/sbin:/sbin:$HOME/.local/bin" # 系统自带的 pl 在前面
unset CLAUDECODE
APP="$T/apps/Plane Lite.app" PL="$HOME/.local/bin/pl"

bad() { echo "✖ $1"; echo "$out"; exit 1 }
install() { out=$(scripts/install.sh "$@" 2>&1) }
refuses() { # 该说的话 参数……
  local want=$1; shift
  install "$@" && bad "应该拦下：$want"
  [[ $out == *$want* ]] || bad "没说清楚：$want"
  [[ $("$PL" list) == *别丢* ]] || bad "拦下以后，原来的不能用了"
  [[ ! -e "$T/apps/Plane Lite 旧版.app" ]] || bad "留下了旧版"
}

(cd $FROM && ditto -c -k --keepParent "Plane Lite.app" "$T/releases/latest/download/Plane-Lite.zip")
(cd "$T/releases/latest/download" && shasum -a 256 Plane-Lite.zip > Plane-Lite.zip.sha256)

install || bad "第一次装"
[[ $out == *装好了* && $out == *最后加了一行* ]] || bad "第一次装的说明"
"$PL" add '别丢' > /dev/null || bad "装好的 pl 不能用"
[[ $(zsh -ic 'whence -p pl' 2> /dev/null) == $PL ]] || bad "新终端叫到的不是这个 pl"
echo "✔ 从安装包装好，新终端能找到 pl"

install --from $FROM || bad "更新"
[[ $out == *更新好了* && $("$PL" list) == *别丢* ]] || bad "更新以后清单变了"
[[ -f $(echo "$T"/data/backups/before-update-*/plane.db) ]] || bad "更新前没有备份"
[[ $(grep -c '.local/bin' "$HOME/.zshrc") == 1 ]] || bad "终端设置里重复加了"
echo "✔ 更新前先备份，清单不变"

(exec -a "$APP/Contents/Library/Plane Lite Float.app/Contents/MacOS/pl-float" sleep 60) & sleep 0.3
install --from $FROM || bad "浮窗开着时更新"
pgrep -f "^$APP/Contents/Library" > /dev/null && bad "旧的浮窗还在"
echo "✔ 浮窗开着时，先退出再换"

(exec -a "$APP/Contents/MacOS/plane-lite" sleep 60) & sleep 0.3
refuses 主窗口开着 --from $FROM
kill $!; wait $! 2> /dev/null || true
echo "✔ 主窗口开着时不换"

mv "$APP" "$T/apps/Plane Lite 旧版.app"
install --from $FROM && [[ $("$PL" list) == *别丢* && ! -e "$T/apps/Plane Lite 旧版.app" ]] || bad "上次断在一半，没接上"
echo "✔ 上次换到一半断了，能接着换"

echo 坏了 >> "$T/releases/latest/download/Plane-Lite.zip"
refuses 不完整
rm "$T/releases/latest/download/Plane-Lite.zip"
refuses 下载不了
plutil -replace CFBundleShortVersionString -string 99.0.0 "$APP/Contents/Info.plist"
refuses "比" --from $FROM
echo "✔ 安装包坏了、下载不了、已经装了更新的，都不动原来的"
echo "安装测试都过了"
