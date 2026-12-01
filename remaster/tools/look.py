#!/usr/bin/env python3
"""Look at the headless game: the NES frame, 3x, with the room's clickable areas outlined and numbered,
next to the remastered window, saved as build/play/look.png. Prints what the game shows.

usage: look.py [commands to run first ...]
"""
import re
import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageDraw

DIR = Path(__file__).resolve().parents[2] / "build" / "play"
PLAY = Path(__file__).resolve().parent / "play.py"

out = subprocess.run([sys.executable, str(PLAY), *sys.argv[1:], "nes look_nes", "shot look_hd"],
                     capture_output=True, text=True).stdout
print("\n".join(l for l in out.splitlines() if not l.startswith(("flags", "window"))))
nes = Image.open(DIR / "look_nes.png").convert("RGB").resize((768, 720), Image.NEAREST)
d = ImageDraw.Draw(nes)
for m in re.finditer(r"hot (\d+): x (\d+)-(\d+) y (\d+)-(\d+)", out):
    i, x1, x2, y1, y2 = map(int, m.groups())
    d.rectangle([x1 * 3, y1 * 3, x2 * 3 - 1, y2 * 3 - 1], outline=(255, 0, 255), width=2)
    d.text((x1 * 3 + 4, y1 * 3 + 2), str(i), fill=(255, 255, 0))
hd = Image.open(DIR / "look_hd.png").convert("RGB")
hd = hd.resize((int(hd.width * 720 / hd.height), 720))
both = Image.new("RGB", (768 + hd.width, 720))
both.paste(nes, (0, 0))
both.paste(hd, (768, 0))
both.save(DIR / "look.png")
