"""Draws the letters that pen.mjs needs, because the server has no fonts: python3 play/wasm/letters.py (needs Pillow and Noto Sans)."""
import base64
import json
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

FONTS = Path('/usr/share/fonts/truetype/noto')
letters = {}
# The sizes are those of gif.js times its ZOOM.
for name, file, size in (('10px', 'NotoSans-Regular.ttf', 15), ('bold 18px', 'NotoSans-Bold.ttf', 27)):
    font = ImageFont.truetype(FONTS/file, size)
    for c in 'abcdefgh12345678' if name == '10px' else [chr(n) for n in [*range(32, 127), *range(0x410, 0x450)]] + list('·…–’«»ЁёІіЇїЄєҐґ'):
        left, top, right, bottom = font.getbbox(c, anchor='ls')
        wide, high = max(0, right - left), max(0, bottom - top)
        image = Image.new('L', (max(1, wide), max(1, high)))
        ImageDraw.Draw(image).text((-left, -top), c, 255, font, anchor='ls')
        letters.setdefault(name, {})[c] = [font.getlength(c), left, top, image.width, base64.b64encode(image.tobytes()).decode()]
Path(__file__).with_name('letters.json').write_text(json.dumps(letters, ensure_ascii=False, separators=(',', ':')))
