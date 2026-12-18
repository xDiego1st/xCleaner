#!/usr/bin/env bash
set -euo pipefail

PROJECT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CLEAN_BUILD=0
for arg in "$@"; do
  if [ "$arg" = "--clean-build" ]; then
    CLEAN_BUILD=1
  fi
done

# Ensure Rust and Herd NVM Node are on PATH
export PATH="$HOME/.cargo/bin:$PATH"
NODE_BIN=$(ls -d "$HOME/Library/Application Support/Herd/config/nvm/versions/node"/v22*/bin "$HOME/Library/Application Support/Herd/config/nvm/versions/node"/v24*/bin 2>/dev/null | head -n 1 || true)
if [ -n "$NODE_BIN" ]; then
  export PATH="$NODE_BIN:$PATH"
fi

echo "[xCleaner] 1/5 Building React/TS frontend (ui/dist)..."
cd "$PROJECT_DIR/ui"
if [ ! -d node_modules ]; then
  npm install --no-audit --no-fund
fi
npm run build

echo "[xCleaner] 2/5 Running Cargo tests & Clippy..."
cd "$PROJECT_DIR"
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

echo "[xCleaner] 3/5 Building optimized release binaries (xcleaner CLI + xCleaner macOS App with embedded UI)..."
cargo build --release -p xcleaner-cli
cargo build --release -p xcleaner-app --features custom-protocol

echo "[xCleaner] 4/5 Installing CLI (~/.local/bin/xcleaner) & macOS App (/Applications/xCleaner.app)..."
pkill -x xCleaner 2>/dev/null || true
sleep 0.5
mkdir -p "$HOME/.local/bin"
cp -f "$PROJECT_DIR/target/release/xcleaner" "$HOME/.local/bin/xcleaner"
chmod 755 "$HOME/.local/bin/xcleaner"

APP_BUNDLE="/Applications/xCleaner.app"
rm -rf "$APP_BUNDLE"
mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources"
cp -f "$PROJECT_DIR/target/release/xcleaner-app" "$APP_BUNDLE/Contents/MacOS/xCleaner"
chmod 755 "$APP_BUNDLE/Contents/MacOS/xCleaner"
cp -f "$PROJECT_DIR/src-tauri/icons/icon.icns" "$APP_BUNDLE/Contents/Resources/icon.icns"

cat > "$APP_BUNDLE/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>xCleaner</string>
    <key>CFBundleDisplayName</key>
    <string>xCleaner</string>
    <key>CFBundleIdentifier</key>
    <string>dev.xcleaner.app</string>
    <key>CFBundleVersion</key>
    <string>0.1.0</string>
    <key>CFBundleShortVersionString</key>
    <string>0.1.0</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleExecutable</key>
    <string>xCleaner</string>
    <key>CFBundleIconFile</key>
    <string>icon.icns</string>
    <key>LSMinimumSystemVersion</key>
    <string>12.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.utilities</string>
</dict>
</plist>
PLIST

plutil -lint "$APP_BUNDLE/Contents/Info.plist"
codesign --force --deep --sign - "$APP_BUNDLE"

echo "[xCleaner] Installed footprint:"
du -sh "$APP_BUNDLE" "$HOME/.local/bin/xcleaner"

if [ "$CLEAN_BUILD" -eq 1 ]; then
  echo "[xCleaner] 5/5 Cleaning intermediate Rust build artifacts (cargo clean) to reclaim disk space..."
  cargo clean
fi

echo "[xCleaner] Done!"
df -h /System/Volumes/Data
