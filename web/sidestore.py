"""Escribe la fuente de SideStore/AltStore de Surco con el IPA del último Release.

    python3 web/sidestore.py <release.json> <url-base> <salida.json>

Con la fuente agregada en SideStore (o AltStore), el iPhone ve cada versión
nueva y la instala desde la app, sin bajar el IPA a mano. Si el Release no
trae IPA no escribe nada (y la fuente publicada queda como estaba).
"""
import json
import re
import sys

rel_path, base_url, out_path = sys.argv[1], sys.argv[2].rstrip("/"), sys.argv[3]
rel = json.load(open(rel_path, encoding="utf-8"))

ipa = next((a for a in rel.get("assets", []) if re.search(r"-ios\.ipa$", a["name"], re.I)), None)
if not ipa:
    print("sidestore.json: el Release no trae IPA, no se toca")
    sys.exit(0)

version = str(rel.get("tag_name", "")).removeprefix("v")
date = rel.get("published_at") or ""
notes = f"Surco {version}. Notas de la versión: {rel.get('html_url', '')}"
description = (
    "Reproductor de música gratis y sin publicidad: importá tus playlists de "
    "Spotify y YouTube y escuchalas con el audio de YouTube. Temas, cola, "
    "ecualizador de 10 bandas y una cuenta opcional que sincroniza con la PC "
    "y Android."
)

app = {
    "name": "Surco",
    "bundleIdentifier": "io.github.devmathiux.surco",
    "developerName": "devMathiuX",
    "subtitle": "Tu música de Spotify y YouTube, sin publicidad.",
    "localizedDescription": description,
    "iconURL": f"{base_url}/img/surco-ios.png?v=3",
    "tintColor": "4C7EF3",
    "category": "entertainment",
    "screenshots": [f"{base_url}/img/ios-{n}.jpg" for n in ("inicio", "playlist", "busqueda", "vidrio")],
    "versions": [
        {
            "version": version,
            "buildVersion": version,
            "date": date,
            "localizedDescription": notes,
            "downloadURL": ipa["browser_download_url"],
            "size": ipa["size"],
            "minOSVersion": "17.0",
        }
    ],
    # Campos viejos: algunas versiones de SideStore todavía leen estos.
    "version": version,
    "versionDate": date,
    "versionDescription": notes,
    "downloadURL": ipa["browser_download_url"],
    "size": ipa["size"],
    "appPermissions": {
        "entitlements": [],
        "privacy": {},
        "background": ["audio"],
    },
}

source = {
    "name": "Surco",
    "identifier": "io.github.devmathiux.surco.source",
    "subtitle": "La app de Surco para iPhone.",
    "description": description,
    "iconURL": f"{base_url}/img/surco-ios.png?v=3",
    "website": base_url + "/",
    "tintColor": "4C7EF3",
    "apps": [app],
    "news": [],
}

with open(out_path, "w", encoding="utf-8") as f:
    json.dump(source, f, ensure_ascii=False, indent=2)
print(f"sidestore.json: Surco {version} ({ipa['name']})")
