"""Draws the launcher icons people can pick in Settings (see AppIcon.kt), from the Wavly mark.

    python tools/launcher_icons.py            # writes app/src/main/res/mipmap-*
    python tools/launcher_icons.py preview.png

The mark is read from ic_launcher_foreground.xml, so a new logo only needs this run again.
Needs Pillow and numpy.
"""
import re
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageChops, ImageDraw, ImageFilter

RES = Path(__file__).resolve().parent.parent / "app/src/main/res"
SIZES = {"mdpi": 108, "hdpi": 162, "xhdpi": 216, "xxhdpi": 324, "xxxhdpi": 432}
FULL = 432
S = FULL * 3  # drawn three times as large, then scaled down
PLATE = S * 2 // 3  # the 72 of 108 dp every launcher shows
TOP, BOTTOM = 1 / 6, 5 / 6  # where that begins and ends
ROSE, WHITE = (250, 45, 85), (255, 255, 255)


# ----- the mark -----

def flatten(path):
    """The outline of an absolute M/L/C/A/Z path as points."""
    tokens = re.findall(r"[MLCAZ]|-?\d+(?:\.\d+)?", path)
    points, i, command = [], 0, ""

    def take(n):
        nonlocal i
        i += n
        return [float(t) for t in tokens[i - n:i]]

    while i < len(tokens):
        if tokens[i].isalpha():
            command = tokens[i]
            i += 1
            if command == "Z":
                continue
        x0, y0 = points[-1] if points else (0, 0)
        if command in "ML":
            points.append(tuple(take(2)))
        elif command == "C":
            p = [(x0, y0), *(tuple(take(2)) for _ in range(3))]
            for t in np.linspace(0, 1, 25)[1:]:
                k = ((1 - t) ** 3, 3 * t * (1 - t) ** 2, 3 * t * t * (1 - t), t ** 3)
                points.append(tuple(sum(k[n] * p[n][a] for n in range(4)) for a in (0, 1)))
        elif command == "A":
            r, _, _, large, sweep, x, y = take(7)
            # A circle through both ends; `large` and `sweep` tell which of the two, and which way.
            mx, my, dx, dy = (x0 + x) / 2, (y0 + y) / 2, x - x0, y - y0
            half = np.hypot(dx, dy) / 2
            h = np.sqrt(max(r * r - half * half, 0)) / (half * 2)
            side = 1 if large != sweep else -1
            cx, cy = mx - side * dy * h, my + side * dx * h
            a0, a1 = np.arctan2(y0 - cy, x0 - cx), np.arctan2(y - cy, x - cx)
            if sweep and a1 < a0:
                a1 += 2 * np.pi
            if not sweep and a1 > a0:
                a1 -= 2 * np.pi
            points += [(cx + r * np.cos(a), cy + r * np.sin(a)) for a in np.linspace(a0, a1, 60)[1:]]
    return points


def mark(width):
    """The four parts of the mark as masks, centered and `width` wide. The note comes last."""
    xml = (RES / "drawable/ic_launcher_foreground.xml").read_text(encoding="utf-8")
    parts = [flatten(p) for p in re.findall(r'android:pathData="([^"]+)"', xml)]
    every = np.array([p for part in parts for p in part])
    low, high = every.min(0), every.max(0)
    k, mid = width / (high[0] - low[0]), (low + high) / 2
    masks = []
    for part in parts:
        m = Image.new("L", (S, S))
        ImageDraw.Draw(m).polygon([((x - mid[0]) * k + S / 2, (y - mid[1]) * k + S / 2) for x, y in part], fill=255)
        masks.append(m.filter(ImageFilter.GaussianBlur(0.8)))
    return masks


def seen(masks):
    """What is left of each part under those that lie over it, or their ends would shine through."""
    return [ImageChops.subtract(m, union(masks[n + 1:])) if n + 1 < len(masks) else m for n, m in enumerate(masks)]


def union(masks):
    out = masks[0]
    for m in masks[1:]:
        out = ImageChops.lighter(out, m)
    return out


# ----- drawing -----

def plate(shape):
    y, x = np.mgrid[0:S, 0:S]
    u, v = np.abs(x + 0.5 - S / 2) / (PLATE / 2), np.abs(y + 0.5 - S / 2) / (PLATE / 2)
    n = {"liquid": 5.2, "samsung": 3.6, "pixel": 2.0}[shape]
    d = (u ** n + v ** n) ** (1 / n)
    return Image.fromarray((np.clip((1 - d) * PLATE / 2 + 0.5, 0, 1) * 255).astype("uint8"))


