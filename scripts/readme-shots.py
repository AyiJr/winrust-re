"""The README's pictures, drawn by the programs themselves.

Every WinRust window can draw one frame of itself into a PNG with no window on screen (`--render`, see ui/src/render.rs and
plugins/topbar/src/render.rs), from demo data, never from this machine's files. This script asks each exe for the frames the
README shows (dark and light), cuts each window out of its flat stage with rounded transparent corners and a soft shadow, so the
pictures read on GitHub's light and dark themes alike, and writes them as WebP.

    python scripts\\readme-shots.py                    # after scripts\\build-all.ps1 and
                                                       # cargo build --release -p plugin-launcher --example installer-ui
    python scripts\\readme-shots.py --out <dir>        # somewhere else than docs\\screenshots

Needs Pillow with WebP (pip install pillow). Start panel and search are left out on purpose: they list the machine's own apps.
"""
import argparse
import subprocess
import tempfile
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
RADIUS = 24  # the app window's corner, 16 DIPs, at the renders' scale 1.5

# (render name, exe, arguments after the PNG path); every one is drawn dark and with `light`
RENDERS = [
    ("explorer-folder", "rust-explorer.exe", ["state=folder"]),
    ("explorer-images", "rust-explorer.exe", ["state=images"]),
    ("settings-display", "rust-settings.exe", ["state=display"]),
    ("settings-network", "rust-settings.exe", ["state=network"]),
    ("tm-processes", "rtaskmgr-win32.exe", ["state=processes"]),
    ("tm-performance", "rtaskmgr-win32.exe", ["state=performance"]),
    ("tm-speed", "rtaskmgr-win32.exe", ["state=speed"]),
    ("disk-drive-map", "winrust-disk.exe", ["state=drive-map"]),
    ("photo-landscape", "photoview.exe", ["state=landscape"]),
    ("installer-choose", r"examples\installer-ui.exe", ["state=choose"]),
]
BARS = ["classic", "floating", "dock"]

GALLERY = {
    "explorer": "explorer-folder",
    "settings": "settings-display",
    "settings-network": "settings-network",
    "taskmgr": "tm-processes",
    "taskmgr-speed": "tm-speed",
    "disk": "disk-drive-map",
    "photos": "photo-landscape",
    "installer": "installer-choose",
}


def render_all(bin_dir: Path, shots: Path):
    for name, exe, args in RENDERS:
        for sfx, extra in (("", []), ("-light", ["light"])):
            out = shots / f"{name}{sfx}.png"
            subprocess.run([str(bin_dir / exe), "--render", str(out), *args, "scale=1.5", *extra], check=True)
    for shape in BARS:
        for sfx, extra in (("", []), ("-light", ["light"])):
            out = shots / f"bar-{shape}{sfx}.png"
            subprocess.run([str(bin_dir / "topbar.exe"), "--render", str(out), shape, "bottom", "scale=1.5", *extra], check=True)


def window_box(im: Image.Image, thresh: int = 10):
    """Bounding box of the pixels that differ from the stage colour (the top-left pixel)."""
    rgb = im.convert("RGB")
    stage = Image.new("RGB", rgb.size, rgb.getpixel((2, 2)))
    diff = ImageChops.difference(rgb, stage).convert("L").point(lambda v: 255 if v > thresh else 0)
    return diff.getbbox()


def rounded_mask(size, radius):
    m = Image.new("L", size, 0)
    ImageDraw.Draw(m).rounded_rectangle((0, 0, size[0] - 1, size[1] - 1), radius=radius, fill=255)
    return m


def cut_window(path: Path) -> Image.Image:
    """The window of a render, RGBA, with rounded transparent corners."""
    im = Image.open(path).convert("RGBA")
    box = window_box(im)
    if box is None:
        raise SystemExit(f"{path.name}: nothing but the stage")
    win = im.crop(box)
    win.putalpha(rounded_mask(win.size, RADIUS))
    return win


def cut_bar(path: Path) -> Image.Image:
    """The floating bar (a pill) cut from its render's backdrop. The shadow under the pill differs from the backdrop about as much
    as the pill does, so the pill's edges are found by its own colour (middle of its height, near the left end, no icon there)."""
    im = Image.open(path).convert("RGBA")
    rgb = im.convert("RGB")
    l, t, r, b = window_box(im, thresh=6)
    cy, x0 = (t + b) // 2, l + 14
    c = rgb.getpixel((x0, cy))
    near = lambda p: max(abs(p[i] - c[i]) for i in range(3)) <= 6
    rows = [y for y in range(t, b) if near(rgb.getpixel((x0, y)))]
    cols = [x for x in range(l, r) if near(rgb.getpixel((x, rows[0] + 4)))]
    bar = im.crop((cols[0] - 1, rows[0] - 1, cols[-1] + 2, rows[-1] + 2))
    bar.putalpha(rounded_mask(bar.size, RADIUS))
    return bar


