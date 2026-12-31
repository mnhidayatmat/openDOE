#!/bin/sh
# Makes target/dist/openDOE-VERSION-macos.dmg for Apple silicon and Intel. Build web first.
set -eu
cd "$(dirname "$0")/../.."
[ -f web/dist/index.html ] || { echo "Build web first: cd web && npm ci && npm run build" >&2; exit 1; }
version=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/desktop/Cargo.toml | head -1)
export MACOSX_DEPLOYMENT_TARGET=11.0
dist=target/dist
root=$dist/dmg
app=$root/openDOE.app/Contents
rm -rf "$root"
mkdir -p "$app/MacOS" "$app/Resources"

rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --locked -p opendoe-desktop --target aarch64-apple-darwin --target x86_64-apple-darwin
lipo -create -output "$app/MacOS/openDOE" target/aarch64-apple-darwin/release/opendoe-desktop target/x86_64-apple-darwin/release/opendoe-desktop

cp packaging/macos/icon.icns "$app/Resources/icon.icns"
sed "s/VERSION/$version/" packaging/macos/Info.plist > "$app/Info.plist"
# Ad-hoc signature: Apple silicon refuses programs without any.
codesign --force --sign - "$root/openDOE.app"
codesign --verify --deep --strict "$root/openDOE.app"

ln -s /Applications "$root/Applications"
hdiutil create -quiet -ov -volname openDOE -srcfolder "$root" -format UDZO "$dist/openDOE-$version-macos.dmg"
rm -rf "$root"
echo "$dist/openDOE-$version-macos.dmg"