def ramp(*stops, top=0.0, bottom=1.0):
    """A vertical gradient between colors, from `top` to `bottom` of the picture."""
    t = np.clip((np.linspace(0, 1, S) - top) / (bottom - top), 0, 1) * (len(stops) - 1)
    line = np.stack([np.interp(t, range(len(stops)), [c[a] for c in stops]) for a in range(3)], 1)
    return Image.fromarray(np.repeat(line[:, None], S, 1).round().astype("uint8"))


def brand():
    """The gradient of the logo kit: rose from the top left, violet in the far corner."""
    y, x = np.mgrid[0:S, 0:S]
    t = np.clip(((x + y) / (2 * S) - TOP) / (BOTTOM - TOP), 0, 1)
    stops, colors = (0, 0.45, 0.72, 1), ((255, 92, 112), ROSE, (176, 38, 132), (92, 34, 190))
    return Image.fromarray(np.stack([np.interp(t, stops, [c[a] for c in colors]) for a in range(3)], -1).round().astype("uint8"))


def lay(under, mask, paint, alpha=1.0):
    """Puts a color or a picture over `under` where `mask` is."""
    over = (paint if isinstance(paint, Image.Image) else Image.new("RGB", (S, S), paint)).convert("RGBA")
    over.putalpha(mask.point(lambda v: round(v * alpha)))
    return Image.alpha_composite(under, over)


def blur(m, r):
    return m.filter(ImageFilter.GaussianBlur(r))


def moved(m, dx, dy):
    return ImageChops.offset(m, dx, dy)


def edge(m, dx, dy, soft):
    """The rim of `m` that faces the light at (-dx, -dy)."""
    return ImageChops.multiply(blur(ImageChops.subtract(m, moved(m, dx, dy)), soft), m)


def ring(m, width):
    return ImageChops.subtract(m, blur(m, width).point(lambda v: max(0, min(255, (v - 128) * 2))))


EMPTY = Image.new("RGBA", (S, S))


def glass(shape, paint, ink, depth):
    """A pane with a rim of light, and the mark as sheets of glass one over the other."""
    p, parts = plate(shape), mark(PLATE * 0.68)
    out = lay(EMPTY, p, paint)
    out = lay(out, edge(p, 0, 9, 3), WHITE, 0.55)
    out = lay(out, edge(p, 0, -7, 3), WHITE, 0.22)
    out = lay(out, ring(p, 5), WHITE, 0.14)
    whole = union(parts)
    out = lay(out, ImageChops.multiply(blur(moved(whole, 0, 16), 18), p), (0, 0, 0), depth)
    # The sheets further back let more of the pane through.
    for m, part, a in zip(seen(parts), parts, (0.58, 0.72, 0.9, 1.0)):
        out = lay(out, m, ink, a)
        out = lay(out, ImageChops.multiply(edge(part, 0, 6, 2), m), WHITE, 0.6)
        out = lay(out, ImageChops.multiply(edge(part, 0, -5, 2), m), (0, 0, 0), 0.1)
    return out


def neon(shape, glow, tube):
    """A black pane whose rim and mark are lit."""
    p, parts = plate(shape), mark(PLATE * 0.68)
    whole = union(parts)
    out = lay(EMPTY, p, ramp((4, 4, 6), (10, 10, 14), top=TOP, bottom=BOTTOM))
    rim = ring(p, 10)
    for r, a in ((34, 0.75), (14, 0.7)):
        out = lay(out, ImageChops.multiply(blur(rim, r).point(lambda v: min(255, v * 2)), p), glow, a)
    out = lay(out, ring(p, 4), glow, 0.95)
    out = lay(out, edge(p, -10, 10, 3), WHITE, 0.5)
    for r, a in ((46, 0.5), (18, 0.45)):
        out = lay(out, ImageChops.multiply(blur(whole, r), p), glow, a)
    for m, part, a in zip(seen(parts), parts, (0.62, 0.78, 0.94, 1.0)):
        out = lay(out, m, (0, 0, 0), 0.6)
        out = lay(out, m, tube, a)
        out = lay(out, ImageChops.multiply(edge(part, 0, 8, 3), m), WHITE, 0.9)
        out = lay(out, ImageChops.multiply(edge(part, 0, -8, 4), m), glow, 0.55)
    return out


