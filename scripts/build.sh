#!/bin/zsh
# 编译并打包成 dist/Plane Lite.app。需要先装 Rust 和 Node。
# 加 --link 会把 pl 链接到 ~/.local/bin/pl，指向打包好的 App（先把 App 放到固定的位置再链接）。
set -e
cd "${0:A:h}/.."
APP="dist/Plane Lite.app"

if [[ $1 == --link ]]; then
  [[ -d "/Applications/Plane Lite.app" ]] && APP="/Applications/Plane Lite.app"
  PL="${APP:A}/Contents/MacOS/pl"
  [[ -x $PL ]] || { echo "还没打包，先运行 scripts/build.sh"; exit 1 }
  mkdir -p ~/.local/bin
  [[ -e ~/.local/bin/pl && ! -L ~/.local/bin/pl ]] && { echo "~/.local/bin/pl 已经有别的文件，没有动它"; exit 1 }
  ln -sfn "$PL" ~/.local/bin/pl
  echo "链接好了：~/.local/bin/pl → $PL"
  # macOS 自带一个同名的 /usr/bin/pl，排在前面的话，终端和 Agent 叫到的就是它
  [[ $(command -v pl) == ~/.local/bin/pl ]] || {
    echo "但是现在运行 pl，叫到的是 $(command -v pl)。把下面这行加到 ~/.zshrc 最后，再开一个新终端："
    echo '  export PATH="$HOME/.local/bin:$PATH"'
  }
  exit
fi

(cd web && { [[ -d node_modules ]] || npm ci } && npm run -s check && npm run -s build)
cargo build --release -p pl -p pl-float
cargo build --release -p plane-lite --features production

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
FLOAT="$APP/Contents/Library/Plane Lite Float.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$FLOAT/Contents/MacOS"
cp target/release/plane-lite target/release/pl "$APP/Contents/MacOS/"
cp target/release/pl-float "$FLOAT/Contents/MacOS/"
cp crates/app/icons/icon.icns "$APP/Contents/Resources/"

plist() { # 文件 程序 编号 名字 其余
  cat > "$1/Contents/Info.plist" <<X
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>$2</string>
  <key>CFBundleIdentifier</key><string>$3</string>
  <key>CFBundleName</key><string>$4</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleDevelopmentRegion</key><string>zh_CN</string>
  <key>LSMinimumSystemVersion</key><string>14.5</string>
  <key>NSHighResolutionCapable</key><true/>
  $5
</dict></plist>
X
}
plist "$APP" plane-lite lite.plane.desktop "Plane Lite" "<key>CFBundleIconFile</key><string>icon</string>"
plist "$FLOAT" pl-float lite.plane.float "Plane Lite Float" "<key>LSUIElement</key><true/>"

# 里面的先签，外面的后签
codesign --force --sign - "$FLOAT"
codesign --force --sign - "$APP/Contents/MacOS/pl"
codesign --force --sign - "$APP"
codesign --verify --deep --strict "$APP"
echo "打包好了：$APP（$(du -sh "$APP" | cut -f1 | tr -d ' ')）"
