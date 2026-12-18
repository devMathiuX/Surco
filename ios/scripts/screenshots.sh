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
  env SIMCTL_CHILD_SURCO_LANG=es "$@" xcrun simctl launch "$DEVICE" "$BUNDLE"
  sleep "${WAIT:-8}"
  xcrun simctl io "$DEVICE" screenshot "$OUT/$name.png"
  echo "Captura: $OUT/$name.png"
}

# EXPERIMENTO (temporal): cuánto tarda AVPlayer en arrancar con cada variante.
command -v ffmpeg >/dev/null || brew install ffmpeg
EXP=$OUT/exp
mkdir -p "$EXP"
ffmpeg -loglevel error -y -f lavfi -i "sine=frequency=440:duration=200" -ac 2 -ar 44100 \
  -c:a aac -b:a 128k -movflags +dash+global_sidx -frag_duration 10000000 -f mp4 "$EXP/fake.m4a"
python3 ios/scripts/exp/variants.py "$EXP/fake.m4a" "$EXP"
ffmpeg -loglevel error -y -i "$EXP/fake.m4a" -c copy -f adts "$EXP/fake.aac"
ffmpeg -loglevel error -y -i "$EXP/fake.m4a" -c copy -movflags +faststart "$EXP/fake-normal.m4a"
DOCS=$(xcrun simctl get_app_container "$DEVICE" "$BUNDLE" data)/Documents
mkdir -p "$DOCS"
cp "$EXP"/fake* "$DOCS/"
exp_test() {
  name=$1; file=$2; shift 2
  xcrun simctl terminate "$DEVICE" "$BUNDLE" 2>/dev/null || true
  rm -f "$DOCS/audio-log.txt"
  env SIMCTL_CHILD_SURCO_LANG=es SIMCTL_CHILD_SURCO_SCREEN=player SIMCTL_CHILD_SURCO_QUERY="cerati" \
    SIMCTL_CHILD_SURCO_FAKE_AUDIO=$file SIMCTL_CHILD_SURCO_FAKE_SPEED=150 "$@" \
    xcrun simctl launch "$DEVICE" "$BUNDLE"
  sleep 40
  xcrun simctl io "$DEVICE" screenshot "$EXP/$name.png"
  cp "$DOCS/audio-log.txt" "$EXP/$name-log.txt" || true
  echo "== $name"; grep -E "cargar|pedido|item " "$EXP/$name-log.txt" | head -12 || true
}
exp_test base fake.m4a
exp_test normal fake-normal.m4a
exp_test mehd fake-mehd.m4a
exp_test mfra fake-mfra.m4a
exp_test ambos fake-ambos.m4a
exp_test adts fake.aac SIMCTL_CHILD_SURCO_FAKE_TYPE=public.aac-audio
exit 0

# Sin internet: la app sin red (un proxy que no existe corta todo lo que
# sale del núcleo). Van primero, con la biblioteca vacía, y se sacan varias
# capturas seguidas porque los avisos se van solos a los pocos segundos.
OFFLINE="SIMCTL_CHILD_HTTPS_PROXY=http://127.0.0.1:9 SIMCTL_CHILD_HTTP_PROXY=http://127.0.0.1:9"
burst() {
  name=$1
  shift
  xcrun simctl terminate "$DEVICE" "$BUNDLE" 2>/dev/null || true
  env SIMCTL_CHILD_SURCO_LANG=es "$@" xcrun simctl launch "$DEVICE" "$BUNDLE"
  for i in 1 2 3 4 5 6 7 8 9 10; do
    sleep 2
    xcrun simctl io "$DEVICE" screenshot "$OUT/$name-$i.png"
  done
  echo "Capturas: $OUT/$name-*.png"
}
burst 00-sin-internet-importar $OFFLINE SIMCTL_CHILD_SURCO_SCREEN=library \
  SIMCTL_CHILD_SURCO_IMPORT="https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M"
burst 00b-sin-internet-buscar $OFFLINE SIMCTL_CHILD_SURCO_SCREEN=search SIMCTL_CHILD_SURCO_QUERY="soda stereo"

# Primero la biblioteca (importa una playlist), después lo demás usa esos datos.
WAIT=25 shot 01-playlist SIMCTL_CHILD_SURCO_SCREEN=playlist \
  SIMCTL_CHILD_SURCO_IMPORT="https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M"
WAIT=30 shot 01b-recomendadas SIMCTL_CHILD_SURCO_SCREEN=playlist SIMCTL_CHILD_SURCO_SCROLL=bottom
WAIT=25 shot 01c-final-con-reproductor SIMCTL_CHILD_SURCO_SCREEN=playlist SIMCTL_CHILD_SURCO_SCROLL=bottom \
  SIMCTL_CHILD_SURCO_PLAY="cerati"
