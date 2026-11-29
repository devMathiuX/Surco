#!/bin/sh
# Compila el núcleo de Surco (crates/mobile) para iPhone y para el simulador,
# genera los enlaces de Swift con UniFFI y arma ios/build/SurcoCore.xcframework.
# Corre en macOS (Xcode + rustup con aarch64-apple-ios y aarch64-apple-ios-sim).
#
#   ios/scripts/build-core.sh            # release
#   PROFILE=debug ios/scripts/build-core.sh
set -eu

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
OUT="$ROOT/ios/build"
PROFILE=${PROFILE:-release}
cd "$ROOT"

flag=""
[ "$PROFILE" = release ] && flag="--release"

export IPHONEOS_DEPLOYMENT_TARGET=17.0
for target in aarch64-apple-ios aarch64-apple-ios-sim; do
  cargo build -p surco-mobile --lib $flag --target "$target"
done

# El bindgen lee los metadatos de una biblioteca sin "strip": la del host en debug.
cargo build -p surco-mobile --lib
rm -rf "$OUT"
mkdir -p "$OUT/generated" "$OUT/headers"
cargo run -q -p surco-mobile --features cli --bin uniffi-bindgen -- generate \
  --library target/debug/libsurco_mobile.dylib --language swift \
  --out-dir "$OUT/generated"

cp "$OUT/generated/SurcoCoreFFI.h" "$OUT/headers/"
cp "$OUT/generated/SurcoCoreFFI.modulemap" "$OUT/headers/module.modulemap"

xcodebuild -create-xcframework \
  -library "target/aarch64-apple-ios/$PROFILE/libsurco_mobile.a" -headers "$OUT/headers" \
  -library "target/aarch64-apple-ios-sim/$PROFILE/libsurco_mobile.a" -headers "$OUT/headers" \
  -output "$OUT/SurcoCore.xcframework"

echo "Listo: $OUT/SurcoCore.xcframework y $OUT/generated/SurcoCore.swift"
