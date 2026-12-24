"""Generate the RelGraph application icon assets.

Usage:
    python scripts/generate_app_icon.py

Requires Pillow and the Windows Segoe UI Black font. The master artwork is a
deep-green rounded tile with the RG monogram, a faint relationship constellation
and a small amber/cream family-tree mark.
"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont


ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "crates" / "relgraph-app" / "assets"
FONT_PATH = Path(r"C:\Windows\Fonts\seguibl.ttf")
CANVAS = 2048
FINAL = 1024


def lerp_rgb(start, end, t):
    return tuple(round(start[i] + (end[i] - start[i]) * t) for i in range(3))


def render_master() -> Image.Image:
    width = CANVAS
    margin = 36
    radius = 460
    bounds = (margin, margin, width - margin, width - margin)

    # Smooth diagonal forest-green gradient, built small and upscaled.
    gradient_small = Image.new("RGB", (256, 256))
    pixels = gradient_small.load()
    c0, c1, c2 = (48, 118, 101), (23, 77, 67), (13, 52, 46)
    for y in range(256):
        for x in range(256):
            t = (x + y) / 510
            if t < 0.55:
                color = lerp_rgb(c0, c1, t / 0.55)
            else:
                color = lerp_rgb(c1, c2, (t - 0.55) / 0.45)
            pixels[x, y] = color
    gradient = gradient_small.resize((width, width), Image.Resampling.BICUBIC).convert("RGBA")

    # Soft mint light from the top-left and warm clay bounce bottom-right.
    glow = Image.new("RGBA", (width, width), (0, 0, 0, 0))
    ImageDraw.Draw(glow).ellipse((-520, -700, 1300, 900), fill=(146, 217, 192, 42))
    gradient = Image.alpha_composite(gradient, glow.filter(ImageFilter.GaussianBlur(230)))
    warm = Image.new("RGBA", (width, width), (0, 0, 0, 0))
    ImageDraw.Draw(warm).ellipse((1050, 1100, 2450, 2350), fill=(214, 156, 110, 34))
    gradient = Image.alpha_composite(gradient, warm.filter(ImageFilter.GaussianBlur(230)))

    # Faint relationship constellation behind the monogram.
    motif = Image.new("RGBA", (width, width), (0, 0, 0, 0))
    motif_draw = ImageDraw.Draw(motif)
    nodes = [(330, 420), (1690, 360), (1620, 1440), (390, 1390), (1050, 315), (1020, 1600)]
    for left, right in [(0, 4), (4, 1), (1, 2), (2, 5), (5, 3), (3, 0), (0, 2), (1, 3)]:
        motif_draw.line([nodes[left], nodes[right]], fill=(234, 249, 240, 17), width=7)
    for x, y in nodes:
        motif_draw.ellipse((x - 19, y - 19, x + 19, y + 19), fill=(234, 249, 240, 38))
    gradient = Image.alpha_composite(gradient, motif)

    mask = Image.new("L", (width, width), 0)
    ImageDraw.Draw(mask).rounded_rectangle(bounds, radius, fill=255)
    tile = Image.new("RGBA", (width, width), (0, 0, 0, 0))
    tile.paste(gradient, (0, 0), mask)

    # Fine inner rim.
    rim = Image.new("RGBA", (width, width), (0, 0, 0, 0))
    ImageDraw.Draw(rim).rounded_rectangle(
        (margin + 22, margin + 22, width - margin - 22, width - margin - 22),
        radius - 22,
        outline=(240, 248, 240, 35),
        width=4,
    )
    rim.putalpha(Image.composite(rim.getchannel("A"), Image.new("L", (width, width), 0), mask))
    tile = Image.alpha_composite(tile, rim)

    # Heavy RG monogram with tight tracking and a soft drop shadow.
    font = ImageFont.truetype(str(FONT_PATH), 880)
    probe = ImageDraw.Draw(Image.new("RGBA", (width, width), (0, 0, 0, 0)))
    letters = ["R", "G"]
    bounds_by_letter = [probe.textbbox((0, 0), letter, font=font) for letter in letters]
    widths = [box[2] - box[0] for box in bounds_by_letter]
    tracking = -18
    total_width = sum(widths) + tracking
    top = min(box[1] for box in bounds_by_letter)
    bottom = max(box[3] for box in bounds_by_letter)
    text_height = bottom - top
    cursor_x = (width - total_width) / 2
    text_y = 935 - text_height / 2 - top
    text_mask = Image.new("L", (width, width), 0)
    for letter, box, letter_width in zip(letters, bounds_by_letter, widths):
        layer = Image.new("L", (width, width), 0)
        ImageDraw.Draw(layer).text((cursor_x - box[0], text_y), letter, font=font, fill=255)
        text_mask = Image.composite(Image.new("L", (width, width), 255), text_mask, layer)
        cursor_x += letter_width + tracking

    shadow_alpha = text_mask.filter(ImageFilter.GaussianBlur(16)).point(lambda value: round(value * 0.38))
    shadow = Image.new("RGBA", (width, width), (0, 0, 0, 0))
    shadow.putalpha(shadow_alpha)
    shadow_colour = Image.new("RGBA", (width, width), (6, 32, 27, 255))
    shadow_colour.putalpha(shadow_alpha)
    shifted_shadow = Image.new("RGBA", (width, width), (0, 0, 0, 0))
    shifted_shadow.paste(shadow_colour, (0, 22), shadow)
    tile = Image.alpha_composite(tile, shifted_shadow)

    # Warm ivory gradient inside the letters.
    text_small = Image.new("RGBA", (1, 256), (0, 0, 0, 255))
    for y in range(256):
        t = y / 255
        color = lerp_rgb((255, 253, 247), (241, 232, 214), min(1.0, max(0.0, (t - 0.22) / 0.5)))
        text_small.putpixel((0, y), (*color, 255))
    text_gradient = text_small.resize((width, width), Image.Resampling.BICUBIC)
    text_layer = Image.new("RGBA", (width, width), (0, 0, 0, 0))
    text_layer.paste(text_gradient, (0, 0), text_mask)
    tile = Image.alpha_composite(tile, text_layer)

    # Small family-tree mark: one amber root and two cream children.
    family = Image.new("RGBA", (width, width), (0, 0, 0, 0))
    family_draw = ImageDraw.Draw(family)
    center_x, base_y = width // 2, 1510
    cream = (244, 237, 223, 232)
    gold = (232, 177, 123, 245)
    family_draw.line(
        [(center_x, base_y), (center_x, base_y + 42), (center_x - 116, base_y + 42),
         (center_x - 116, base_y + 92)],
        fill=cream,
        width=16,
    )
    family_draw.line(
        [(center_x, base_y + 42), (center_x + 116, base_y + 42), (center_x + 116, base_y + 92)],
        fill=cream,
        width=16,
    )
    family_draw.ellipse((center_x - 22, base_y - 22, center_x + 22, base_y + 22), fill=gold)
    family_draw.ellipse((center_x - 138, base_y + 76, center_x - 94, base_y + 120), fill=cream)
    family_draw.ellipse((center_x + 94, base_y + 76, center_x + 138, base_y + 120), fill=cream)
    tile = Image.alpha_composite(tile, family)

    return tile.resize((FINAL, FINAL), Image.Resampling.LANCZOS)


def main() -> None:
    ASSETS.mkdir(parents=True, exist_ok=True)
    master = render_master()
    png_path = ASSETS / "app-icon.png"
    ico_path = ASSETS / "app-icon.ico"
    master.save(png_path, optimize=True)
    sizes = [(16, 16), (20, 20), (24, 24), (32, 32), (40, 40), (48, 48),
             (64, 64), (96, 96), (128, 128), (256, 256)]
    master.save(ico_path, format="ICO", sizes=sizes)
    print(f"wrote {png_path} ({FINAL}x{FINAL})")
    print(f"wrote {ico_path} ({len(sizes)} sizes)")


if __name__ == "__main__":
    main()
