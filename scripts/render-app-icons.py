#!/usr/bin/env python3
"""Draw Inkuno's app icons in the light and dark looks from one set of shapes.

Writes:
  ios/Inkuno/Assets.xcassets/AppIcon.appiconset/Icon-1024{,-dark,-tinted}.png
      The iPhone icon: light (the brand icon), dark and tinted. iOS 18 and later pick one
      from the Home Screen look (Settings > Display & Brightness > Home Screen & App Icons).
  packaging/macos/Inkuno.icon/Assets/{nib,wave}.svg
      The two layers of the macOS 26 icon (Icon Composer format). Their colours for the
      light and dark looks live in packaging/macos/Inkuno.icon/icon.json, so keep the
      palette below and that file in step.

The macOS iconset (packaging/macos/Inkuno.iconset, used before macOS 26) and the Linux SVG
are the brand kit's light icon and are not written here.

Usage: python3 scripts/render-app-icons.py   (needs `pip install cairosvg`)
"""
from __future__ import annotations

import io
import pathlib
import sys

import cairosvg
from PIL import Image, ImageChops

ROOT = pathlib.Path(__file__).resolve().parent.parent
APPICON = ROOT / "ios/Inkuno/Assets.xcassets/AppIcon.appiconset"
MAC_ICON = ROOT / "packaging/macos/Inkuno.icon/Assets"

# background, nib, ink stroke. Light is the brand kit's; dark keeps the same mark and lifts the
# ink to a lighter indigo so it reads on the dark ground; tinted is grey for the system tint.
LOOKS = {
    "": ("#F5F5F2", "#20232B", "#4263EB"),
    "-dark": ("#1B1D23", "#EDEDEA", "#5C7CFA"),
    "-tinted": ("#000000", "#FFFFFF", "#8C8C8C"),
}

# The mark on a 512 grid (brand kit geometry).
NIB = "M166 86 H346 L391 211 L256 405 L121 211 Z"
WAVE = "M108 447 C172 414 216 415 259 429 C315 447 361 444 404 424"


def square_svg(bg: str, nib: str, ink: str) -> str:
    """Full-bleed square, as iOS wants it (the system rounds the corners)."""
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">
<rect width="512" height="512" fill="{bg}"/>
<path fill="{nib}" d="{NIB}"/>
<circle cx="256" cy="214" r="27" fill="{bg}"/>
<path d="M256 242 L256 396" fill="none" stroke="{bg}" stroke-width="13" stroke-linecap="round"/>
<path d="{WAVE}" fill="none" stroke="{ink}" stroke-width="29" stroke-linecap="round"/>
</svg>
"""


def nib_layer_svg() -> str:
    """The nib on a transparent 1024 canvas, its hole and slit cut out (even-odd), so the
    icon's background shows through in every look. Icon Composer recolours it per look."""
    # The hole: circle r54 at (512,428) joined to a 26-wide slit ending in a round cap at y=792.
    # The slit's edges (x=499, x=525) meet the circle at y = 428 + sqrt(54^2 - 13^2).
    y = 428 + (54**2 - 13**2) ** 0.5
    hole = (
        f"M525 {y:.3f} A54 54 0 1 0 499 {y:.3f} "
        "L499 792 A13 13 0 0 0 525 792 Z"
    )
    pentagon = "M332 172 H692 L782 422 L512 810 L242 422 Z"
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
<path fill="#20232B" fill-rule="evenodd" d="{pentagon} {hole}"/>
</svg>
"""


def wave_layer_svg() -> str:
    return """<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
<path d="M216 894 C344 828 432 830 518 858 C630 894 722 888 808 848" fill="none" stroke="#4263EB" stroke-width="58" stroke-linecap="round"/>
</svg>
"""


def png(svg: str, size: int = 1024) -> Image.Image:
    data = cairosvg.svg2png(bytestring=svg.encode(), output_width=size, output_height=size)
    # App Store icons carry no alpha channel.
    return Image.open(io.BytesIO(data)).convert("RGB")


def same_picture(a: Image.Image, b: Image.Image) -> bool:
    """Equal up to a step of rounding, so a re-run leaves the committed PNGs alone."""
    if a.size != b.size:
        return False
    diff = ImageChops.difference(a, b).getextrema()
    return all(high <= 2 for _, high in diff)


def main() -> int:
    for suffix, colours in LOOKS.items():
        out = APPICON / f"Icon-1024{suffix}.png"
        img = png(square_svg(*colours))
        if out.exists() and same_picture(Image.open(out).convert("RGB"), img):
            print(f"unchanged {out.relative_to(ROOT)}")
            continue
        img.save(out, optimize=True)
        print(f"wrote {out.relative_to(ROOT)}")
    MAC_ICON.mkdir(parents=True, exist_ok=True)
    for name, svg in (("nib.svg", nib_layer_svg()), ("wave.svg", wave_layer_svg())):
        (MAC_ICON / name).write_text(svg)
        print(f"wrote {(MAC_ICON / name).relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
