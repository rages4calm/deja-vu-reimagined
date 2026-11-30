# The classic port (SDL2)

> This is the faithful C port's own guide, from [geno55/deja-vu](https://github.com/geno55/deja-vu), kept
> here because the classic build still works in this repository exactly as it does there. For the
> faithful version itself, use that repository. Paths below are from the repository's root.


Play the NES version of *Deja Vu*, the point-and-click detective mystery, as a native program on your
computer, with no emulator. It's the original game rewritten in C, and it looks, sounds and plays like
the NES version.

You need your own copy of the game. The pictures, text, music and other large data aren't included: they
come from your own ROM.

## Download for Windows
1. Download the zip from the [releases page](https://github.com/geno55/deja-vu/releases) and unzip it.
2. Copy your dump of *Deja Vu (USA)* for the NES into that folder, and name it `Deja Vu (USA).nes`.
3. Run `dejavu.exe`.

Windows may warn you about an unrecognized program, because the download isn't signed.

After the first run, the game no longer needs your ROM. It keeps what it needs in `dejavu_assets.dat` next
to the program. That file is a copy of the game's data, so please don't share it.

## Build it yourself
On other systems, or to work on the game, build it from source. It takes a few minutes.

**1. Install the tools.** You need [Git](https://git-scm.com/downloads),
[CMake](https://cmake.org/download/) 3.20 or newer, [Python 3](https://www.python.org/downloads/) and a C
compiler (on Windows,
[Visual Studio](https://visualstudio.microsoft.com/downloads/) with "Desktop development with C++").

**2. Get the code.**

```bash
git clone https://github.com/geno55/deja-vu
```

```bash
cd deja-vu
```

**3. Add your game.** Copy your dump of *Deja Vu (USA)* for the NES into the `deja-vu` folder, and name it
`Deja Vu (USA).nes`.

**4. Install SDL2,** which provides the window, sound and controller support.

| System | Command |
|---|---|
| Windows | `python tools/fetch_sdl2.py` |
| Debian or Ubuntu | `sudo apt install libsdl2-dev` |
| macOS | `brew install sdl2` |

**5. Build the game.**

```bash
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
```

```bash
cmake --build build --config Release
```

**6. Play.** On Windows, run `build/Release/dejavu`. On Linux and macOS, run `build/dejavu`.

It has been played on Windows. Linux builds are tested automatically, and macOS builds less often.

## Controls

| NES | Keyboard | Game controller |
|---|---|---|
| D-pad | Arrow keys or WASD | D-pad or left stick |
| A | X | Right face button |
| B | Z | Bottom face button |
| Start | Enter or keypad Enter | Start or Menu |
| Select | Right Shift | Back or View |

Use the d-pad to move the cursor around the picture, the commands and your inventory, and press A to
click. Any of these keys can be changed, and up to four keys given to one button, in the `[Controls]`
section of `dejavu.ini` (see [Settings](#settings)).

You can also turn on the mouse and touch screens, with `MouseAndTouch` under [Settings](#settings). The
game's cursor then follows the pointer on every screen, and menus choose the row under it. The left button
is A and the right button is B. The system's mouse cursor is hidden and kept in the window: press Esc to
let it go, for example to move or close the window, and click in the window to take it back. On a touch
screen, the cursor follows your finger and lifting it clicks, and touching with a second finger is B.

To quit, close the window. Your save is written when the game stops. `P` pauses and unpauses at any
time, `M` mutes and unmutes, and `F12` saves a picture of the window — a `.bmp` and a `.png` side by
side — in the `screenshots` folder next to the program.

`F5` keeps the moment you're in and `F9` goes back to it — for going over a hard passage or an
experiment, not for saving: the moment lives in the window and dies with it, and it never touches
your save file ([Kept moments](saves.md#kept-moments)).

`F1` opens the settings menu at the right edge of the frame: volume, widescreen, integer scaling,
fullscreen, swapping A and B, and the mouse. The game stands still while it's open — the way it does
paused, and for the same reason — but the sound plays on, so the volume row can be heard as it moves.
The game's own buttons walk it, keys and controller alike, however you've remapped them: the d-pad
moves and turns, A or Start picks, B steps out and `F1` shuts it. Choices take effect on the spot,
for this run only — to keep one, put it in `dejavu.ini` (see [Settings](#settings)). On a stock 4:3
frame the panel sits over the right of the picture, since that's all the room there is; any wider
frame has black at the right for it to sit in instead.

## Saves
Your save is `saves/dejavu.sav` next to the program. To use another file, choose it with `--save`:

```bash
dejavu --save path/to/my-game.sav
```

Keep your own copy of any save you care about. The game also keeps `saves/dejavu.sav.bak`, the file as it
was when the game last started, but the next run replaces it.

**Emulator saves work in both directions.** The file is the game's 8 KB of save RAM, the same as an
emulator's `.sav`. Copy one over and rename it, in either direction. This has been tested with Mesen2;
other emulators should work the same way, but haven't been tried. More in [docs/saves.md](saves.md).

## Options
In these examples, `dejavu` means the program, so use its full path unless you're in its folder.

| Option | What it does |
|---|---|
| `dejavu path/to/rom.nes` | Uses this ROM, if yours isn't in the `deja-vu` folder when you build. You only need to do this once. |
| `--scale N` | Sets the window to N times the NES picture (the default is 3). You can also resize the window by dragging it. |
| `--save FILE` | Uses this save file. |
| `--config FILE` | Uses this settings file. |
| `--widescreen RATIO` | Draws the game in a wider frame, for a wide monitor: `off`, `fit`, or a ratio like `16:9`. The pixels stay square, and a room's screen spreads out to fill it (see [docs/display.md](display.md)). |
| `--fullscreen` | Shows the game on the whole desktop. `F11` and `Alt+Enter` also switch between window and full screen while playing. |
| `--help` | Lists every option. |

## Settings
Settings are in `dejavu.ini` next to the program, and the file says what each one does. To keep yours when
you update, copy it to `dejavu.user.ini` there: the game reads that one instead. Most of them can be
changed while playing too — `F1` opens the [menu](#controls) in the window, which takes choices at once
and keeps them for that run only, writing nothing anywhere.

| Setting | Default | What it does |
|---|---|---|
| `FixText` | `0` | With `1`, corrects the original's typos, grammar, punctuation and inconsistent spellings. It doesn't affect saves. |
| `FixBugs` | `0` | With `1`, fixes the original's save check, where a damaged save file is erased or hangs the game, and the capsule warp, which breaks the room you are in when you use the capsules on medicine you haven't taken. Speedruns use that warp. |
| `MouseAndTouch` | `0` | With `1`, you can play with the mouse or a touch screen as well as the buttons (see [Controls](#controls)). It doesn't affect saves, and `--movie` ignores it. |
| `Widescreen` | `off` | The frame the game is drawn in, for a wide monitor: `off` (the NES's own), `fit` (as wide as the window), or a ratio like `16:9`. Pixels are never stretched, and a room's screen spreads out into the extra width (see [docs/display.md](display.md)). It doesn't affect saves. |
| `Fullscreen` | `0` | `0` a window, `1` the whole desktop, `2` the monitor's own mode. `F11` and `Alt+Enter` switch to the window while playing and back to this on the next start. |
| `IntegerScale` | `1` | With `1` the picture is only ever 2x, 3x, 4x its size, the sharpest it gets. With `0` it fills the window or screen exactly. Pixels stay square either way. |
| `Volume` | `100` | How loud, in percent: `100` is exactly what the game made, `0` is silence. The same sounds at the same times at any setting, and `--audio-wav` is always the game's own samples. `M` mutes and unmutes while playing. |
| `SwapAB` | `0` | With `1`, B does A's work and A does B's — keys, controller and mouse together, for hands whose fingers rest the other way round. Recorded movies and saves are untouched. |
| `KeyUp` ... `KeySelect` | arrows, WASD... | The keys each NES button answers to, by name (`x`, `kp_enter`, `right shift`, ...), up to four per button, separated by commas. A game controller always works whatever you write. |

## How close is it to the NES?
The game was compared frame by frame with the original running in the Mesen2 emulator, using two recorded
speedruns. The picture matched pixel for pixel, apart from 11 frames in the run that relies on glitches.
The colors and sound were also compared by eye and ear. The game's own bugs, typos and quirks are kept, unless you turn on the fixes under
[Settings](#settings).

There are a few differences:
- **Slow moments are faster.** Work that took the NES more than a frame now finishes at once, most
  noticeably when the game writes to save RAM.
- **Starting up is slightly quicker,** by a fraction of a second.
- **Sound timing is slightly different within a frame.** The notes are the same and come at the same
  times, and you shouldn't be able to hear the difference.

The speedruns don't reach every path through the game, so if something plays differently from the NES, it
may be a bug in this version.

## If something goes wrong

| What you see | What to do |
|---|---|
| `built without SDL2, so there's no window` | Do step 4, then repeat step 5. |
| `this needs your own Deja Vu (USA) ROM` | Put your ROM next to the program, named `Deja Vu (USA).nes`, or run the game once as `dejavu path/to/rom.nes`. |
| `isn't Deja Vu (USA)` or `isn't the size of Deja Vu (USA)'s ROM` | It must be the USA version for the NES. To check it, run `python tools/check_rom.py path/to/rom.nes`. The header doesn't matter, so any correct dump passes. |
| `isn't 8 KB, so it isn't a save of this game` | The game leaves that file alone, so move it away or name another with `--save`. |
| A save you wanted is gone | Look in the `saves` folder next to the program. Saves from older versions stay as `dejavu.sav` in the folder you ran the game from, and the game goes on using one if you start it there. |

## For developers
This game was rebuilt from a matching disassembly and checked against the original.
[docs/development.md](development.md) covers building the tests, rebuilding the ROM from the assembly
and running the comparison harness.

## License
MIT; see [LICENSE](../LICENSE). *Deja Vu* itself belongs to its owners, and the large data has to come from your
own ROM. Mesen2 (GPL-3.0) is used only by the comparison harness and isn't part of the game.
