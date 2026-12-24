# Makes the Mac App Store screenshots (2880x1800) from appstore/captures/*.png:
#   python3 scripts/appstore-screenshots.py
# The captures are the browser preview (`npm run dev`, mock data) at 1440x900, 2x.
# (Draws its own rounded corners: ImageDraw.rounded_rectangle crashes in Pillow 12 on Python 3.14.)
from PIL import Image, ImageDraw, ImageFont, ImageFilter, ImageChops

W, H = 2880, 1800
SF = "/System/Library/Fonts/SFNS.ttf"


def font(size, weight):
    f = ImageFont.truetype(SF, size)
    f.set_variation_by_name(weight)
    return f


def rr_mask(w, h, r, scale=4):
    """Anti-aliased rounded-rectangle mask."""
    m = Image.new("L", (w * scale, h * scale), 0)
    d = ImageDraw.Draw(m)
    R = r * scale
    d.rectangle([R, 0, w * scale - R, h * scale], fill=255)
    d.rectangle([0, R, w * scale, h * scale - R], fill=255)
    for cx, cy in [(0, 0), (w * scale - 2 * R, 0), (0, h * scale - 2 * R), (w * scale - 2 * R, h * scale - 2 * R)]:
        d.ellipse([cx, cy, cx + 2 * R, cy + 2 * R], fill=255)
    return m.resize((w, h), Image.LANCZOS)


def lerp(a, b, t):
    return tuple(int(a[k] + (b[k] - a[k]) * t) for k in range(3))


def background(top, bottom, glow):
    sw, shh = W // 8, H // 8  # pixel access (load()/putpixel) crashes here, so build raw bytes
    buf = bytearray()
    for y in range(shh):
        for x in range(sw):
            buf += bytes(lerp(top, bottom, min(1, 0.75 * y / shh + 0.25 * x / sw)))
    small = Image.frombytes("RGB", (sw, shh), bytes(buf))
    bg = small.resize((W, H), Image.BICUBIC)
    # Soft light behind the window.
    g = Image.new("L", (W, H), 0)
    ImageDraw.Draw(g).ellipse([W * 0.15, H * 0.35, W * 0.85, H * 1.25], fill=110)
    g = g.filter(ImageFilter.GaussianBlur(260))
    return Image.composite(Image.new("RGB", (W, H), glow), bg, g)


def window(shot, width):
    """The capture in a macOS window: title bar, traffic lights, rounded corners."""
    bar = 30 * width // 1440
    sh = shot.height * width // shot.width
    body = shot.resize((width, sh), Image.LANCZOS)
    win = Image.new("RGB", (width, sh + bar), (246, 245, 250))
    d = ImageDraw.Draw(win)
    d.line([(0, bar - 1), (width, bar - 1)], fill=(226, 224, 235), width=2)
    rad = bar * 0.21
    for i, c in enumerate([(255, 95, 87), (254, 188, 46), (40, 200, 64)]):
        cx, cy = bar * 0.75 + i * bar * 0.68, bar / 2
        d.ellipse([cx - rad, cy - rad, cx + rad, cy + rad], fill=c)
    win.paste(body, (0, bar))
    return win, rr_mask(width, sh + bar, int(bar * 0.6))


SLIDES = [
    ("live", "An AI that sorts your files.\nRight on your Mac.", "Nothing is uploaded. No account. Works fully offline.",
     (35, 28, 78), (58, 82, 205), (120, 130, 255)),
    ("review", "See the plan before\nanything moves", "Check where every file goes and change any category first.",
     (24, 34, 92), (44, 110, 214), (110, 170, 255)),
    ("showcase", "Find any photo\nin seconds", "Browse folders as thumbnails and drag files into any app.",
     (52, 26, 86), (122, 70, 196), (200, 140, 255)),
    ("categories", "Your categories,\nyour rules", "Rename, reorder or add your own, with a set for each folder.",
     (20, 46, 78), (30, 128, 170), (100, 210, 230)),
    ("history", "Changed your mind?\nUndo any sort.", "Every move is recorded. Nothing is ever overwritten.",
     (30, 30, 70), (70, 66, 170), (150, 140, 255)),
]

title_font, sub_font = font(118, "Bold"), font(52, "Regular")
for i, (name, title, sub, top, bottom, glow) in enumerate(SLIDES, 1):
    bg = background(top, bottom, glow)
    d = ImageDraw.Draw(bg)
    y = 120
    for line in title.split("\n"):
        tw = d.textlength(line, font=title_font)
        d.text(((W - tw) / 2, y), line, font=title_font, fill=(255, 255, 255))
        y += 138
    tw = d.textlength(sub, font=sub_font)
    d.text(((W - tw) / 2, y + 22), sub, font=sub_font, fill=(222, 224, 255))
    win_y = y + 140

    shot = Image.open(f"appstore/captures/{name}.png").convert("RGB")
    win, mask = window(shot, 2200)
    x = (W - win.width) // 2
    # Shadow: a wide soft one and a tight one.
    for blur, alpha, dy in [(90, 150, 50), (18, 90, 10)]:
        s = Image.new("L", (W, H), 0)
        s.paste(Image.new("L", win.size, alpha), (x, win_y + dy), mask)
        bg.paste((8, 6, 30), mask=s.filter(ImageFilter.GaussianBlur(blur)))
    bg.paste(win, (x, win_y), mask)
    # Hairline edge so the window separates from dark backgrounds.
    edge = ImageChops.subtract(mask, mask.filter(ImageFilter.MinFilter(5)))
    bg.paste((255, 255, 255), (x, win_y), edge.point(lambda v: v * 0.35))
    bg.save(f"appstore/screenshots/en-US/{i}-{name}.png", optimize=True)
    print("made", i, name)
