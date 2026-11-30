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
es.update({"language": "Idioma"})
en.update({"language": "Language"})
body = (
    "// Generado por ios/scripts/strings.py desde los textos de Android. No editar a mano.\n\n"
    + table("stringsEs", es)
    + "\n"
    + table("stringsEn", en)
)
(ROOT / "ios/Surco/Strings.swift").write_text(body, encoding="utf-8")
print(f"{len(es)} textos")
