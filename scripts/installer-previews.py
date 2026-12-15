"""The installer's preview pictures (assets\\installer\\*.png), drawn by the programs themselves.

Every picture is one frame a program draws of itself on its demo machine (`--render`, `topbar --render-panel`: no window on
screen, nothing of this machine but Windows' stock wallpapers in the photo viewer), dark, on a stage of the card's shape
(518 x 322 in the design) and at twice the card's size: 1036 x 644 pixels, the size src/ui/catalog.rs expects (PIC_W, PIC_H).
The app windows are drawn on a 1295 x 805 stage at scale 0.8, the bar's panels on a screen of the same size, so every picture
shows its program at the same magnification. They stay lossless (opaque, recompressed): about a megabyte and a half for the seventeen.

    python scripts\\installer-previews.py              # after scripts\\build-all.ps1 (reads target\\release\\*.exe)
    python scripts\\installer-previews.py --bin <dir>  # exes from somewhere else

Needs Pillow (pip install pillow). debloat and purge have no window: their card is drawn by the installer (draw.rs, `list_card`).
Never pass `real` to the Start launcher or render `search`: those show this machine's own apps, files and account.
"""
import argparse
import subprocess
import sys
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SIZE = (1036, 644)
APP = ["w=1295", "h=805", "scale=0.8"]  # the stage of an app window: SIZE in pixels
BAR = ["width=1295", "height=805", "scale=0.8", "whole"]  # the screen the bar stands on: SIZE in pixels, not cut to the panel

# picture, exe, arguments
RENDERS = [
    ("bar", "topbar.exe", ["--render-panel", "{png}", "start", *BAR]),  # the bar with the Start launcher
    ("desk", "topbar.exe", ["--render-panel", "{png}", "desk", "wall=main", "x=420", "y=250", "term", *BAR]),  # the desktop, its menu, the bar
    ("keys", "topbar.exe", ["--render-panel", "{png}", "taskview", "own", *BAR]),  # the desktops and their windows
    ("search", "topbar.exe", ["--render-panel", "{png}", "start", "q=mount", *BAR]),  # what typing finds
    ("explorer", "rust-explorer.exe", ["--render", "{png}", "state=folder", *APP]),
    ("tm", "rtaskmgr-win32.exe", ["--render", "{png}", "state=processes", *APP]),
    ("term", "rs-term.exe", ["--render", "{png}", "state=blocks", *APP]),
    ("set", "rust-settings.exe", ["--render", "{png}", "state=display", *APP]),
    ("photo", "photoview.exe", ["--render", "{png}", "state=landscape", *APP]),
    ("video", "videoview.exe", ["--render", "{png}", "state=paused", *APP]),
    ("tree", "winrust-disk.exe", ["--render", "{png}", "state=drive-map", *APP]),
    ("notepad", "rs-notepad.exe", ["--render", "{png}", "state=tabs", *APP]),
    ("calc", "rs-calc.exe", ["--render", "{png}", "state=std", *APP]),
    ("regedit", "rs-regedit.exe", ["--render", "{png}", "state=key", *APP]),
    ("events", "rs-events.exe", ["--render", "{png}", "state=system", *APP]),
    ("devices", "rs-devices.exe", ["--render", "{png}", "state=attention", *APP]),
    ("diskmgmt", "rs-diskmgmt.exe", ["--render", "{png}", "state=data", *APP]),
]


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--bin", type=Path, default=ROOT / "target" / "release", help="where the built exes are")
    ap.add_argument("--out", type=Path, default=ROOT / "assets" / "installer")
    a = ap.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    total = 0
    for name, exe, args in RENDERS:
        png = a.out / f"{name}.png"
        png.unlink(missing_ok=True)
        # the renders end with odd exit codes (see ui_preview.rs): the picture is what says whether it worked
        subprocess.run([str(a.bin / exe), *[x.replace("{png}", str(png)) for x in args]], timeout=120)
        if not png.exists():
            sys.exit(f"{exe} drew no {png.name}")
        im = Image.open(png).convert("RGB")
        if im.size != SIZE:
            sys.exit(f"{png.name} is {im.size}, not {SIZE}: the render's stage changed")
        im.save(png, optimize=True)  # no alpha, the deflate tried harder; 256 colours would band the glows and the blurred glass
        total += png.stat().st_size
        print(f"{png.name:14} {png.stat().st_size / 1024:6.0f} KB")
    print(f"{len(RENDERS)} pictures, {total / 1024:.0f} KB")


if __name__ == "__main__":
    main()
