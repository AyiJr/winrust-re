"""Draws the app icons (python scripts\\make-icons.py [sheet.png] [app ...]; needs Pillow) and writes `app.ico` next to each app.
One look for all: a graphite rounded tile with a soft shadow and a faint top light, one glyph in the app's colour
(the same colours as the page tiles of rust-settings). Everything is drawn 4x too big and shrunk with LANCZOS: smooth edges,
and every ico frame is made from the master, not stretched from a small one."""
import io, math, struct, sys
from pathlib import Path
from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
M = 1024  # master canvas
SIZES = [16, 24, 32, 48, 64, 128, 256]


def mask(draw_fn):
    im = Image.new("L", (M, M), 0)
    draw_fn(ImageDraw.Draw(im))
    return im


def rr(box, r):
    return lambda d: d.rounded_rectangle(box, r, fill=255)


def union(*fns):
    def f(d):
        for fn in fns:
            fn(d)
    return f


def poly_line(points, w):
    """A polyline with round caps and joins."""
    def f(d):
        d.line(points, fill=255, width=w, joint="curve")
        for x, y in points:
            d.ellipse((x - w / 2, y - w / 2, x + w / 2, y + w / 2), fill=255)
    return f


def gradient(top, bottom):
    g = Image.new("RGB", (1, M))
    for y in range(M):
        t = y / (M - 1)
        g.putpixel((0, y), tuple(round(a + (b - a) * t) for a, b in zip(top, bottom)))
    return g.resize((M, M))


def lighter(c, k):
    return tuple(min(255, round(v + (255 - v) * k)) for v in c)


def darker(c, k):
    return tuple(round(v * (1 - k)) for v in c)


def paint(canvas, m, color, spread=0.22):
    """Fills mask m with a colour that is a little lighter on top and darker below."""
    canvas.paste(gradient(lighter(color, spread), darker(color, spread * 0.8)), (0, 0), m)


def cut(c, m):
    """Erases mask m from the glyph layer: the tile shows through."""
    c.putalpha(ImageChops.subtract(c.getchannel("A"), m))


def diagonal(a, b, deg):
    """A CSS `linear-gradient(<deg>deg, a, b)` over the tile's box."""
    sx, sy, n = math.sin(math.radians(deg)), -math.cos(math.radians(deg)), 64
    span = 912 * (abs(sx) + abs(sy))
    t = Image.new("L", (n, n))
    for y in range(n):
        for x in range(n):
            px, py = (x + 0.5) * M / n - 512, (y + 0.5) * M / n - 496
            t.putpixel((x, y), max(0, min(255, round(255 * ((px * sx + py * sy) / span + 0.5)))))
    return Image.composite(Image.new("RGB", (M, M), b), Image.new("RGB", (M, M), a), t.resize((M, M), Image.BILINEAR))


