#!/usr/bin/env python3
"""Genera ios/Surco/Strings.swift con los textos de la app de Android
(android/app/src/main/res/values*/strings.xml), así las dos dicen lo mismo.

    python3 ios/scripts/strings.py
"""
import re
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
RES = ROOT / "android/app/src/main/res"


def swift_format(text: str) -> str:
    # %1$s -> %1$@, %s -> %@ (Swift String(format:) con String).
    text = re.sub(r"%(\d+\$)?s", lambda m: f"%{m.group(1) or ''}@", text)
    text = text.replace("\\'", "'").replace('\\"', '"')
    return text.replace("\\", "\\\\").replace('"', '\\"')


def load(lang_dir: str) -> dict:
    out = {}
    root = ET.parse(RES / lang_dir / "strings.xml").getroot()
    for el in root:
        name = el.get("name")
        if el.tag == "string":
            out[name] = swift_format("".join(el.itertext()))
        elif el.tag == "string-array":
            # "nombre.0", "nombre.1"... (en Swift: trList("nombre")).
            for i, item in enumerate(el):
                out[f"{name}.{i}"] = swift_format("".join(item.itertext()))
        elif el.tag == "plurals":
            for item in el:
                out[f"{name}.{item.get('quantity')}"] = swift_format("".join(item.itertext()))
    return out


def table(name: str, values: dict) -> str:
    rows = "\n".join(f'    "{k}": "{v}",' for k, v in sorted(values.items()))
    return f"let {name}: [String: String] = [\n{rows}\n]\n"


es = load("values")
en = load("values-en")
# Textos que solo usa la app de iPhone.
es.update({
    "language": "Idioma",
    "recommended": "Recomendadas",
    "other_recs": "Otras",
    "recs_need_songs": "Las recomendaciones aparecen cuando Surco encuentra en YouTube alguna canción de esta playlist (por ejemplo, al escucharla).",
    "recs_add_songs": "Agregá canciones desde el buscador y acá van a aparecer recomendaciones.",
    "recs_failed": "No pude traer recomendaciones. Probá con Otras.",
    "recs_empty": "No encontré canciones nuevas para recomendar. Probá con Otras.",
    "accent_pick": "Elegí un color",
})
en.update({
    "language": "Language",
    "recommended": "Recommended",
    "other_recs": "Others",
    "recs_need_songs": "Recommendations show up once Surco finds a song from this playlist on YouTube (for example, when you play it).",
    "recs_add_songs": "Add songs from search and recommendations will show up here.",
    "recs_failed": "Couldn't get recommendations. Try Others.",
    "recs_empty": "Found no new songs to recommend. Try Others.",
    "accent_pick": "Pick a color",
})
body = (
    "// Generado por ios/scripts/strings.py desde los textos de Android. No editar a mano.\n\n"
    + table("stringsEs", es)
    + "\n"
    + table("stringsEn", en)
)
(ROOT / "ios/Surco/Strings.swift").write_text(body, encoding="utf-8")
print(f"{len(es)} textos")
