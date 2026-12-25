"""Draws metal.ico: the m of the logo in liquid metal, with the dot in the accent color.
    python assets/icon.py     (needs Pillow)
"""
from pathlib import Path
from PIL import Image, ImageChops, ImageDraw, ImageFilter

S = 1024
HERE = Path(__file__).parent


def ramp(stops):
    """Top to bottom, between the colors in (position, color)"""
    line = Image.new("RGB", (1, S))
    for y in range(S):
        t = y / (S - 1)
        (a, ca), (b, cb) = next((p, q) for p, q in zip(stops, stops[1:]) if t <= q[0])
        k = (t - a) / (b - a)
        line.putpixel((0, y), tuple(round(m + (n - m) * k) for m, n in zip(ca, cb)))
    return line.resize((S, S))


def letter(small):
    """The m, thicker where it will only have a few pixels"""
    mask = Image.new("L", (S, S))
    d = ImageDraw.Draw(mask)
    w, top, foot = (128 if small else 104), 330, 730
    left, right = (120, 730) if small else (170, 720)
    middle = (left + right) // 2
    for a, b in ((left, middle), (middle, right)):
        d.rounded_rectangle((a - w // 2, top, b + w // 2, foot + 300), 150, outline=255, width=w)
    d.rectangle((0, foot, S, S), fill=0)
    for x in (left, middle, right):
        d.rectangle((x - w // 2, top + 160, x + w // 2, foot - w // 4), fill=255)
        d.rounded_rectangle((x - w // 2, foot - w, x + w // 2, foot), w // 4, fill=255)
    return mask


def draw(small):
    plate = Image.new("L", (S, S))
    ImageDraw.Draw(plate).rounded_rectangle((24, 24, S - 24, S - 24), 230, fill=255)
    out = ramp([(0, (38, 40, 52)), (0.55, (17, 18, 25)), (1, (9, 9, 13))])
    m = letter(small)
    # A light behind, as in the bar
    glow = m.filter(ImageFilter.GaussianBlur(60)).point(lambda v: v * 0.35)
    out.paste((150, 165, 200), (0, 0), glow)
    chrome = ramp([(0, (255, 255, 255)), (0.33, (250, 251, 255)), (0.47, (176, 184, 204)), (0.53, (104, 110, 130)), (0.57, (222, 227, 240)), (0.71, (150, 157, 178)), (1, (120, 126, 146))])
    out.paste(chrome, (0, 0), m)
    if not small:
        edge = ImageChops.subtract(m, ImageChops.offset(m, 0, 10))
        out.paste((255, 255, 255), (0, 0), edge.filter(ImageFilter.GaussianBlur(3)))
    x, y, r = (880, 672, 74) if small else (862, 672, 58)
    dot = Image.new("L", (S, S))
    ImageDraw.Draw(dot).ellipse((x - r, y - r, x + r, y + r), fill=255)
    out.paste((255, 158, 100), (0, 0), dot.filter(ImageFilter.GaussianBlur(44)).point(lambda v: v * 0.7))
    out.paste((255, 158, 100), (0, 0), dot)
    if not small:
        shine = Image.new("L", (S, S))
        ImageDraw.Draw(shine).ellipse((x - 34, y - 42, x + 10, y - 6), fill=220)
        out.paste((255, 236, 220), (0, 0), shine.filter(ImageFilter.GaussianBlur(9)))
    out = out.convert("RGBA")
    out.putalpha(plate)
    return out


big, tiny = draw(False), draw(True)
sizes = (256, 128, 64, 48, 40, 32, 24, 20, 16)
images = [(tiny if n <= 32 else big).resize((n, n), Image.LANCZOS) for n in sizes]
images[0].save(HERE / "metal.ico", sizes=[(n, n) for n in sizes], append_images=images[1:])
big.resize((512, 512), Image.LANCZOS).save(HERE / "metal.png")
