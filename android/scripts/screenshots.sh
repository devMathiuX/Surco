#!/bin/sh
# Abre el APK de prueba en el emulador y guarda capturas de los temas.
#   android/scripts/screenshots.sh <app-x86_64-debug.apk> <carpeta de salida>
# Los extras surco_* solo los lee el APK debug (MainActivity.demo).
set -eu

APK=$1
OUT=$2
PKG=io.github.devmathiux.surco.debug
mkdir -p "$OUT"

adb install -r -g "$APK"
# En castellano, como la usa mathiux (Android 13+).
adb shell cmd locale set-app-locales "$PKG" --locales es-UY || true
# Barra de estado limpia (9:41, batería llena) como en el iPhone.
adb shell settings put global sysui_demo_allowed 1
adb shell am broadcast -a com.android.systemui.demo -e command enter >/dev/null
adb shell am broadcast -a com.android.systemui.demo -e command clock -e hhmm 0941 >/dev/null
adb shell am broadcast -a com.android.systemui.demo -e command battery -e level 100 -e plugged false >/dev/null
adb shell am broadcast -a com.android.systemui.demo -e command notifications -e visible false >/dev/null

shot() {
  name=$1
  wait=$2
  shift 2
  adb shell am force-stop "$PKG"
  adb shell am start -W -n "$PKG/io.github.devmathiux.surco.MainActivity" "$@" >/dev/null
  sleep "$wait"
  adb exec-out screencap -p > "$OUT/$name.png"
  # Si se cerró sola, el error queda junto a las capturas.
  if ! adb shell pidof "$PKG" >/dev/null; then
    echo "La app se cerró en $name"
    adb logcat -d -b crash > "$OUT/$name-error.txt" || true
  fi
  echo "Captura: $OUT/$name.png"
}

LINK=https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M
# Primero se importa la playlist (con el tema oscuro), después cada tema.
shot 00-importar 40 --es surco_screen playlist --es surco_import "$LINK" --es surco_theme dark
for t in glass glow; do
  shot "$t-inicio" 8 --es surco_theme "$t"
  shot "$t-biblioteca" 8 --es surco_theme "$t" --es surco_screen library
  shot "$t-playlist" 20 --es surco_theme "$t" --es surco_screen playlist
done
shot dark-inicio 8 --es surco_theme dark
# Reproductor grande con el menú ⋯ de la canción que suena.
shot dark-reproductor-menu 15 --es surco_theme dark --es surco_screen player
shot glass-reproductor-menu 15 --es surco_theme glass --es surco_screen player
# Cola con portadas y "mover canciones a mano" en la playlist.
shot dark-cola 15 --es surco_theme dark --es surco_screen queue
shot glass-cola 15 --es surco_theme glass --es surco_screen queue
shot dark-mover 20 --es surco_theme dark --es surco_screen reorder
# Arrastrar en la cola: dejar presionada la segunda canción y bajarla.
shot dark-cola-antes 15 --es surco_theme dark --es surco_screen queue
adb shell input motionevent DOWN 540 514
sleep 1.2
for y in 600 700 800 900 1000 1100; do adb shell input motionevent MOVE 540 $y; done
sleep 0.5
adb exec-out screencap -p > "$OUT/dark-cola-arrastrando.png"
adb shell input motionevent UP 540 1100
sleep 2
adb exec-out screencap -p > "$OUT/dark-cola-despues.png"
echo "Capturas: arrastrar en la cola"
