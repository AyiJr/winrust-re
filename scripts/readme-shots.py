"""The README's pictures, drawn by the programs themselves.

Every WinRust window can draw one frame of itself into a PNG with no window on screen (`--render`, see ui/src/render.rs and
plugins/topbar/src/render.rs), from demo data, never from this machine's files: the Start launcher has a made-up machine of its
own (`start_demo.rs`), the panels a made-up desktop, the apps their demo backends. This script asks each exe for the frames the
README shows, dark and light, and lays each one out the same way: cut out with rounded transparent corners, a soft shadow, on an
"obsidian" backdrop of 16:10, so that every picture of the feature table has the same size and framing and reads on GitHub's light
and dark themes alike. The pictures are written as WebP.

    python scripts\\readme-shots.py                    # after scripts\\build-all.ps1 and
                                                       # cargo build --release -p plugin-launcher --example installer-ui
    python scripts\\readme-shots.py --out <dir>        # somewhere else than docs\\screenshots

Needs Pillow with WebP (pip install pillow); run it with the normal python (not `-I`, which hides a per-user Pillow).
Never pass `real` to the Start launcher or render `search`: those show this machine's own apps, files and account.
"""
import argparse
import subprocess
import tempfile
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
SCALE = 1.5
RADIUS = 24  # the app window's corner, 16 DIPs, at the renders' scale 1.5
PANEL_RADIUS = 35  # quick settings and the gear's panel: 22 DIPs and their 1-DIP ring, at 1.5
FEATURE = (1600, 1000)  # every picture of the feature table: the backdrop's size before it is saved at FEATURE_W
FEATURE_W = 1200
STAGE = (5, 7, 12)  # the panels' made-up desktop behind what they draw (plugins/topbar/src/render.rs)

# (render name, exe, arguments after the PNG path, flag); every one is drawn dark and with `light`
RENDERS = [
    # the Start launcher of its made-up machine, the whole screen with the bar
    ("start-default", "topbar.exe", ["start", "state=default"], "--render-panel"),
    ("start-picker", "topbar.exe", ["start", "state=picker"], "--render-panel"),
    # quick settings with the Dark style tile picked up and carried most of the way to the second slot
    ("quick-drag", "topbar.exe", ["quick", "floating", "drag=5,1,0.55"], "--render-panel"),
    # the gear's panel over the floating bar: the three shapes, the accent, light or dark, the bar's place and tiling
    ("bar-settings", "topbar.exe", ["settings:main", "floating"], "--render-panel"),
    # the screenshot picker over its made-up desktop
    ("shot", "topbar.exe", ["shot"], "--render-panel"),
    # blocks on the left, htop taking the right-hand pane of a split
    ("term-split", "rs-term.exe", ["state=split-live"], "--render"),
    ("explorer-images", "rust-explorer.exe", ["state=images"], "--render"),
    ("settings-bt-pair", "rust-settings.exe", ["state=bt-pair-compare"], "--render"),
    ("tm-processes", "rtaskmgr-win32.exe", ["state=processes"], "--render"),
    ("tm-speed", "rtaskmgr-win32.exe", ["state=speed"], "--render"),
    ("disk-drive-map", "winrust-disk.exe", ["state=drive-map"], "--render"),
    ("photo-landscape", "photoview.exe", ["state=landscape"], "--render"),
    # paused on a subtitle, the folder's queue open at the side
    ("video-queue", "videoview.exe", ["state=queue"], "--render"),
    ("installer-choose", r"examples\installer-ui.exe", ["state=choose"], "--render"),
]

# feature pictures that are one app window: picture name -> render name
WINDOWS = {
    "terminal": "term-split",
    "explorer": "explorer-images",
    "settings": "settings-bt-pair",
    "taskmgr": "tm-processes",
    "taskmgr-speed": "tm-speed",
    "disk": "disk-drive-map",
    "photos": "photo-landscape",
    "video": "video-queue",
    "installer": "installer-choose",
}


