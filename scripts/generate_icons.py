"""Generate crisp LittleTick app icons (PNGs + multi-res Windows ICO) using Pillow."""

from __future__ import annotations

import math
import struct
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
ICON_DIR = ROOT / "src-tauri" / "icons"


def lerp_color(a: tuple[int, int, int], b: tuple[int, int, int], t: float) -> tuple[int, int, int]:
    t = max(0.0, min(1.0, t))
    return (
        int(round(a[0] + (b[0] - a[0]) * t)),
        int(round(a[1] + (b[1] - a[1]) * t)),
        int(round(a[2] + (b[2] - a[2]) * t)),
    )


def render_icon(size: int) -> Image.Image:
    # Supersample 4x for silky smooth edges.
    s = size * 4
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))

    # Build diagonal soft lavender -> mint gradient background masked to a rounded squircle.
    c_start = (167, 139, 250)  # Soft lavender-purple (#A78BFA)
    c_mid = (139, 178, 240)
    c_end = (110, 231, 183)    # Soft mint green (#6EE7B7)

    # Render base gradient at smaller scale if large, fast pixel fill.
    grad = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    px = grad.load()
    inv_denom = 1.0 / (2.0 * max(1, s - 1))
    for y in range(s):
        for x in range(s):
            t = (x + y) * inv_denom
            if t < 0.5:
                r, g, b = lerp_color(c_start, c_mid, t * 2.0)
            else:
                r, g, b = lerp_color(c_mid, c_end, (t - 0.5) * 2.0)
            px[x, y] = (r, g, b, 255)

    pad = int(s * 0.08)
    radius = int(s * 0.28)
    mask = Image.new("L", (s, s), 0)
    mdraw = ImageDraw.Draw(mask)
    mdraw.rounded_rectangle([pad, pad, s - pad, s - pad], radius=radius, fill=255)

    img.paste(grad, (0, 0), mask)

    # Subtle inner glass highlight card.
    overlay = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    odraw = ImageDraw.Draw(overlay)
    inner_pad = int(s * 0.16)
    inner_radius = int(s * 0.22)
    odraw.rounded_rectangle(
        [inner_pad, inner_pad, s - inner_pad, s - inner_pad],
        radius=inner_radius,
        fill=(24, 24, 34, 210),
        outline=(255, 255, 255, 70),
        width=max(2, int(s * 0.015)),
    )

    # Crisp clock arc hint inside top-right.
    ring_box = [int(s * 0.26), int(s * 0.26), int(s * 0.74), int(s * 0.74)]
    odraw.arc(
        ring_box,
        start=215,
        end=45,
        fill=(110, 231, 183, 185),
        width=max(3, int(s * 0.032)),
    )

    # Centered minimalist tick mark with rounded caps.
    stroke = max(4, int(s * 0.068))
    p1 = (int(s * 0.34), int(s * 0.53))
    p2 = (int(s * 0.455), int(s * 0.645))
    p3 = (int(s * 0.67), int(s * 0.40))
    odraw.line([p1, p2], fill=(248, 250, 252, 255), width=stroke, joint="curve")
    odraw.line([p2, p3], fill=(248, 250, 252, 255), width=stroke, joint="curve")
    for p in (p1, p2, p3):
        r = stroke // 2
        odraw.ellipse([p[0] - r, p[1] - r, p[0] + r, p[1] + r], fill=(248, 250, 252, 255))

    # Tiny lavender dot near top-right representing quiet active attention pulse.
    dot_r = max(3, int(s * 0.042))
    dx = int(s * 0.68)
    dy = int(s * 0.30)
    odraw.ellipse([dx - dot_r, dy - dot_r, dx + dot_r, dy + dot_r], fill=(196, 181, 253, 255))

    img = Image.alpha_composite(img, overlay)
    return img.resize((size, size), Image.Resampling.LANCZOS)


def save_ico(images: list[Image.Image], path: Path) -> None:
    """Write a Vista+ multi-size ICO containing embedded PNG frames."""
    png_blobs: list[bytes] = []
    for im in images:
        from io import BytesIO
        buf = BytesIO()
        im.save(buf, format="PNG")
        png_blobs.append(buf.getvalue())

    header = struct.pack("<HHH", 0, 1, len(images))
    entries = bytearray()
    offset = 6 + 16 * len(images)
    for im, blob in zip(images, png_blobs):
        w = im.width if im.width < 256 else 0
        h = im.height if im.height < 256 else 0
        entries.extend(struct.pack("<BBBBHHII", w, h, 0, 0, 1, 32, len(blob), offset))
        offset += len(blob)

    with path.open("wb") as f:
        f.write(header)
        f.write(entries)
        for blob in png_blobs:
            f.write(blob)


def main() -> None:
    ICON_DIR.mkdir(parents=True, exist_ok=True)
    master = render_icon(256)
    sizes = {
        "32x32.png": 32,
        "128x128.png": 128,
        "128x128@2x.png": 256,
        "icon.png": 256,
        "tray.png": 32,
    }
    for name, sz in sizes.items():
        resized = master if sz == 256 else master.resize((sz, sz), Image.Resampling.LANCZOS)
        resized.save(ICON_DIR / name, format="PNG")

    ico_frames = [
        master.resize((s, s), Image.Resampling.LANCZOS) if s != 256 else master
        for s in (16, 24, 32, 48, 64, 128, 256)
    ]
    save_ico(ico_frames, ICON_DIR / "icon.ico")
    print(f"Generated icons in {ICON_DIR}")


if __name__ == "__main__":
    main()
