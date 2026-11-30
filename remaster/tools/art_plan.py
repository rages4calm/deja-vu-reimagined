#!/usr/bin/env python3
"""What remastered art is left to make, read from the game's own tables, with a reference for each door.

usage: python remaster/tools/art_plan.py [--rom ROM]

Needs art/reference from `dejavu-remaster --export-scenes art/reference ...` (scene_NN.png, objects.txt).
Writes art/reference/door_BB_DD_x8.png for each door layer (picture DD with all but what the door
changes dimmed, the change boxed in magenta) and prints the list: the paintings, the door layers and
the object layers, leaving out what art/hd already has.

How a room is split (src/art.rs, platform.rs painted_room): each room has a picture per state, a bit
per door flag (6:939B, 6:9522). A door whose change spans nearly the whole picture (lights off, a
close-up) is a painting of its own; every other door is a layer over the painting of its room.
"""
import argparse
import re
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageEnhance

REPO = Path(__file__).resolve().parents[2]
REF = REPO / "art" / "reference"
HD = REPO / "art" / "hd"
ROOMS = 78
# Pictures no room lists, shown by the story itself: the taxi rides, the story cards. $97 (the slot
# machine) keeps the NES picture for now; $98 is $8F again; $99-$9B are blank fills.
STORY = [0x59, 0x5B, 0x90, 0x91, 0x92, 0x93, 0x94, 0x95, 0x96]


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--rom", default=str(REPO / "Deja Vu (USA).nes"))
    args = ap.parse_args()
    rom = Path(args.rom).read_bytes()[16:]

    def r(bank, a):
        return rom[bank * 0x4000 + a - 0x8000]

    def w(bank, a):
        return r(bank, a) | r(bank, a + 1) << 8

    def img(s):
        return np.asarray(Image.open(REF / f"scene_{s:02X}.png").convert("RGB")).astype(int)

    def changed(a, b):
        return np.any(img(a) != img(b), axis=2)

    def spans_all(m):
        ys, xs = np.nonzero(m)
        return len(xs) and xs.max() - xs.min() >= 100 and ys.max() - ys.min() >= 90

    paintings, doors = {}, {}
    for room in range(ROOMS):
        n = r(6, 0x9522 + room) // 2
        at = w(6, 0x939B + room * 2)
        scenes = [r(6, at + v) for v in range(1 << n)]
        whole = sum(1 << k for k in range(n) if spans_all(changed(scenes[0], scenes[1 << k])))
        for f in range(1 << n):
            if f & ~whole == 0:
                paintings.setdefault(scenes[f], set()).add(room)
        for f in range(1 << n):
            if f & ~whole:
                continue
            for k in range(n):
                base, door = scenes[f], scenes[f | 1 << k]
                if whole >> k & 1 or base == door or door in paintings:
                    continue
                doors.setdefault((base, door), set()).add(room)
    for s in STORY:
        paintings.setdefault(s, set())

    have = {p.name.lower() for p in HD.glob("*.png")}
    todo_paintings = [s for s in sorted(paintings) if f"scene_{s:02x}.png" not in have]
    todo_doors = []
    for base, door in sorted(doors):
        if f"scene_{base:02x}.png" in have and f"scene_{door:02x}.png" in have:
            continue  # both states are painted whole already
        if f"scene_{base:02x}_door_{door:02x}.png" in have:
            continue
        todo_doors.append((base, door))
        m = changed(base, door)
        ys, xs = np.nonzero(m)
        pic = Image.open(REF / f"scene_{door:02X}.png").convert("RGB")
        dim = ImageEnhance.Brightness(pic).enhance(0.3)
        out = Image.composite(pic, dim, Image.fromarray((m * 255).astype("uint8"))).resize((896, 896), Image.NEAREST)
        box = [xs.min() * 8 - 4, ys.min() * 8 - 4, xs.max() * 8 + 11, ys.max() * 8 + 11]
        ImageDraw.Draw(out).rectangle(box, outline=(255, 0, 255), width=6)
        out.save(REF / f"door_{base:02X}_{door:02X}_x8.png")

    objects = []
    for line in (REF / "objects.txt").read_text().splitlines():
        f = line.split()
        if line.startswith("#") or len(f) < 11:
            continue
        sprite, scene = int(f[0], 16), int(f[4], 16)
        name = f"scene_{scene:02x}_obj_{sprite:02x}.png"
        listed = re.search(rf"^\S+\s+{sprite:02X}\b", (HD / "layers.txt").read_text(), re.M | re.I)
        if name not in have and not listed:
            objects.append((scene, sprite))

    print(f"paintings ({len(todo_paintings)}):", " ".join(f"{s:02X}" for s in todo_paintings))
    print(f"door layers ({len(todo_doors)}):", " ".join(f"{b:02X}>{d:02X}" for b, d in todo_doors))
    print(f"object layers ({len(objects)}):", " ".join(f"{s:02X}:{o:02X}" for s, o in objects))
    print("total:", len(todo_paintings) + len(todo_doors) + len(objects))


if __name__ == "__main__":
    main()
