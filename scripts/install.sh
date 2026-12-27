#!/bin/zsh
# 安装或更新 Plane Lite。不需要 Rust 和 Node，装好的会先备份再换，清单不受影响。
#   install.sh                从 GitHub 下载最新的一版
#   install.sh v0.1.0         指定哪一版
#   install.sh --from 目录    用本机打包好的，例如 --from dist
#   install.sh --link App     只链接命令行 pl
# 测试用 PL_APPS 换掉“应用程序”的位置，这时不会打开 App；PL_RELEASES 换掉下载的地方。
set -e
REPO=sundllyq/Plane-Lite
GUIDE="https://github.com/$REPO/blob/main/docs/getting-started.md"

fail() { echo "没装成：$1" >&2; exit 1 }

# 把 pl 链接到 ~/.local/bin，并让终端先找到它
link() {
  local pl="$1/Contents/MacOS/pl" to=~/.local/bin/pl line='export PATH="$HOME/.local/bin:$PATH"'
  [[ -x $pl ]] || fail "$1 里没有 pl"
  mkdir -p ~/.local/bin
  [[ -e $to && ! -L $to ]] && fail "$to 已经有别的文件，没有动它"
  ln -sfn "$pl" $to
  echo "链接好了：~/.local/bin/pl → $pl"
  # macOS 自带一个同名的 /usr/bin/pl，排在前面的话，终端和 Agent 叫到的就是它
  [[ $(whence -p pl) == $to ]] && return
  if [[ ${SHELL:t} == zsh ]] && ! grep -qsF "$line" ~/.zshrc; then
    print -r -- $'\n# Plane Lite 的命令行 pl\n'"$line" >> ~/.zshrc
    echo "在 ~/.zshrc 最后加了一行，让终端先找到这个 pl。开一个新终端就生效"
  else
    echo "现在运行 pl，叫到的是 $(whence -p pl || echo 空的)。开一个新终端再试；还不对的话，把这行加到终端设置的最后："
    print -r -- "  $line"
  fi
}

# 从 GitHub 下载。私有仓库要先登录 gh，公开的直接下
download() {
  local want=$1 dir=$2 base=${PL_RELEASES:-"https://github.com/$REPO/releases"}
  if [[ -z $PL_RELEASES ]] && command -v gh > /dev/null && gh auth status > /dev/null 2>&1; then
    gh release download $want -R $REPO -p 'Plane-Lite.zip*' -D $dir && return
  else
    [[ -n $want ]] && base+="/download/$want" || base+="/latest/download"
    curl -fsSL "$base/Plane-Lite.zip" -o $dir/Plane-Lite.zip && curl -fsSL "$base/Plane-Lite.zip.sha256" -o $dir/Plane-Lite.zip.sha256 && return
  fi
  fail "下载不了安装包。看看网络；仓库是私有的话，先运行 gh auth login，用有权限的账号登录"
}

version() { plutil -extract CFBundleShortVersionString raw "$1/Contents/Info.plist" }
running() { pgrep -f "^$1" }

main() {
  autoload -Uz is-at-least
  if [[ $1 == --link ]]; then link "${2:A}"; return; fi
  [[ $(sysctl -n hw.optional.arm64 2> /dev/null) == 1 ]] || fail "只支持 Apple 芯片的 Mac"
  is-at-least 14.5 $(sw_vers -productVersion) || fail "要 macOS 14.5 以上，这台是 $(sw_vers -productVersion)"

  local apps=${PL_APPS:-/Applications} data=${PL_DATA:-"$HOME/Library/Application Support/Plane Lite"}
  local app="$apps/Plane Lite.app" old="$apps/Plane Lite 旧版.app" new
  local float="$app/Contents/Library/Plane Lite Float.app"
  [[ -w $apps ]] || fail "没有权限写 $apps，换一个管理员账号再试"
  # 上次换到一半断了：旧版还在，先放回去
  [[ -d $old ]] && { rm -rf "$app"; mv "$old" "$app" }

  if [[ $1 == --from ]]; then
    new="${2:A}/Plane Lite.app"
    [[ -d $new ]] || fail "$2 里没有 Plane Lite.app，先运行 scripts/build.sh"
  else
    echo "正在下载……"
    download "$1" $TMP
    (cd $TMP && shasum -a 256 -c Plane-Lite.zip.sha256 > /dev/null) || fail "下载的安装包不完整，再运行一次"
    ditto -x -k $TMP/Plane-Lite.zip $TMP/new
    new="$TMP/new/Plane Lite.app"
  fi
  codesign --verify --deep --strict "$new" || fail "安装包坏了"
  local v=$(version "$new") was=""

  if [[ -d $app ]]; then
    was=$(version "$app")
    is-at-least $was $v || fail "已经装的 $was 比 $v 新。旧版可能打不开新版的清单，没有换"
    running "$app/Contents/MacOS/plane-lite" > /dev/null && fail "Plane Lite 的主窗口开着，关掉再运行一次"
    if [[ -f $data/plane.db ]]; then
      PL_DATA=$data "$app/Contents/MacOS/pl" backup "$data/backups/before-update-$(date +%Y%m%d-%H%M%S)" || fail "备份没成功，没有换"
    fi
    local pid=$(running "$float/Contents/MacOS/pl-float")
    if [[ -n $pid ]]; then
      kill ${=pid}
      for _ in {1..25}; do running "$float/Contents/MacOS/pl-float" > /dev/null || break; sleep 0.2; done
      running "$float/Contents/MacOS/pl-float" > /dev/null && fail "浮窗没有退出。在菜单栏图标里点“退出浮窗”，再运行一次"
    fi
    mv "$app" "$old" # 换成功了才删
  fi
  if ! ditto "$new" "$app"; then
    rm -rf "$app"
    [[ -n $was ]] && mv "$old" "$app" && [[ -n $pid && -z $PL_APPS ]] && open -g "$float"
    fail "复制到 $apps 时出错，原来的没有变"
  fi

  rm -rf "$old"
  [[ -n $was ]] && echo "更新好了：$was → $v" || echo "装好了：$v"
  link "$app"
  if [[ -z $PL_APPS ]]; then
    [[ -n $was ]] && open -g "$float" || open "$app"
  fi
  [[ -n $was ]] || echo "按 ⌥空格 就能记一件。接着看怎么用：$GUIDE"
}

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
# 全部读完再开始，下载到一半断了也不会只跑半截
main "$@" < /dev/null
