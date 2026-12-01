# Deja Vu on the GPU (Rust + wgpu)

The same game as the C build (`../src`), in a window drawn by wgpu instead of SDL2. `main.c` still does
everything (ROM, settings, saves, the frame loop); `src/platform.rs` answers `../src/platform.h`
the way `../src/platform_sdl.c` does, so keys, F1 menu, pause, F5/F9, F12, mouse and touch all match.

What's different: the picture reaches the GPU as the PPU's palette indices (`dv_picture_indexed`),
and is drawn in two passes:

1. `shaders/compose.wgsl`: indices → colors, laid out in the frame as `video_geometry.c` says
   (widescreen pieces), plus the settings panel, at one texel per NES pixel.
2. `shaders/present.wgsl`: that frame onto the window with square pixels. This is the pass a shader
   chain (CRT, ScaleFX) replaces.

## Looks (shaders)

`[Remaster] Shader` in `dejavu.ini` picks how the picture is drawn, and F2 / Shift+F2 cycle while
playing (the title bar names the current one):

- `nearest`, `sharp`, `crt`, `lcd`: built in (`shaders/present.wgsl`), written for this game.
- Any RetroArch slang preset (`.slangp`) in a `shaders` folder next to the program, run by
  [librashader](https://github.com/SnowflakePowered/librashader). Copy a preset with the files it
  names from [libretro/slang-shaders](https://github.com/libretro/slang-shaders) and pick it by file
  name (`Shader = crt-lottes.slangp`). None ship with the game: those shaders carry their own licenses.

F12 saves what the window shows, look and all.

## Remastered layout and paintings

On a room's screen the window uses the remastered layout (F3 switches to the classic one and back;
`[Remaster] Layout = classic` starts there): the room's picture large on the left, the command panel
under it and the goods list on the right, both crisp at whole multiples of the NES's pixels.

The picture is a painting when `art/hd` has one for the scene on screen (`scene_NN.png`, NN in hex),
widescreen, with the original picture somewhere inside it. `remaster/tools/fit_art.py` finds where and
writes `art/hd/fit.txt` (`--show` draws the found square and the room's hotspots on a copy, to check);
clicks map through that square, so every hotspot stays on its object. Objects the game draws as
sprites (the coat) are drawn over the painting, or replaced by a painted layer (`scene_00_coat.png`)
while the game shows them. Doors work the same way: a room is painted once, and each state the game
shows with a different picture (a door open, someone in the doorway) is a layer over it,
`scene_BB_door_DD.png`, shown while the game would show picture DD. Object layers can name their
sprite too, `scene_4A_obj_20.png`. A click anywhere on a painted object goes to that object's own
clickable area, which can be as small as 8 x 8 NES pixels, so a painting that puts it a little to one
side still clicks the way it looks. `remaster/tools/art_plan.py` lists what's left to paint.
`dejavu-remaster --export-scenes art/reference --rom ROM --movie FILE.inp` writes the reference
pictures and 3:2 guides it uses (game data: never committed).

The folder is `[Remaster] Art` if set, else `art/hd` next to the program, else the repository's
`art/hd` when running from `target/release`.

## Build and run

Needs Rust (MSVC target), Visual Studio's C headers, and clang on `PATH` (the C uses GNU asm in
`coro.c`, as the CMake build does).

```
cargo build --release
target/release/dejavu-remaster "../Deja Vu (USA).nes"
```

`dejavu.ini` goes next to the program, as with the C build. All of the C build's options work.

## Checked so far

- `nearest` is byte-identical to the SDL build (16:9 room, `play_basics.inp`, 3,000 frames); `sharp` matches
  it at a whole-number scale, as it should; `crt`, `lcd`, crt-lottes and zfast-crt each render.
- The mouse is held over the game with ClipCursor on Windows (winit's own grab pinned it in place).

- Played by hand: the first room (coat, take, leave), mouse, F2. Sound and gamepad are wired as in
  the SDL build but not yet tried by hand.