WAIT=8 shot 01d-mover-canciones SIMCTL_CHILD_SURCO_SCREEN=playlist SIMCTL_CHILD_SURCO_REORDER=1
WAIT=6 shot 02-biblioteca SIMCTL_CHILD_SURCO_SCREEN=library
WAIT=6 shot 02b-ordenar-playlists SIMCTL_CHILD_SURCO_SCREEN=library SIMCTL_CHILD_SURCO_ORDER=1
WAIT=14 shot 03-busqueda SIMCTL_CHILD_SURCO_SCREEN=search SIMCTL_CHILD_SURCO_QUERY="soda stereo"
WAIT=20 shot 04-reproductor SIMCTL_CHILD_SURCO_SCREEN=player SIMCTL_CHILD_SURCO_QUERY="cerati"
WAIT=8 shot 05-inicio SIMCTL_CHILD_SURCO_SCREEN=home
# Saludos más largos (para ver que entran): madrugada, noche y tarde en inglés.
WAIT=6 shot 05b-saludo-largo SIMCTL_CHILD_SURCO_SCREEN=home SIMCTL_CHILD_SURCO_GREETING=3:1
WAIT=6 shot 05c-saludo-largo-2 SIMCTL_CHILD_SURCO_SCREEN=home SIMCTL_CHILD_SURCO_GREETING=21:1
WAIT=6 shot 05d-saludo-corto SIMCTL_CHILD_SURCO_SCREEN=home SIMCTL_CHILD_SURCO_GREETING=9:4
WAIT=6 shot 05e-saludo-largo-en SIMCTL_CHILD_SURCO_SCREEN=home SIMCTL_CHILD_SURCO_GREETING=15:2 SIMCTL_CHILD_SURCO_LANG=en
WAIT=6 shot 06-ajustes SIMCTL_CHILD_SURCO_SCREEN=settings
WAIT=6 shot 06c-acento SIMCTL_CHILD_SURCO_SCREEN=settings SIMCTL_CHILD_SURCO_ACCENT=1
WAIT=6 shot 06b-ecualizador SIMCTL_CHILD_SURCO_SCREEN=settings SIMCTL_CHILD_SURCO_EQ=1
WAIT=8 shot 07-vidrio SIMCTL_CHILD_SURCO_SCREEN=home SIMCTL_CHILD_SURCO_THEME=glass
WAIT=10 shot 07b-vidrio-playlist SIMCTL_CHILD_SURCO_SCREEN=playlist SIMCTL_CHILD_SURCO_THEME=glass
WAIT=8 shot 07c-vidrio-biblioteca SIMCTL_CHILD_SURCO_SCREEN=library SIMCTL_CHILD_SURCO_THEME=glass
WAIT=8 shot 07d-brillo-biblioteca SIMCTL_CHILD_SURCO_SCREEN=library SIMCTL_CHILD_SURCO_THEME=glow
WAIT=8 shot 07e-brillo-inicio SIMCTL_CHILD_SURCO_SCREEN=home SIMCTL_CHILD_SURCO_THEME=glow
WAIT=20 shot 08-minimal SIMCTL_CHILD_SURCO_SCREEN=player SIMCTL_CHILD_SURCO_QUERY="spinetta" SIMCTL_CHILD_SURCO_THEME=minimal
WAIT=6 shot 09-brutal-en SIMCTL_CHILD_SURCO_SCREEN=library SIMCTL_CHILD_SURCO_THEME=brutal SIMCTL_CHILD_SURCO_LANG=en

# Prueba de audio: YouTube no le da audio al CI, así que la app sirve un m4a
# fragmentado igual a los de YouTube (pedazos de 10 s, 128 kb/s, 200 s) por
# el mismo camino (AVAssetResourceLoader en pedazos). Suena 100 s y deja
# capturas y el registro (audio-log*.txt) para ver que pasa del minuto.
command -v ffmpeg >/dev/null || brew install ffmpeg
FAKE=$OUT/../fake-audio.m4a
ffmpeg -loglevel error -y -f lavfi -i "sine=frequency=440:duration=200" -ac 2 -ar 44100 \
  -c:a aac -b:a 128k -movflags +dash+global_sidx -frag_duration 10000000 -f mp4 "$FAKE"
DOCS=$(xcrun simctl get_app_container "$DEVICE" "$BUNDLE" data)/Documents
mkdir -p "$DOCS"
cp "$FAKE" "$DOCS/fake-audio.m4a"
audio_test() {
  name=$1
  shift
  xcrun simctl terminate "$DEVICE" "$BUNDLE" 2>/dev/null || true
  rm -f "$DOCS/audio-log.txt"
  env SIMCTL_CHILD_SURCO_LANG=es SIMCTL_CHILD_SURCO_SCREEN=player SIMCTL_CHILD_SURCO_QUERY="cerati" \
    SIMCTL_CHILD_SURCO_FAKE_AUDIO=fake-audio.m4a "$@" \
    xcrun simctl launch "$DEVICE" "$BUNDLE"
  for i in 1 2 3 4 5 6 7 8 9 10; do
    sleep 10
    xcrun simctl io "$DEVICE" screenshot "$OUT/$name-$((i * 10))s.png"
  done
  cp "$DOCS/audio-log.txt" "$OUT/$name-log.txt" || echo "sin registro de audio"
  echo "Prueba de audio: $OUT/$name-*"
}
audio_test 10-audio
audio_test 10b-audio-transicion SIMCTL_CHILD_SURCO_CROSSFADE=6
audio_test 10c-audio-lento SIMCTL_CHILD_SURCO_FAKE_SPEED=150
