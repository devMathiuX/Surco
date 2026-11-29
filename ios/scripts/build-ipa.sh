#!/usr/bin/env bash
# Arma el IPA sin firmar de Surco (para SideStore, AltStore o Xcode).
#
#   ios/scripts/build-ipa.sh <salida.ipa>
#
# Necesita el núcleo y el proyecto ya generados (build-core.sh y
# `xcodegen generate`). La versión sale de [workspace.package] en Cargo.toml,
# igual que en la PC y en Android: así SideStore sabe cuándo hay una nueva.
set -euo pipefail

mkdir -p "$(dirname "$1")"
out=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
here=$(cd "$(dirname "$0")/.." && pwd)
version=$(grep -m1 '^version = ' "$here/../Cargo.toml" | cut -d'"' -f2)

cd "$here"
xcodebuild -project Surco.xcodeproj -scheme Surco -configuration Release \
    -sdk iphoneos -destination 'generic/platform=iOS' \
    -derivedDataPath DerivedData CODE_SIGNING_ALLOWED=NO CODE_SIGNING_REQUIRED=NO \
    CODE_SIGN_IDENTITY="" MARKETING_VERSION="$version" CURRENT_PROJECT_VERSION="$version" \
    build > build-ipa.log 2>&1 \
    || { grep -E "error:" -A4 build-ipa.log | head -n 120; exit 1; }
tail -n 5 build-ipa.log

rm -rf build/ipa
mkdir -p build/ipa/Payload
cp -R DerivedData/Build/Products/Release-iphoneos/Surco.app build/ipa/Payload/
/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' build/ipa/Payload/Surco.app/Info.plist
rm -f "$out"
(cd build/ipa && zip -qry "$out" Payload)
ls -lh "$out"