def render_all(bin_dir: Path, shots: Path):
    for name, exe, args, flag in RENDERS:
        for sfx, extra in (("", []), ("-light", ["light"])):
            out = shots / f"{name}{sfx}.png"
            subprocess.run([str(bin_dir / exe), flag, str(out), *args, f"scale={SCALE}", *extra], check=True)
            if not out.is_file():
                raise SystemExit(f"{exe} drew nothing for {name}{sfx}")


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


def rounded(im: Image.Image, radius: int) -> Image.Image:
    im = im.convert("RGBA")
    im.putalpha(ImageChops.multiply(im.getchannel("A"), rounded_mask(im.size, radius)))
    return im


def cut_window(path: Path) -> Image.Image:
    """The window of a render, RGBA, with rounded transparent corners."""
    im = Image.open(path).convert("RGBA")
    box = window_box(im)
    if box is None:
        raise SystemExit(f"{path.name}: nothing but the stage")
    return rounded(im.crop(box), RADIUS)


def near_stage(p, tol=6):
    return max(abs(p[i] - STAGE[i]) for i in range(3)) <= tol


def stage_run(rgb: Image.Image, x: int, y: int, dx: int, dy: int, n: int = 4) -> bool:
    """`n` pixels in a row from (x, y) on, one step (dx, dy) apart, are all the stage."""
    w, h = rgb.size
    return all(0 <= x + dx * k < w and 0 <= y + dy * k < h and near_stage(rgb.getpixel((x + dx * k, y + dy * k))) for k in range(n))


def find_panel(rgb: Image.Image, right: bool):
    """The box of the panel in a `--render-panel` frame (the panels open at the bar's right end, the gear's at its left). Down a
    column inside the panel to its first pixel that is not the stage and on to where the stage begins again; then along a row
    near its top and one near its bottom to where the stage begins on each side (the made-up desktop's lit windows stand next to
    the panel on some rows, the narrowest box is the panel's)."""
    w, h = rgb.size
    x = w - round(40 * SCALE) if right else round(40 * SCALE)
    top = next(y for y in range(h) if not near_stage(rgb.getpixel((x, y))))
    bottom = next(y for y in range(top, h) if stage_run(rgb, x, y, 0, 1, 6))
    lefts, rights = [], []
    for y in (top + round(24 * SCALE), bottom - round(24 * SCALE)):
        lefts.append(next(l for l in range(x, -1, -1) if l == 0 or stage_run(rgb, l - 1, y, -1, 0)))
        rights.append(next(r for r in range(x, w + 1) if r == w or stage_run(rgb, r, y, 1, 0)))
    return max(lefts), top, min(rights), bottom


def find_bar(rgb: Image.Image, below: int):
    """The box of the floating bar under a panel: what differs from the stage by more than its shadow does."""
    w, h = rgb.size
    strip = rgb.crop((0, below, w, h))
    stage = Image.new("RGB", strip.size, STAGE)
    diff = ImageChops.difference(strip, stage).convert("L").point(lambda v: 255 if v > 12 else 0)
    l, t, r, b = diff.getbbox()
    return l, below + t, r, below + b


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
    im.save(path, "WEBP", quality=86, method=6)
    print(f"{path.relative_to(ROOT) if path.is_relative_to(ROOT) else path}  {im.size[0]}x{im.size[1]}  {path.stat().st_size // 1024} KB")


def shadow_opacity(light: bool) -> int:
    return 80 if light else 160


