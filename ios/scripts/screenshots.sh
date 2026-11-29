#!/bin/sh
# Abre la app en un simulador de iPhone y guarda capturas.
#   ios/scripts/screenshots.sh <Surco.app> <carpeta de salida>
# Cada captura es "nombre:variables" (variables de entorno para la app,
# con el prefijo SIMCTL_CHILD_ que simctl le pasa al proceso).
set -eu

APP=$1
OUT=$2
BUNDLE=io.github.devmathiux.surco
mkdir -p "$OUT"

# El iPhone más nuevo que traiga el runner.
DEVICE=$(xcrun simctl list devices available -j | python3 -c '
import json, sys
devs = [d for rt, ds in json.load(sys.stdin)["devices"].items() if "iOS" in rt for d in ds]
pro = [d for d in devs if d["name"].startswith("iPhone") and "Pro" in d["name"] and "Max" not in d["name"]]
print((pro or devs)[-1]["udid"])')
echo "Simulador: $DEVICE"
xcrun simctl boot "$DEVICE" || true
xcrun simctl bootstatus "$DEVICE" -b
xcrun simctl status_bar "$DEVICE" override --time 9:41 --batteryState charged --batteryLevel 100 \
  --cellularBars 4 --wifiBars 3 || true
xcrun simctl install "$DEVICE" "$APP"

shot() {
  name=$1
  shift
  xcrun simctl terminate "$DEVICE" "$BUNDLE" 2>/dev/null || true
  env "$@" xcrun simctl launch "$DEVICE" "$BUNDLE"
  sleep "${WAIT:-8}"
  xcrun simctl io "$DEVICE" screenshot "$OUT/$name.png"
  echo "Captura: $OUT/$name.png"
}

WAIT=12 shot 01-busqueda SIMCTL_CHILD_SURCO_QUERY="soda stereo"
WAIT=25 shot 02-reproductor SIMCTL_CHILD_SURCO_SCREEN=player SIMCTL_CHILD_SURCO_QUERY="soda stereo"
WAIT=20 shot 03-biblioteca SIMCTL_CHILD_SURCO_SCREEN=library \
  SIMCTL_CHILD_SURCO_IMPORT="https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M"
