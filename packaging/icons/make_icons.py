#!/usr/bin/env python3
"""Genera todos los íconos de Surco a partir del logo (necesita Pillow).

El original es `packaging/icons/surco-logo.png` (1024×1024, sin fondo): el
vinilo azul sobre la forma negra irregular. De ahí salen, recortados y
centrados en un cuadrado:

- escritorio: surco-{16..1024}.png, surco.ico (Windows) y surco.icns (macOS);
  la app usa surco-64.png (ventana y bandeja) y surco-256.png (logo adentro);
- Android: mipmap-*/ic_launcher.png, drawable-nodpi/logo.png (entrada) y
  drawable-xxhdpi/ic_notification.png (silueta blanca, como pide Android);
- iPhone: AppIcon (opaco, con el fondo oscuro de la app) e imagen Logo;
- web: favicon.png, img/icono.png, img/logo.png e img/surco-ios.png.

Uso (desde la raíz del repo): python3 packaging/icons/make_icons.py
"""
import os

from PIL import Image

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
SOURCE = os.path.join(ROOT, "packaging", "icons", "surco-logo.png")
# Fondo de los íconos opacos (iPhone): el mismo de la app.
BACKGROUND = (0x0D, 0x10, 0x16)


def square(margin):
    """El logo recortado y centrado en un cuadrado con `margin` (fracción) libre."""
    src = Image.open(SOURCE).convert("RGBA")
    logo = src.crop(src.getchannel("A").getbbox())
    side = round(max(logo.size) / (1 - 2 * margin))
    out = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    out.paste(logo, ((side - logo.width) // 2, (side - logo.height) // 2))
    return out


def sized(img, size):
    return img.resize((size, size), Image.LANCZOS)


def opaque(img, size):
    back = Image.new("RGBA", img.size, BACKGROUND + (255,))
    back.alpha_composite(img)
    return sized(back, size).convert("RGB")


def silhouette(img, size):
    """Silueta blanca para la notificación de Android: la forma llena, con
    las líneas azules del disco caladas para que se reconozca."""
    small = sized(img, size * 4)
    r, g, b, a = small.split()
    px_r, px_b, px_a = r.load(), b.load(), a.load()
    mask = Image.new("L", small.size, 0)
    m = mask.load()
    w, h = small.size
    for y in range(h):
        for x in range(w):
            al = px_a[x, y]
            # Azul claro (líneas y borde) = calado; lo oscuro = lleno.
            blue = max(0, px_b[x, y] - px_r[x, y]) / 255
            m[x, y] = int(al * max(0.0, 1 - blue * 2.2))
    # El borde azul de afuera es parte de la forma: no se cala.
    edge = Image.new("L", small.size, 0)
    e = edge.load()
    for y in range(h):
        for x in range(w):
            if px_a[x, y] > 128:
                # Cerca del borde de la forma (algún vecino transparente).
                for dx, dy in ((-12, 0), (12, 0), (0, -12), (0, 12)):
                    xx, yy = x + dx, y + dy
                    if not (0 <= xx < w and 0 <= yy < h) or px_a[xx, yy] < 128:
                        e[x, y] = 255
                        break
    mask = Image.composite(edge, mask, edge)
    out = Image.new("RGBA", small.size, (255, 255, 255, 0))
    out.putalpha(mask)
    return sized(out, size)


def save(img, *path):
    full = os.path.join(ROOT, *path)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    img.save(full, optimize=True)
    print(os.path.relpath(full, ROOT), img.size)


if __name__ == "__main__":
    # Escritorio y web: casi sin margen (el sistema ya separa los íconos).
    tight = square(0.03)
    icons = ("packaging", "icons")
    for s in (1024, 512, 256, 128, 64, 48, 32, 16):
        save(sized(tight, s), *icons, f"surco-{s}.png")
    big = sized(tight, 1024)
    big.save(os.path.join(ROOT, *icons, "surco.ico"),
             sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
    big.save(os.path.join(ROOT, *icons, "surco.icns"))

    save(sized(tight, 32), "web", "favicon.png")
    save(sized(tight, 256), "web", "img", "icono.png")
    save(sized(tight, 128), "web", "img", "logo.png")

    # Android: ícono clásico (sin fondo) con un poco de aire.
    res = ("android", "app", "src", "main", "res")
    roomy = square(0.06)
    for name, s in (("mdpi", 48), ("hdpi", 72), ("xhdpi", 96), ("xxhdpi", 144), ("xxxhdpi", 192)):
        save(sized(roomy, s), *res, f"mipmap-{name}", "ic_launcher.png")
    save(sized(tight, 512), *res, "drawable-nodpi", "logo.png")
    save(silhouette(square(0.08), 72), *res, "drawable-xxhdpi", "ic_notification.png")

    # iPhone: el ícono no puede tener transparencia; iOS redondea las puntas.
    padded = square(0.14)
    assets = ("ios", "Surco", "Assets.xcassets")
    save(opaque(padded, 1024), *assets, "AppIcon.appiconset", "icon-1024.png")
    save(opaque(padded, 256), "web", "img", "surco-ios.png")
    save(sized(tight, 512), *assets, "Logo.imageset", "logo.png")
