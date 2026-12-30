"""Writes the icon files of every system from design/AppIcon.icon, the Icon Composer document.
macOS takes the document itself; the .icns is for versions before 26. Needs a Mac with Xcode 26 or newer.
Run: uvx --from pillow python scripts/icons.py"""

import subprocess
import tempfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).parent.parent
OUT = ROOT / "src-tauri/icons"
XCODE = Path(subprocess.check_output(["xcode-select", "-p"], text=True).strip()).parent
TOOL = XCODE / "Applications/Icon Composer.app/Contents/Executables/ictool"


def draw(look: str) -> Image.Image:
    with tempfile.TemporaryDirectory() as d:
        to = Path(d) / "a.png"
        size = ["--width", "1024", "--height", "1024", "--scale", "1"]
        args = ["--export-image", "--output-file", to, "--platform", "macOS", "--rendition", look, *size]
        subprocess.run([TOOL, ROOT / "design/AppIcon.icon", *args], check=True, stdout=subprocess.DEVNULL)
        return Image.open(to).convert("RGBA")


def small(i: Image.Image, n: int) -> Image.Image:
    return i.resize((n, n), Image.LANCZOS)


light = draw("Default")
for name, n in {"32x32": 32, "64x64": 64, "128x128": 128, "128x128@2x": 256, "icon": 512}.items():
    small(light, n).save(OUT / f"{name}.png", optimize=True)
light.save(OUT / "icon.ico", sizes=[(n, n) for n in (16, 24, 32, 48, 64, 256)])

# older versions of macOS expect the free space around the shape to be part of the picture
framed = Image.new("RGBA", (1024, 1024))
framed.paste(small(light, 824), (100, 100))
framed.save(OUT / "icon.icns")

# the About page shows the one that fits the theme
small(light, 288).save(ROOT / "public/icon.png", optimize=True)
small(draw("Dark"), 288).save(ROOT / "public/icon-dark.png", optimize=True)
