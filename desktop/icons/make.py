#!/usr/bin/env python3
"""Draws the icons of the app and of its project files: the contour lines of an island, as on a nautical chart and in a 2D
spectrum, with one peak marked in the magenta that charts use for what is added by hand. Needs Pillow.

Run in this folder after a change; the pictures are kept in the repository."""

from math import cos, pi, sin
from PIL import Image, ImageDraw, ImageFilter

SEA, SHALLOW, LAND, SAND, MARK, PAPER = "#0d5876", "#2f7d9d", "#f6e8c4", "#85560a", "#c2257f", "#fdfefd"
S = 4  # drawn larger, then reduced


def ring(i, k, cx, cy, scale):
    """The same island as on the start screen, `Island` in ui/src/panels/Start.tsx."""
    a = k / 360 * 2 * pi
    s = 1 - i * 0.115
    r = 88 + 11 * cos(2 * a + 0.5) + (7 - i) * 0.9 * cos(3 * a - 0.8) + (6 - i * 0.7) * sin(5 * a + 0.4)
    return cx + (r * 1.18 * s * cos(a) + i * 2.6) * scale, cy + (r * 0.98 * s * sin(a) - i * 2.2) * scale


def island(draw, cx, cy, scale, rings, line):
    shallow = [ring(-1.1, k, cx, cy, scale) for k in range(360)]
    draw.polygon(shallow, fill=SHALLOW)
    for i in rings:
        points = [ring(i, k, cx, cy, scale) for k in range(361)]
        if i == 0:
            draw.polygon(points, fill=LAND)
        draw.line(points, fill=SAND if i else SEA, width=round(line * (1.25 if i == 0 else 1)), joint="curve")
    x, y = ring(7, 0, cx, cy, scale)
    x, y = cx + 7 * 2.6 * scale, cy - 7 * 2.2 * scale
    r = 10.5 * scale
    draw.ellipse((x - r, y - r, x + r, y + r), fill=MARK)


def app(size, margin, corner, rings):
    n = size * S
    im = Image.new("RGBA", (n, n))
    draw = ImageDraw.Draw(im)
    m = margin * n
    draw.rounded_rectangle((m, m, n - m, n - m), corner * (n - 2 * m), fill=SEA)
    scale = (n - 2 * m) / 326
    island(draw, n / 2 - 4 * scale, n / 2 + 3 * scale, scale, rings, max(S * 0.9, 3.4 * scale))
    return im.resize((size, size), Image.LANCZOS)


def paper(size, rings):
    n = size * S
    im = Image.new("RGBA", (n, n))
    w, h, f = 0.70 * n, 0.90 * n, 0.19 * n
    x, y = (n - w) / 2, (n - h) / 2
    shape = [(x, y), (x + w - f, y), (x + w, y + f), (x + w, y + h), (x, y + h)]
    if size >= 64:
        shade = Image.new("RGBA", (n, n))
        ImageDraw.Draw(shade).polygon([(a, b + n * 0.012) for a, b in shape], fill=(0, 0, 0, 90))
        im = Image.alpha_composite(im, shade.filter(ImageFilter.GaussianBlur(n * 0.012)))
    draw = ImageDraw.Draw(im)
    draw.polygon(shape, fill=PAPER)
    draw.line([*shape, shape[0]], fill="#7d9099", width=max(S, round(n * 0.006)), joint="curve")
    draw.polygon([(x + w - f, y), (x + w, y + f), (x + w - f, y + f)], fill="#cbd7db")
    box = (x + 0.09 * n, y + 0.27 * n, x + w - 0.09 * n, y + 0.27 * n + 0.46 * n)
    draw.rounded_rectangle(box, 0.03 * n, fill=SEA)
    scale = (box[2] - box[0]) / 316
    island(
        draw,
        (box[0] + box[2]) / 2 - 4 * scale,
        (box[1] + box[3]) / 2 + 3 * scale,
        scale,
        rings,
        max(S * 0.8, 3.4 * scale),
    )
    return im.resize((size, size), Image.LANCZOS)


def few(size):
    """Small pictures get fewer lines, or the island turns into mud."""
    return range(8) if size >= 128 else (0, 2, 4) if size >= 48 else (0, 3) if size >= 24 else (0,)


ICO = [16, 20, 24, 32, 40, 48, 64, 256]
ICNS = [16, 32, 64, 128, 256, 512, 1024]
# The Mac expects air around the square, the other systems do not.
pictures = {n: app(n, 0.1, 0.225, few(n)) for n in ICNS}
pictures[1024].save("icon.icns", append_images=[pictures[n] for n in ICNS[:-1]])
flat = {n: app(n, 0.02, 0.2, few(n)) for n in ICO}
flat[256].save("icon.ico", sizes=[(n, n) for n in ICO], append_images=[flat[n] for n in ICO[:-1]])
app(512, 0.03, 0.2, few(512)).save("icon-512.png")
files = {n: paper(n, few(n)) for n in {*ICNS, *ICO}}
files[1024].save("project.icns", append_images=[files[n] for n in ICNS[:-1]])
files[256].save("project.ico", sizes=[(n, n) for n in ICO], append_images=[files[n] for n in ICO[:-1]])
files[256].save("project-256.png")
# File managers on Linux look for the size they need.
for n in (16, 24, 32, 48, 64, 128, 256):
    files[n].save(f"../linux/icons/{n}.png", optimize=True)