def with_shadow(win: Image.Image, blur: int = 28, offset=(0, 18), opacity: int = 120, pad: int = 64) -> Image.Image:
    """`win` on a transparent canvas with a soft drop shadow under it."""
    canvas = Image.new("RGBA", (win.width + pad * 2, win.height + pad * 2), (0, 0, 0, 0))
    alpha = Image.new("L", canvas.size, 0)
    alpha.paste(win.getchannel("A").point(lambda v: v * opacity // 255), (pad + offset[0], pad + offset[1]))
    shadow = Image.new("RGBA", canvas.size, (0, 0, 0, 0))
    shadow.putalpha(alpha.filter(ImageFilter.GaussianBlur(blur)))
    canvas = Image.alpha_composite(canvas, shadow)
    canvas.alpha_composite(win, (pad, pad))
    return canvas


def wallpaper(size, light: bool) -> Image.Image:
    """An 'obsidian' backdrop: near-black (or soft grey) with a teal glow low left and an indigo one high right."""
    w, h = size
    base = (238, 240, 245) if light else (6, 8, 14)
    glow = Image.new("RGB", size, base)
    d = ImageDraw.Draw(glow)
    d.ellipse((-w * 0.25, h * 0.35, w * 0.55, h * 1.45), fill=(120, 214, 196) if light else (38, 150, 132))
    d.ellipse((w * 0.45, -h * 0.55, w * 1.3, h * 0.55), fill=(168, 176, 255) if light else (70, 64, 190))
    glow = glow.filter(ImageFilter.GaussianBlur(w // 7))
    return Image.blend(Image.new("RGB", size, base), glow, 0.55 if light else 0.6)


def save(im: Image.Image, out: Path, name: str, width: int):
    if im.width > width:
        im = im.resize((width, round(im.height * width / im.width)), Image.LANCZOS)
    path = out / f"{name}.webp"
    im.save(path, "WEBP", quality=88, method=6)
    print(f"{path.relative_to(ROOT) if path.is_relative_to(ROOT) else path}  {im.size[0]}x{im.size[1]}  {path.stat().st_size // 1024} KB")


def hero(shots: Path, out: Path, light: bool):
    """The task manager behind, the file manager in front, the floating bar along the bottom, on the backdrop."""
    sfx = "-light" if light else ""
    W, H = 2400, 1400
    bg = wallpaper((W, H), light).convert("RGBA")
    tm = with_shadow(cut_window(shots / f"tm-performance{sfx}.png"), opacity=90 if light else 150)
    ex = with_shadow(cut_window(shots / f"explorer-images{sfx}.png"), opacity=100 if light else 170)
    tm = tm.resize((round(tm.width * 0.80), round(tm.height * 0.80)), Image.LANCZOS)
    ex = ex.resize((round(ex.width * 0.82), round(ex.height * 0.82)), Image.LANCZOS)
    bg.alpha_composite(tm, (W - tm.width - 40, 10))
    bg.alpha_composite(ex, (60, 250))
    bar = cut_bar(shots / f"bar-floating{sfx}.png")
    bar = bar.resize((W - 160, round(bar.height * (W - 160) / bar.width)), Image.LANCZOS)
    bg.alpha_composite(with_shadow(bar, blur=18, offset=(0, 8), opacity=140, pad=40), (40, H - bar.height - 70))
    save(bg, out, f"hero{sfx}", 1800)


def bar_shapes(shots: Path, out: Path, light: bool):
    """The three shapes of the bar, one under another, each with a strip of the screen behind it."""
    sfx = "-light" if light else ""
    rows = []
    for shape in BARS:
        im = Image.open(shots / f"bar-{shape}{sfx}.png").convert("RGBA")
        row = im.crop((0, im.height - 110, im.width, im.height))
        row.putalpha(rounded_mask(row.size, 20))
        rows.append(row)
    gap = 18
    sheet = Image.new("RGBA", (rows[0].width, sum(r.height for r in rows) + gap * (len(rows) - 1)), (0, 0, 0, 0))
    y = 0
    for row in rows:
        sheet.alpha_composite(row, (0, y))
        y += row.height + gap
    save(sheet, out, f"bar-shapes{sfx}", 1600)


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--bin", type=Path, default=ROOT / "target" / "release", help="where the built exes are")
    ap.add_argument("--out", type=Path, default=ROOT / "docs" / "screenshots", help="where the WebP pictures go")
    a = ap.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="winrust-shots-") as tmp:
        shots = Path(tmp)
        render_all(a.bin, shots)
        for light in (False, True):
            hero(shots, a.out, light)
            bar_shapes(shots, a.out, light)
        for name, src in GALLERY.items():
            for sfx in ("", "-light"):
                save(with_shadow(cut_window(shots / f"{src}{sfx}.png"), opacity=70 if sfx else 150), a.out, f"{name}{sfx}", 1400)


if __name__ == "__main__":
    main()
