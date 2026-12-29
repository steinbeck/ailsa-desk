#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Makes the short demonstration in the README from the pictures `ui/dev/solve.mjs` takes while it solves the example.

    node ui/dev/solve.mjs <folder>            # with the development server, see docs/dev/interface.md
    python3 tools/demo.py <folder>            # writes docs/images/demo.webp

Needs Pillow. Every picture is the app itself; only the line below is added.
"""

import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
WIDTH = 1080
STRIP = 58
INK, PAPER, MARK = "#14242c", "#fdfefd", "#9c1f68"
# Picture, seconds, what it shows.
STORY = [
    ("solve-01-picked", 3.5, "The folder of the spectrometer is open, the formula entered, the 13C signals picked."),
    ("solve-02-atoms", 3.5, "The app proposes the atoms. What the spectra leave open stays open."),
    ("solve-03-hmbc", 4.0, "Correlations from COSY and HMBC. Dashed ones are doubtful and held back."),
    ("solve-04-links", 3.5, "Each of them can be used, held back or rejected."),
    ("solve-07-compare", 4.5, "Six structures agree with the entries. The predicted shifts show where they differ."),
    ("solve-05-doubts", 4.5, "What speaks against the first one, and what was not tried."),
    ("solve-09-concluded", 5.0, "The conclusion says what it rests on, and that nobody has checked it yet."),
]


def frame(picture: Path, words: str, n: int) -> Image.Image:
    shot = Image.open(picture).convert("RGB")
    shot = shot.resize((WIDTH, round(shot.height * WIDTH / shot.width)), Image.Resampling.LANCZOS)
    whole = Image.new("RGB", (WIDTH, shot.height + STRIP), PAPER)
    whole.paste(shot, (0, 0))
    draw = ImageDraw.Draw(whole)
    done = WIDTH * (n + 1) // len(STORY)
    draw.rectangle((0, shot.height, WIDTH, shot.height + 3), fill="#cbd7db")
    draw.rectangle((0, shot.height, done, shot.height + 3), fill=MARK)
    draw.text((20, shot.height + 4 + (STRIP - 4) / 2), words, fill=INK, font=ImageFont.load_default(size=21), anchor="lm")
    return whole


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    folder = Path(sys.argv[1])
    frames = [frame(folder / f"{name}.png", words, n) for n, (name, _, words) in enumerate(STORY)]
    out = ROOT / "docs/images/demo.webp"
    frames[0].save(
        out,
        save_all=True,
        append_images=frames[1:],
        duration=[int(seconds * 1000) for _, seconds, _ in STORY],
        loop=0,
        quality=80,
        method=6,
    )
    print(f"{out.relative_to(ROOT)}: {len(frames)} pictures, {out.stat().st_size // 1024} kB")
    return 0


if __name__ == "__main__":
    sys.exit(main())
