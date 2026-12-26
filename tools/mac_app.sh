#!/bin/sh
# Build FerruMD.app for Macs with Apple and Intel processors. Runs on macOS only.
#
# Usage: tools/mac_app.sh FOLDER
#
# The bundle is signed without an identity: Apple processors run nothing unsigned, but macOS still
# warns when a downloaded copy is started for the first time.
set -eu

app="$1/FerruMD.app"
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
# The oldest system that Rust supports on both processors.
export MACOSX_DEPLOYMENT_TARGET=11.0

for target in aarch64-apple-darwin x86_64-apple-darwin; do
  rustup target add "$target"
  cargo build --release --locked -p ferrumd --target "$target"
done

mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/ferrumd" \
  target/aarch64-apple-darwin/release/ferrumd target/x86_64-apple-darwin/release/ferrumd
cp crates/ferrumd/assets/icon.icns "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<END
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>FerruMD</string>
  <key>CFBundleIdentifier</key><string>io.github.klangme1ster.ferrumd</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleExecutable</key><string>ferrumd</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
END
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