def gloss():
    """The mark in polished black, for a white background."""
    parts = mark(PLATE * 0.72)
    out = lay(EMPTY, blur(moved(union(parts), 0, 14), 14), (0, 0, 0), 0.28)
    for m, light in zip(parts, (96, 66, 34, 26)):
        out = lay(out, m, ramp((light + 26,) * 3, (light,) * 3, (max(light - 16, 6),) * 3, top=0.35, bottom=0.65))
        out = lay(out, edge(m, 0, 9, 3), WHITE, 0.42)
        out = lay(out, edge(m, 0, -5, 2), (0, 0, 0), 0.5)
    return out


def silhouette():
    # What Android tints for themed icons has one color, so the parts differ in alpha.
    out = EMPTY
    for m, a in zip(seen(mark(PLATE * 0.72)), (0.55, 0.75, 1.0, 1.0)):
        out = lay(out, m, WHITE, a)
    return out


def icons():
    spans = dict(top=TOP, bottom=BOTTOM)
    dark = ((34, 34, 38), (12, 12, 15))
    ink = ramp((255, 255, 255), (255, 226, 233), top=0.35, bottom=0.65)
    rose = ramp((255, 92, 124), ROSE, (196, 24, 74), top=0.35, bottom=0.65)
    pale = ramp((255, 255, 255), (238, 238, 242), top=0.35, bottom=0.65)
    looks = {
        "": (brand(), ink, 0.3),
        "_dark": (ramp(*dark, **spans), rose, 0.55),
        "_clear": (ramp((196, 196, 200), (184, 184, 188), **spans), pale, 0.2),
        "_clear_dark": (ramp((122, 122, 126), (110, 110, 114), **spans), pale, 0.28),
    }
    lights = {
        "cyan": ((0, 200, 235), ramp((236, 252, 255), (150, 205, 222), top=0.35, bottom=0.65)),
        "silver": ((150, 150, 172), ramp((250, 250, 255), (176, 176, 196), top=0.35, bottom=0.65)),
        "violet": ((139, 60, 246), ramp((246, 240, 255), (184, 164, 226), top=0.35, bottom=0.65)),
    }
    for shape in ("liquid", "samsung", "pixel"):
        for name, (paint, ink_, depth) in looks.items():
            yield f"ic_{shape}_glass{name}_foreground", glass(shape, paint, ink_, depth)
        for name, (glow, tube) in lights.items():
            prefix = "" if shape == "liquid" else f"{shape}_"
            yield f"ic_{prefix}neon_{name}_foreground", neon(shape, glow, tube)
    yield "ic_monochrome_foreground", gloss()
    yield "ic_glass_monochrome", silhouette()
    # What a launcher shows around the pane, where its own mask is larger.
    for name, (paint, _, _) in looks.items():
        yield f"ic_glass{name}_background", paint.convert("RGBA")


def main():
    made = [(name, im.resize((FULL, FULL), Image.LANCZOS)) for name, im in icons()]
    if len(sys.argv) > 1:
        W = 216
        sheet = Image.new("RGB", (7 * (W + 8), -(-len(made) // 7) * (W + 22)), (92, 92, 102))
        d = ImageDraw.Draw(sheet)
        for k, (name, im) in enumerate(made):
            at = ((k % 7) * (W + 8), (k // 7) * (W + 22) + 16)
            small = im.resize((W, W), Image.LANCZOS)
            if name == "ic_monochrome_foreground":
                sheet.paste((248, 248, 250), (*at, at[0] + W, at[1] + W))
            sheet.paste(small, at, small)
            d.text((at[0], at[1] - 14), name[3:], fill="white")
        sheet.save(sys.argv[1])
        return
    for name, im in made:
        for density, px in SIZES.items():
            out = im.resize((px, px), Image.LANCZOS)
            if name.endswith("background"):
                out = out.convert("RGB")
            target = RES / f"mipmap-{density}" / f"{name}.png"
            assert target.exists(), f"{target} is not an icon of the app"
            out.save(target)
    print(f"{len(made)} icons in {len(SIZES)} sizes")


main()
