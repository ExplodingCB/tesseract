"""Draw numbered badges on a screenshot (set-of-marks), so a model can say
"click 12" instead of computing coordinates."""
from io import BytesIO

from PIL import Image, ImageDraw, ImageFont

_font = None


def _f(size):
    global _font
    if _font is None or _font.size != size:
        for path in ("/usr/share/fonts/TTF/DejaVuSans-Bold.ttf", "/usr/share/fonts/noto/NotoSans-Bold.ttf",
                     "/usr/share/fonts/liberation/LiberationSans-Bold.ttf"):
            try:
                _font = ImageFont.truetype(path, size)
                break
            except OSError:
                continue
        else:
            _font = ImageFont.load_default()
    return _font


def draw(png, boxes, scale=1.0):
    """boxes: [(ref, x, y, w, h)] in source pixels; png already scaled by scale."""
    img = Image.open(BytesIO(png)).convert("RGBA")
    over = Image.new("RGBA", img.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(over)
    font = _f(max(11, round(13 * min(1.0, scale * 1.1))))
    taken = []
    for ref, x, y, w, h in boxes:
        x0, y0, x1, y1 = x * scale, y * scale, (x + w) * scale, (y + h) * scale
        d.rectangle([x0, y0, x1, y1], outline=(230, 110, 60, 200), width=1)
        label = str(ref)
        tw, th = d.textbbox((0, 0), label, font=font)[2:]
        bx, by = max(0, x0 - 1), max(0, y0 - th - 4)
        if by < 2:
            by = y0 + 1
        # nudge badges that would sit exactly on another one
        while any(abs(bx - tx) < tw + 4 and abs(by - ty) < th + 3 for tx, ty in taken):
            bx += tw + 6
        taken.append((bx, by))
        d.rounded_rectangle([bx, by, bx + tw + 5, by + th + 3], radius=3, fill=(222, 105, 60, 235))
        d.text((bx + 2.5, by + 0.5), label, font=font, fill=(255, 255, 255, 255))
    out = Image.alpha_composite(img, over).convert("RGB")
    buf = BytesIO()
    out.save(buf, "PNG", compress_level=3)
    return buf.getvalue()
