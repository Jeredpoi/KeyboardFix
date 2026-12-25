#!/usr/bin/env python3
"""Рисует assets/icon.ico (pip install pillow)."""
import pathlib
from PIL import Image, ImageDraw

S = 256
im = Image.new("RGBA", (S, S))
d = ImageDraw.Draw(im)
d.rounded_rectangle((8, 8, S - 8, S - 8), 56, fill="#2563eb")
# "Я"
w = 30
d.rounded_rectangle((150, 56, 150 + w, 200), 6, fill="white")
d.ellipse((76, 56, 166, 142), outline="white", width=w)
d.rectangle((120, 56, 165, 56 + w - 1), fill="white")
d.rectangle((120, 142 - w, 165, 141), fill="white")
d.line((128, 134, 86, 194), fill="white", width=w)
im.save(pathlib.Path(__file__).resolve().parent.parent / "assets/icon.ico", sizes=[(n, n) for n in (16, 20, 24, 32, 48, 256)])