def tile(body=None):
    t = Image.new("RGBA", (M, M), (0, 0, 0, 0))
    box = (56, 40, M - 56, M - 72)
    shape = mask(rr(box, 224))
    # soft drop shadow
    sh = Image.new("RGBA", (M, M), (0, 0, 0, 0))
    sh.paste((0, 0, 0, 120), (0, 26), shape.filter(ImageFilter.GaussianBlur(26)))
    t = Image.alpha_composite(t, sh)
    body = (body or gradient((40, 43, 53), (21, 23, 29))).convert("RGBA")
    body.putalpha(shape)
    t = Image.alpha_composite(t, body)
    # hairline light along the rim, strongest at the top
    inner = mask(rr((box[0] + 5, box[1] + 5, box[2] - 5, box[3] - 5), 219))
    rim = ImageChops.subtract(shape, inner)
    fade = gradient((255, 255, 255), (60, 60, 60)).convert("L").point(lambda v: v * 38 // 255)
    rim_a = ImageChops.multiply(rim, fade)
    rim_img = Image.new("RGBA", (M, M), (255, 255, 255, 0))
    rim_img.putalpha(rim_a)
    return Image.alpha_composite(t, rim_img), shape


# ---- glyphs: each draws onto `c` (RGB master) and returns nothing; the tile colour is `ink` for cut-outs ----


def folder(c, col):
    back = mask(union(rr((250, 300, 500, 470), 56), rr((250, 360, 774, 740), 64)))
    paint(c, back, darker(col, 0.28))
    paint(c, mask(rr((250, 438, 774, 740), 64)), col)


def gear(c, col):
    n, ro, ri = 8, 330, 262
    pts = []
    for i in range(n):
        a = 2 * math.pi * i / n
        for da, r in ((-0.20, ri), (-0.13, ro), (0.13, ro), (0.20, ri)):
            pts.append((512 + r * math.cos(a + da), 512 + r * math.sin(a + da)))
    g = mask(lambda d: (d.polygon(pts, fill=255), d.ellipse((512 - ri - 8, 512 - ri - 8, 512 + ri + 8, 512 + ri + 8), fill=255)))
    hole = mask(lambda d: d.ellipse((512 - 108, 512 - 108, 512 + 108, 512 + 108), fill=255))
    paint(c, ImageChops.subtract(g, hole), col)


def bar(c, col):
    for i, (x0, x1) in enumerate(((252, 500), (524, 772))):  # two ghost windows above the bar
        paint(c, mask(rr((x0, 270, x1, 560), 44)), darker(col, 0.62), 0.1)
    paint(c, mask(rr((236, 600, 788, 740), 70)), col)
    cuts = mask(lambda d: [d.ellipse((x - 26, 670 - 26, x + 26, 670 + 26), fill=255) for x in (352, 432)] + [d.rounded_rectangle((584, 650, 700, 690), 20, fill=255)])
    cut(c, cuts)


def treemap(c, col):
    rects = [((246, 250, 536, 774), 0.0), ((568, 250, 778, 470), 0.12), ((568, 502, 664, 774), 0.26), ((696, 502, 778, 774), 0.4)]
    for box, k in rects:
        paint(c, mask(rr(box, 34)), lighter(col, k) if k else col)


def picture(c, col):
    card = mask(rr((236, 290, 788, 734), 76))
    paint(c, card, col)
    sun = mask(lambda d: d.ellipse((600 - 54, 410 - 54, 600 + 54, 410 + 54), fill=255))
    hills = mask(lambda d: d.polygon([(236, 760), (236, 650), (380, 510), (480, 610), (590, 530), (788, 710), (788, 760)], fill=255))
    paint(c, ImageChops.multiply(hills, card), darker(col, 0.38), 0.1)
    paint(c, sun, lighter(col, 0.75), 0.05)


def package(c, col):
    paint(c, mask(poly_line([(268, 590), (268, 736), (756, 736), (756, 590)], 64)), darker(col, 0.25))
    paint(c, mask(union(poly_line([(512, 262), (512, 590)], 68), poly_line([(372, 462), (512, 602), (652, 462)], 68))), col)


# The video player's mark in the design's 24-unit box (VideoPlayer.dc.html, `look::tile::MARK`): three play triangles from the
# back to the front, each with its opacity and the width of its round outline.
MARK = [
    (((4.6, 8.2), (4.6, 15.8), (10.2, 12)), 0.3, 1.6),
    (((8.3, 7.4), (8.3, 16.6), (15.1, 12)), 0.55, 1.6),
    (((12.2, 6.4), (12.2, 17.6), (20.4, 12)), 1.0, 1.8),
]


def player(s):
    """The video player's icon is the design's own tile, not the graphite one: orange (`linear-gradient(145deg, #ff8a65, #d6452b)`)
    with the mark in white. `s` is the frame it is drawn for: from 48 px up the mark is the design's (54 of the tile's 84);
    below that three triangles blur into a smear, so the small frames get fewer and bigger ones, put in the middle by eye."""
    first, size, dx = (2, 0.9, -4.3) if s < 24 else (1, 0.8, -2.3) if s < 32 else (0, 0.72, -0.4) if s < 48 else (0, 54 / 84, 0)
    k = 912 * size / 24
    img, _ = tile(diagonal((255, 138, 101), (214, 69, 43), 145))
    for pts, opacity, w in MARK[first:]:
        p = [(512 + (x - 12 + dx) * k, 496 + (y - 12) * k) for x, y in pts]
        m = mask(union(lambda d: d.polygon(p, fill=255), poly_line(p + p[:1], round(w * k))))
        white = Image.new("RGBA", (M, M), (255, 255, 255, 0))
        white.putalpha(m.point(lambda v: round(v * opacity)))
        img = Image.alpha_composite(img, white)
    return img


APPS = {
    "plugins/rust-explorer": (folder, (10, 132, 255)),
    "plugins/rust-settings": (gear, (174, 180, 194)),
    "plugins/topbar": (bar, (124, 134, 255)),
    "plugins/winrust-disk": (treemap, (255, 159, 10)),
    "plugins/photoview": (picture, (191, 90, 242)),
    "plugins/videoview": (player, None),
    ".": (package, (48, 209, 88)),
}


def render(glyph, col):
    """The master of every frame size: one picture for all of them, but the player's, which is drawn for each size."""
    if col is None:
        return {s: glyph(s) for s in SIZES}
    base, _ = tile()
    layer = Image.new("RGBA", (M, M), (0, 0, 0, 0))
    glyph(layer, col)
    return dict.fromkeys(SIZES, Image.alpha_composite(base, layer))


def frame_bytes(img, s):
    buf = io.BytesIO()
    img.resize((s, s), Image.LANCZOS).save(buf, "PNG")
    return buf.getvalue()


def write_ico(path, masters):
    frames = [(s, frame_bytes(masters[s], s)) for s in SIZES]
    head = struct.pack("<HHH", 0, 1, len(frames))
    off = 6 + 16 * len(frames)
    entries, data = b"", b""
    for s, b in frames:
        entries += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(b), off + len(data))
        data += b
    path.write_bytes(head + entries + data)


if __name__ == "__main__":
    # arguments: a `.png` is where to save the sheet of all that was drawn, anything else names the apps to draw (`videoview`)
    pngs = [a for a in sys.argv[1:] if a.lower().endswith(".png")]
    only = [a for a in sys.argv[1:] if a not in pngs]
    apps = {rel: v for rel, v in APPS.items() if not only or Path(rel).name in only}
    sheet = Image.new("RGBA", (256 * len(apps), 256), (255, 255, 255, 0))
    for i, (rel, (glyph, col)) in enumerate(apps.items()):
        masters = render(glyph, col)
        write_ico(ROOT / rel / "app.ico", masters)
        sheet.paste(masters[256].resize((256, 256), Image.LANCZOS), (256 * i, 0))
    if pngs:
        sheet.save(pngs[0])
    print("wrote", len(apps), "icons")
