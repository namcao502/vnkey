"""Generates win/assets/vnkey.ico, the app icon (exe, Start menu, notifications).

A Windows-blue rounded tile with a white Segoe UI Bold "V", drawn separately at every size so
small sizes stay sharp. Needs Pillow; run once after changing the design and commit the .ico:
    python scripts/make-icon.py
"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

SIZES = [16, 20, 24, 32, 40, 48, 64, 256]
SUPERSAMPLE = 8
TILE_COLOR = (0, 103, 192, 255)
LETTER_COLOR = (255, 255, 255, 255)
CORNER_RADIUS = 0.22
LETTER_HEIGHT = 0.58
FONT = r"C:\Windows\Fonts\segoeuib.ttf"
OUTPUT = Path(__file__).resolve().parent.parent / "win" / "assets" / "vnkey.ico"


def render(size: int) -> Image.Image:
    big = size * SUPERSAMPLE
    tile = Image.new("L", (big, big), 0)
    ImageDraw.Draw(tile).rounded_rectangle((0, 0, big - 1, big - 1), radius=big * CORNER_RADIUS, fill=255)

    letter = Image.new("L", (big, big), 0)
    draw = ImageDraw.Draw(letter)
    # Cap height of Segoe UI Bold is about 0.7 em.
    font = ImageFont.truetype(FONT, int(big * LETTER_HEIGHT / 0.7))
    left, top, right, bottom = draw.textbbox((0, 0), "V", font=font)
    draw.text(((big - (right - left)) / 2 - left, (big - (bottom - top)) / 2 - top), "V", font=font, fill=255)

    image = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    image.paste(Image.new("RGBA", (big, big), TILE_COLOR), mask=tile)
    image.paste(Image.new("RGBA", (big, big), LETTER_COLOR), mask=letter)
    return image.resize((size, size), Image.LANCZOS)


def main() -> None:
    images = [render(size) for size in SIZES]
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    largest = images[-1]
    largest.save(OUTPUT, format="ICO", sizes=[(s, s) for s in SIZES], append_images=images[:-1])
    print(f"wrote {OUTPUT} ({OUTPUT.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
