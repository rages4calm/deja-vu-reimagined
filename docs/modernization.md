# Déjà Vu: Remastered — modernization plan (draft, 2026-11-29)

This plan builds a modern edition on top of the port without giving up the frame-exact classic game.
The classic core stays. A remaster layer reads the game's state and draws a new presentation over it.
**One key switches between Classic and Remastered at any moment.** That toggle is the feature every
well-liked remaster was built around: Monkey Island 2 SE, Grim Fandango Remastered, and Shadowgate
2014's Retro Mode, which is the official precedent from this game's own series.

## Where the port stands
- **The C is complete.** All reachable code is C: 526 of 577 code routines. The other 51 are dead
  code, or labels inside routines that are already ported. The 6502 core only runs for glitches,
  frames where the NMI interrupt lands mid-routine, and one bug kept on purpose.
- **Already there:** widescreen frame, integer scaling, fullscreen, mouse and touch, the F1
  settings menu, F5/F9 kept moments, FixText, FixBugs, SwapAB, volume.
- **The widescreen is thin.** A room picture is only 14x14 tiles (112x112 px at x16–127,
  y32–143). The extra width is black, and only the inventory list moves over. Real widescreen
  needs new art and a new layout, not a wider frame.
- **Everything the game knows is in RAM** (`g_nes.ram`):
  - room `$0514`, scene `$0515`, the current picture's tiles `$0554`, object sprites `$C5`
  - flags `$0450`/`$0480`/`$0490`, inventory `$04C0`
  - A renderer can read all of it once a frame, read-only, without disturbing the game.
- **The content:** 78 rooms, 156 scene pictures, 288 hotspots (plain rectangles, 6 bytes each,
  bank 2 `$9C00`), 636 messages, 616 scripts, 105 script opcodes.

## On Rust
Most well-known decomps (sm64, OoT, zelda3) are C, and the ports grew around them rather than
rewriting them. Rewriting this core in Rust is possible, but it costs the one thing that makes
this port trustworthy: the Mesen2 comparison at every NMI. The ported C still mimics 6502
registers so that comparison works.

**Recommendation:** keep the C core as the source of truth. Write the new frontend in whatever
language fits it best. A Rust frontend is a strong option, because librashader (RetroArch shaders)
and wgpu are both native Rust. It would link `dv_core` as a static library and read RAM after each
`emu_run_frame`. The alternative is to stay in C on SDL3's GPU API, with librashader's C API.

## Phase 0 — Foundation (unlocks everything else)
1. **GPU renderer with shaders.**
   - Replace `paint_frame`/`draw_frame` (platform_sdl.c:567–596).
   - Upload the frame as **indexed** pixels (R16 texture plus a 512-entry palette lookup), not
     ARGB. Shaders then get palette indices, which allows palette swaps, colorblind modes and
     per-layer effects.
   - Run librashader on top, so the CRT-Royale / Guest / ScaleFX / xBRZ presets work. Choose them
     in the menu.
   - None of this touches the frame-exact output: the harness checks stop at `ppu_render_frame`.
2. **Overlay UI framework**, following the gamedev `game-ui-ux` skill:
   - Screens kept as a stack, so only the top screen takes input.
   - Gamepad focus on every screen.
   - Text at 18 px or larger at 1080p, scalable to 200%, and contrast of at least 4.5:1.
   - Real fonts (stb_truetype/FreeType) instead of the 5x7 menu font.
   - The F1 menu's frozen-overlay pattern (platform_sdl.c:644–760) is the starting point.
3. **RAM event bus.** Compare the watched RAM each frame and emit events: `room_changed`,
   `scene_changed`, `item_gained`/`lost`, `flag_set`, `message_shown`, `died`. Every remaster
   feature listens to these, and none of them polls. This is the skill's "HUD from events" rule,
   and it keeps the remaster layer out of the game logic.
4. **Classic/Remastered toggle key** (Tab or Select), plus per-feature switches the way
   Shadowgate's Retro Mode works.

## Phase 1 — Speed and mouse (quick wins)
- **Instant text.** Text costs about 3 frames a character (one for the arrow plus
  `text_delay` = 2, at text.c:572–622), roughly 1.3 s a line. Options: Classic, Fast (0 delay),
  Instant (page appears at once).
- **Fast transitions.** A scene change is about 14 frames of dissolve plus waits. The safest
  speed-up is a **turbo driver**: run several `emu_run_frame`s per displayed frame while text or a
  dissolve is going, and resample the sound. Game logic stays identical frame for frame. In
  Remastered, swap the tile dissolve for a 150 ms cross-fade.
  - These options are read only by `dejavu`, never by the harness, and are forced off under
    `--movie`, as MouseAndTouch is.
- **A real clicker interface:**
  - The cursor names what it's over ("Coat", "Door to alley"), from the same rectangle test the
    game uses (`cursor_in_hotspot`), run without side effects.
  - **Hotspot reveal key** that outlines every hotspot in the room, as Monkey Island SE does.
  - **Right-click verb wheel** at the cursor (Examine / Open / Take / Use / Hit / Speak...),
    so you never travel to the verb panel.
  - **Drag an item onto the picture** = "Use X on Y" in one gesture.
  - Double-click an exit to go through it. Keyboard shortcuts for the verbs (E/O/T/U...).