def feature(subject: Image.Image, light: bool, margin: int = 64) -> Image.Image:
    """`subject` (RGBA) centred on the backdrop of the feature table, as large as the margins let it be (never enlarged), with
    its shadow; the backdrop's own corners rounded."""
    W, H = FEATURE
    bg = wallpaper(FEATURE, light).convert("RGBA")
    k = min((W - 2 * margin) / subject.width, (H - 2 * margin) / subject.height)
    if k < 1:
        subject = subject.resize((round(subject.width * k), round(subject.height * k)), Image.LANCZOS)
    pad = 64
    shot = with_shadow(subject, opacity=shadow_opacity(light), pad=pad)
    bg.alpha_composite(shot, ((W - shot.width) // 2, (H - shot.height) // 2 + 4))
    return rounded(bg, 28)


def hero(shots: Path, out: Path, light: bool):
    """The Start launcher of the made-up machine over the whole screen, the bar under it: the screen's corners rounded, a soft
    shadow, nothing behind (the page is the backdrop)."""
    sfx = "-light" if light else ""
    screen = rounded(Image.open(shots / f"start-default{sfx}.png"), 30)
    save(with_shadow(screen, blur=34, offset=(0, 20), opacity=70 if light else 150, pad=72), out, f"hero{sfx}", 1920)


def start(shots: Path, out: Path, light: bool):
    """The launcher's middle, zoomed: choosing the apps of a tab of your own, the grid and the field above it (16:10 of the
    screen, 960 x 600 DIPs)."""
    sfx = "-light" if light else ""
    im = Image.open(shots / f"start-picker{sfx}.png").convert("RGBA")
    s = SCALE
    crop = im.crop((round(240 * s), round(160 * s), round(1200 * s), round(760 * s)))
    save(feature(rounded(crop, RADIUS), light), out, f"start{sfx}", FEATURE_W)


def capture(shots: Path, out: Path, light: bool):
    """The screenshot picker over its made-up desktop: the whole screen."""
    sfx = "-light" if light else ""
    save(feature(rounded(Image.open(shots / f"shot{sfx}.png"), RADIUS), light), out, f"capture{sfx}", FEATURE_W)


def corner(shots: Path, out: Path, light: bool, render: str, name: str, right: bool, panel_radius: int):
    """A panel over the floating bar, as in the corner of a screen: the panel and the bar are cut from their frame, put back
    where they were on the backdrop with their shadows redrawn, and the corner of 16:10 that holds the panel is kept."""
    sfx = "-light" if light else ""
    im = Image.open(shots / f"{render}{sfx}.png").convert("RGBA")
    rgb = im.convert("RGB")
    l, t, r, b = find_panel(rgb, right)
    bl, bt, br, bb = find_bar(rgb, b + 2)
    W, H = im.size
    scene = wallpaper((W, H), light).convert("RGBA")
    pad = 64
    bar = rounded(im.crop((bl, bt, br, bb)), RADIUS)
    scene.alpha_composite(with_shadow(bar, blur=18, offset=(0, 8), opacity=shadow_opacity(light), pad=pad), (bl - pad, bt - pad))
    panel = rounded(im.crop((l, t, r, b)), panel_radius)
    scene.alpha_composite(with_shadow(panel, blur=40, offset=(0, 24), opacity=shadow_opacity(light), pad=pad), (l - pad, t - pad))
    top = max(0, t - round(28 * SCALE))
    ch = H - top
    cw = min(W, round(ch * FEATURE[0] / FEATURE[1]))
    x0 = W - cw if right else 0
    save(rounded(scene.crop((x0, top, x0 + cw, H)).resize(FEATURE, Image.LANCZOS), 28), out, f"{name}{sfx}", FEATURE_W)


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--bin", type=Path, default=ROOT / "target" / "release", help="where the built exes are")
    ap.add_argument("--out", type=Path, default=ROOT / "docs" / "screenshots", help="where the WebP pictures go")
    ap.add_argument("--keep", type=Path, help="also keep the raw PNG frames here")
    a = ap.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="winrust-shots-") as tmp:
        shots = a.keep or Path(tmp)
        shots.mkdir(parents=True, exist_ok=True)
        render_all(a.bin, shots)
        for light in (False, True):
            hero(shots, a.out, light)
            start(shots, a.out, light)
            corner(shots, a.out, light, "bar-settings", "bar", right=False, panel_radius=PANEL_RADIUS)
            corner(shots, a.out, light, "quick-drag", "quick", right=True, panel_radius=PANEL_RADIUS)
            capture(shots, a.out, light)
            sfx = "-light" if light else ""
            for name, src in WINDOWS.items():
                save(feature(cut_window(shots / f"{src}{sfx}.png"), light), a.out, f"{name}{sfx}", FEATURE_W)


if __name__ == "__main__":
    main()
