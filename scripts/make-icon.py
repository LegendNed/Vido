"""Renders the 1024x1024 source icon (config/icons/source.png) with Pillow.

Regenerate all icon sizes afterwards with:
    pnpm tauri icon config/icons/source.png -o config/icons

usage: python scripts/make-icon.py
"""
from pathlib import Path

from PIL import Image, ImageDraw

SIZE = 1024
# Pillow draws without antialiasing: draw larger, then scale down.
SCALE = 4
OUT = Path(__file__).resolve().parent.parent / "config" / "icons" / "source.png"


def s(*v: float) -> list[float]:
    return [x * SCALE for x in v]


def main() -> None:
    img = Image.new("RGBA", (SIZE * SCALE, SIZE * SCALE), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    # Background tile
    d.rounded_rectangle(s(40, 40, 40 + 944, 40 + 944), radius=210 * SCALE, fill=(21, 23, 28, 255))
    # Back card (the "deck")
    d.rounded_rectangle(s(250, 250, 250 + 520, 250 + 380), radius=60 * SCALE, fill=(58, 63, 74, 255))
    # Front card
    d.rounded_rectangle(s(190, 360, 190 + 560, 360 + 420), radius=64 * SCALE, fill=(232, 234, 237, 255))
    # Play triangle on the front card
    d.polygon([tuple(s(405, 480)), tuple(s(405, 660)), tuple(s(560, 570))], fill=(21, 23, 28, 255))
    # Record dot
    d.ellipse(s(660, 200, 660 + 190, 200 + 190), fill=(255, 77, 79, 255))

    OUT.parent.mkdir(parents=True, exist_ok=True)
    img.resize((SIZE, SIZE), Image.Resampling.LANCZOS).save(OUT)
    print(f"Wrote {OUT}")


if __name__ == "__main__":
    main()
