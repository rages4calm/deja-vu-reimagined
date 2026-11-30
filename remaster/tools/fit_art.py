#!/usr/bin/env python3
"""Find where the original picture sits inside each remastered painting, and write fit.txt.

usage: fit_art.py [--art DIR] [--reference DIR] [--show]

For every scene_NN.png in the art folder (default art/hd), it searches the square inside the
painting (left, top, side, in the painting's pixels) that best matches art/reference/scene_NN.png,
the picture the game draws, and writes them to DIR/fit.txt, which the game reads (src/art.rs). The
game's clickable areas are measured on that square, so this is what keeps clicks on the right things
when an image model has drifted the framing a little.

Paintings and pixel art share edges, not colors, so it compares edge maps: both images in grey,
their gradients, blurred, then normalized cross-correlation over a coarse grid of sizes and places
and a finer one around the best. --show writes fit_NN.png beside each painting with the found square
and the game's hotspots drawn on it, to check by eye.

Needs Pillow and numpy.
"""
import argparse
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

REPO = Path(__file__).resolve().parents[2]
WORK = 128  # the side the reference is compared at


def edges(img, size):
    g = img.convert("L").resize(size, Image.BILINEAR).filter(ImageFilter.GaussianBlur(1.2))
    a = np.asarray(g, dtype=np.float32)
    gx = np.zeros_like(a)
    gy = np.zeros_like(a)
    gx[:, 1:-1] = a[:, 2:] - a[:, :-2]
    gy[1:-1, :] = a[2:, :] - a[:-2, :]
    return blur(np.hypot(gx, gy), 2)


def blur(a, r):
    """A box blur of radius r, twice (near enough to a Gaussian for matching)."""
    for _ in range(2):
        for axis in (0, 1):
            pad = [(0, 0), (0, 0)]
            pad[axis] = (r, r)
            p = np.pad(a, pad, mode="edge")
            c = np.cumsum(p, axis=axis, dtype=np.float64)
            c = np.concatenate([np.zeros_like(c.take([0], axis=axis)), c], axis=axis)
            n = a.shape[axis]
            a = (c.take(range(2 * r + 1, n + 2 * r + 1), axis=axis) - c.take(range(0, n), axis=axis)) / (2 * r + 1)
    return a.astype(np.float32)


def score(a, b):
    a = a - a.mean()
    b = b - b.mean()
    d = np.sqrt((a * a).sum() * (b * b).sum())
    return float((a * b).sum() / d) if d else -1.0


def fit(painting, reference):
    w, h = painting.size
    ref = edges(reference, (WORK, WORK))
    best = (-2.0, 0, 0, h)

    def trial(x, y, side):
        nonlocal best
        if side < 16 or x < 0 or y < 0 or x + side > w or y + side > h:
            return
        crop = painting.crop((int(x), int(y), int(x + side), int(y + side)))
        s = score(edges(crop, (WORK, WORK)), ref)
        if s > best[0]:
            best = (s, x, y, side)

    # Coarse: sides from 70% to 100% of the height, places on a grid.
    for side in np.linspace(0.70 * h, h, 13):
        step = max(4, side * 0.04)
        for y in np.arange(0, h - side + 1, step):
            for x in np.arange(0, w - side + 1, step):
                trial(x, y, side)
    # Fine: around the best, smaller steps, twice.
    for frac in (0.012, 0.004):
        _, bx, by, bs = best
        d = bs * frac
        for ds in (-2, -1, 0, 1, 2):
            for dy in (-2, -1, 0, 1, 2):
                for dx in (-2, -1, 0, 1, 2):
                    trial(bx + dx * d * 2, by + dy * d * 2, bs + ds * d * 2)
    return best


def hotspots(scene):
    """The clickable rectangles of the room this scene belongs to, on the 112 x 112 picture."""
    rooms = {0x00: 0x00, 0x01: 0x00, 0x02: 0x01}  # scene -> room, for the scenes mapped so far
    room = rooms.get(scene)
    path = REPO / "build" / "src" / "hotspots_data.txt"
    if room is None or not path.exists():
        return []
    out, current = [], None
    for line in path.read_text().splitlines():
        if line.startswith("@"):
            current = int(line.split()[-1], 16)
        elif current == room and len(line.split()) == 6:
            x1, x2, y1, y2 = (int(v, 16) for v in line.split()[:4])
            out.append((x1 - 16, y1 - 32, x2 - 16, y2 - 32))
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--art", type=Path, default=REPO / "art" / "hd")
    ap.add_argument("--reference", type=Path, default=REPO / "art" / "reference")
    ap.add_argument("--show", action="store_true")
    args = ap.parse_args()
    lines = ["# where the original 112 x 112 picture sits in each painting: name, left, top, side (made by fit_art.py)"]
    for path in sorted(args.art.glob("scene_*.png")):
        stem = path.stem[len("scene_"):]
        if "_" in stem:
            continue  # a layer: it lines up with its scene's painting
        ref_path = args.reference / f"scene_{stem.upper()}.png"
        if not ref_path.exists():
            print(f"{path.name}: no reference {ref_path.name}, skipped")
            continue
        painting = Image.open(path).convert("RGB")
        s, x, y, side = fit(painting, Image.open(ref_path).convert("RGB"))
        lines.append(f"{path.name}  {x:.1f} {y:.1f} {side:.1f}  # match {s:.3f}")
        sure = "good" if s > 0.5 else "check it" if s > 0.3 else "poor: look at it"
        print(f"{path.name}: square at ({x:.0f}, {y:.0f}), side {side:.0f} of {painting.size}; match {s:.3f} ({sure})")
        if args.show:
            shown = painting.copy()
            draw = ImageDraw.Draw(shown)
            draw.rectangle((x, y, x + side, y + side), outline=(255, 0, 255), width=4)
            k = side / 112
            for (x1, y1, x2, y2) in hotspots(int(stem, 16)):
                draw.rectangle((x + x1 * k, y + y1 * k, x + x2 * k, y + y2 * k), outline=(0, 255, 0), width=3)
            shown.save(path.with_name(f"fit_{stem}.png"))
    (args.art / "fit.txt").write_text("\n".join(lines) + "\n")
    print(f"wrote {args.art / 'fit.txt'}")


if __name__ == "__main__":
    main()
