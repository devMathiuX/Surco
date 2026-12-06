# Solver de yt-dlp (EJS)

`lib.min.js` y `core.min.js` son los scripts de [yt-dlp/ejs](https://github.com/yt-dlp/ejs)
0.9.0 (paquete `yt-dlp-ejs` de PyPI, carpeta `yt_dlp_ejs/yt/solver/`), sin cambios.
Son los mismos que usa yt-dlp en la PC para resolver los desafíos de JavaScript
de YouTube. En el teléfono los corre el motor de JavaScript del sistema (ver
`crates/provider/src/logged.rs`).

Licencias: Unlicense (yt-dlp/ejs). `lib.min.js` trae adentro meriyah (ISC) y
astring (MIT); el texto de cada licencia está al principio del archivo.

Para actualizarlos: `pip download --no-deps yt-dlp-ejs`, abrir el `.whl` (es un
zip) y copiar los dos archivos.