- **Message log** of every line shown, which you can scroll back through.

## Phase 2 — Remastered presentation (the HD look, hotspots kept)
- **New widescreen layout** made for 16:9:
  - A large picture panel, with modern side panels for verbs, inventory and exits.
  - Room text in a proper box that never covers the picture.
  - The NES layout stays one key away.
- **HD scene art keyed by scene ID** (`$0515`), with tile patches and object sprites as separate
  layers so doors, items and people stay dynamic.
  - Each pack image is mapped to the NES 112x112 picture rectangle by one transform. Hotspot
    rectangles go through the same transform, so **every click lands where it always did** without
    editing any hotspot data. This is how Mesen HD packs keep click maps intact.
  - Art pipeline: 156 scenes. Use each NES frame (F12 already saves PNGs) as the composition
    reference for image generation (Gemini/nanobanana), then tune the picture panel's aspect to
    taste. Start with a 5-room pilot (bathroom, mirror, restaurant, office, alley) before doing
    all 156.
  - Item cards: an HD close-up when you examine something.
- **Audio:** an arranged-music pack that the game's sound IDs switch between, the way Mesen HD
  packs' `<bgm>`/`<sfx>` work, with the NES chiptune toggle kept.

## Phase 3 — Detective features (more fun)
- **Case notebook.** Clues are logged automatically from flags and messages, such as addresses
  found, notes read and names learned. Optionally, a **Golden Idol-style deduction board**:
  before going to the police station, the player assembles who did what, and the game says only
  how many answers are wrong.
- **Tiered hints** (nudge → direction → answer). They are keyed on story flags, so they know
  where you are and never spoil ahead, as in Thimbleweed Park and Return to Monkey Island.
- **City map** of the cab destinations (Westend, Peoria, Sherman, Auburn) and the rooms you've
  visited, for reference. It is not fast travel, because cab fares and the mugger are part of
  the puzzle.
- **Deaths as a feature.** MacVentures are known for creative deaths. Add a **Death Gallery**
  that collects each one, and **"Back to before that"**, a one-click rewind on death built on
  kept moments plus an in-memory ring buffer.
- **Autosave** on every room change, achievements, and an **art/extras viewer**.

## Phase 4 — Mods and new content
- **Mod packs** as folders or zips holding:
  - text patches in `tools/roundtrip.py`'s formats (messages, scripts, hotspots, scenes, layouts)
  - HD art
  - audio
  - a manifest

  The packs load at start-up like `text_fixes_apply` already does. Load order and a mod menu sit
  in the new UI.
- **Make room for new content.** PRG is fixed at 128 KB, and the message and script tables are
  full. Grow the PRG image towards MMC3's 512 KB (it needs a fix to the fixed-bank mapping and a
  new asset-pack version). New rooms and scripts can then be written in the game's own script
  language, and saves keep working.
- **Name the unnamed opcodes** (many are still `op_XX`), so scripts are something people can
  write.
- **Ideas for new content:**
  - **Hardboiled mode.** The original 1985 Mac version had a time limit, a poison working through
    Ace's system, and the NES version removed it. Bring it back as an optional mode, plus
    Ironman (no saves).
  - **The cutting-room floor.** There's an unused message viewer (`unreferenced_9847`), and about
    100 messages that no script names. These are candidates only, since 13 C call sites also
    print fixed messages. Check them, then show what's really unused as an extras page.
  - **Original new material:**
    - an epilogue after Vickers confesses
    - flashback interludes that pay off the amnesia
    - alternate endings driven by the deduction board

    These must be original writing. Don't rebuild Déjà Vu II, which is its own copyrighted game
    and was never released on NES.

## Order and first step
Phase 0 first: GPU renderer, overlay framework and event bus. Then Phase 1, which makes the game
feel modern within days. Phase 2's 5-room HD pilot then shows whether the art direction holds up
before all 156 scenes are committed to.

Before building, decide one thing: **a Rust frontend (wgpu + librashader) over the C core, or stay
in C on SDL3 GPU.**

## Sources
- Remakes: Shadowgate 2014 (store.steampowered.com/app/294440); Déjà Vu MacVenture Series 2015
  (store.steampowered.com/app/343820); 8-bit Adventure Anthology (tcrf.net/8-bit_Adventure_Anthology:_Volume_1);
  Monkey Island 2 SE Q&A (gamespot.com); Grim Fandango Remastered review (gameinformer.com);
  Return to Monkey Island hint book (progameguides.com); Thimbleweed Park hints (blog.thimbleweedpark.com/hints_and_dialogs.html);
  Golden Idol (thinkygames.com/games/the-case-of-the-golden-idol).
- Ports: Ship of Harkinian (github.com/HarbourMasters/Shipwright); Zelda64Recomp mods
  (github.com/Mr-Wiseguy/Zelda64Recomp); sm64coopdx Lua mods; Render96 DynOS packs; zelda3
  (github.com/snesrev/zelda3); SpaghettiKart track editor.
- Rendering: Mesen HD packs (mesen.ca/docs/hdpacks.html); librashader (docs.rs/crate/librashader).
- Déjà Vu II's unreleased NES port (lostmediawiki.com); the NES removed the Mac time limit (Wikipedia).
