# Deja Vu: Reimagined

The NES detective game *Deja Vu* (1990), shown in a new way: widescreen rooms repainted with AI art, a 1940s
detective's desk for an interface, every word set in a real typewriter face, mouse play, GPU scaling and
shaders. Underneath, it's still the original game, running unchanged.

You need your own copy of the game (*Deja Vu (USA)* for the NES). Nothing from the game is included here.

**Discord:** `chrono.trigger` (project author)

<a href="https://recomplauncher.com"><picture><source media="(prefers-color-scheme: dark)" srcset="https://recomplauncher.com/assets/press/launcher/badge-light.svg"><img alt="Get it on RecompLauncher" src="https://recomplauncher.com/assets/press/launcher/badge-dark.svg" height="48"></picture></a>

![The street outside Joe's Bar: the original NES screen on the left, Deja Vu: Reimagined on the right](docs/screenshots/before_after.jpg)

**[Watch the trailer](https://github.com/rages4calm/deja-vu-reimagined/releases/download/v0.1.0/Deja-Vu-Reimagined-Trailer.mp4)** (1:18, 1080p60, recorded straight out of the game)

| | |
|---|---|
| ![Inside Joe's Bar](docs/screenshots/bar.jpg) | ![An apartment uptown](docs/screenshots/apartment.jpg) |
| ![Pete's All Nite Gunpalace](docs/screenshots/gunshop.jpg) | ![The street outside Joe's Bar](docs/screenshots/street.jpg) |

> **Work in progress.** The new interface works, and the first rooms are painted. The rest of the
> paintings are being made now. Until a room has its painting, it shows the original
> NES picture, large, in the same layout.

## Want the faithful version?

This started as a personal project, something I was making for myself. People wanted me to share it, so
here it is. But it's deliberately *not* the game as it was.

**To play *Deja Vu* exactly as it was on the NES, use the project this is built on,
[geno55/deja-vu](https://github.com/geno55/deja-vu).** It's a careful, faithful C port checked frame by
frame against the original, and all the hard work behind this one is theirs.

## What this is (and isn't)

It's hard to name, so here is what it is and how it's built:

- **Not a recomp.** A recompilation translates the game's machine code into a native program with a tool.
  Nothing here was recompiled.
- **Not just a decomp port.** [geno55/deja-vu](https://github.com/geno55/deja-vu) is the decompilation:
  the game's 6502 code taken apart and rewritten by hand in C, matching the original. This project
  starts from that code.
- **Not a remake.** A remake rebuilds the game in a new engine and writes the rules again. Here the
  original game logic still runs, untouched, and still decides everything: what you can click, what
  happens, what's said.

The best word for it is a **reimagining**: the same game, frame-exact underneath, presented again on
top. A new frontend reads the game's state (the room, the words it's typing, your inventory, the
clickable areas) and draws its own version of the screen. A click on the new screen becomes a click
on the original button or spot, so the game can't tell the difference.

## What's new

- **Painted widescreen rooms.** Each room is repainted at 3:2 with the original picture's framing in the
  middle, so every clickable spot is exactly where it always was. Doors, drawers and people that come
  and go are separate painted layers over the room, so every state of a room matches. So are objects
  you can take, like the coat and the gun.
- **A detective's desk for an interface.** The verbs are brass plaques on a notepad. When the game talks,
  its words are typed onto the paper at the game's own pace. Your inventory is a notebook page, the
  exits a floor-plan plate. All the text is set live in Courier Prime, so it's always correct and sharp
  at any size.
- **Mouse play.** Click the plaques and the room directly. The pointer turns into a magnifier over
  anything you can examine.
- **GPU rendering.** Any window size, crisp scaling, and built-in looks (sharp pixels, CRT, LCD), plus
  RetroArch `.slangp` shader presets through librashader.
- **The classic look is one key away.** F3 switches between the new layout and the original screen.

Everything from the faithful port still works: its settings, saves (compatible with emulator saves),
optional bug and typo fixes, widescreen, gamepads and the F1 menu.

## Download and play (Windows)

1. Download **DejaVu-Reimagined-…-Windows.zip** from the
   [releases page](https://github.com/rages4calm/deja-vu-reimagined/releases) and unzip it.
2. Run `DejaVu-Reimagined.exe`. The first time, it asks for your *Deja Vu (USA)* ROM and keeps what it
   needs, so you only do it once. (Or drop the ROM onto the program.)

Or get it through [RecompLauncher](https://recomplauncher.com), which sets up your ROM and backs up your
saves (`recomplauncher.json` tells it how).

Windows may warn about an unrecognized program, as it isn't signed: "More info", then "Run anyway".
The program-only zip is for updating an install you already have, keeping its art folder.

## Build it yourself

On Windows (it's the only system tried so far). You need [Rust](https://rustup.rs/) with the MSVC
toolchain, Visual Studio's C tools ("Desktop development with C++"), and
[clang](https://releases.llvm.org/) on your `PATH`.

```bash
git clone https://github.com/rages4calm/deja-vu-reimagined
```

```bash
cd deja-vu-reimagined/remaster
```

```bash
cargo build --release
```

Put your dump of *Deja Vu (USA)* in the repository's root folder as `Deja Vu (USA).nes`, then run:

```bash
target/release/dejavu-remaster "../Deja Vu (USA).nes"
```

The paintings and interface pieces aren't in the repository (they're hundreds of megabytes); they come
with the release download, in its `art` folder. Copy that folder next to the program you built, or into
the repository's `art/`. Without them it runs with the original NES picture in the new layout, or press
F3 for the classic screen.

| Key | What it does |
|---|---|
| F3 | switch between the new layout and the classic screen |
| F2 / Shift+F2 | next / previous look (sharp, CRT, LCD, shader presets) |
| F1 | settings menu |
| Esc | let go of the mouse (click the window to take it back) |

More in [remaster/README.md](remaster/README.md). The classic SDL2 build is still here and builds just
as it does upstream: see [docs/classic-port.md](docs/classic-port.md).

## How the art is made

**All of the art in this project was created by AI:** the room paintings, the door and object layers,
and the interface pieces (the desk, notepad, plaques, notebook and cursors). They were generated with
AI image tools using the game's own pictures as references. Each painting is then fitted back onto the
original picture, so every clickable area lines up. The code doesn't depend on the art: without it, the
game shows the original NES pictures.

`remaster/tools/art_plan.py` reads the game's tables and lists every painting, door layer and object
layer still needed. `remaster/tools/fit_art.py` fits a finished painting to the original picture.

## Community

**[R.A.I.D. — Retro AI Development](https://discord.gg/Ad9BwSzctP)** · a Discord for AI-assisted retro
reverse-engineering, decomp & recomp.

I post all my work there. Join to discuss projects, ask questions, and share ideas.

## Credits

- **[geno55](https://github.com/geno55) and contributors**, for [geno55/deja-vu](https://github.com/geno55/deja-vu):
  the matching disassembly, the C port of the game, the documentation of its data, and the
  frame-by-frame checks. This project is built on that work, and its history is kept here.
- ***Déjà Vu*** was created by **ICOM Simulations** (1985) and brought to the NES by **Kemco** (1990).
- **Courier Prime**, by the Courier Prime Project Authors, under the SIL Open Font License
  ([remaster/fonts/OFL.txt](remaster/fonts/OFL.txt)).
- **[librashader](https://github.com/SnowflakePowered/librashader)** (MPL-2.0) runs the RetroArch shader
  presets; **wgpu**, **winit**, **cpal**, **gilrs**, **fontdue** and **png** do the rest, each under its own
  license.
- **SDL2** (zlib license) powers the classic build. **Mesen2** (GPL-3.0) is used only by the comparison
  harness and isn't part of the game.
- The capsule warp the bug fixes mention was found by others and documented on TASVideos.

## License

The code is MIT; see [LICENSE](LICENSE). It keeps geno55's copyright notice alongside this project's.

This is a fan project, not affiliated with or endorsed by the owners of *Déjà Vu*. The game, its name,
pictures, text and music belong to them. None of it is in this repository: everything the game needs
comes from your own ROM.
