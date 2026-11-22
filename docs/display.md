# The display: frame, layout and keys

`Widescreen` (src/config.h) draws the game in a frame wider than the NES's 256 x 240. Nothing here
touches what the game draws: the PPU's 256 x 240 picture is rendered exactly as the checks against
Mesen2 expect, and only the window places it. The numbers live in `src/video_geometry.c`, with no SDL
in sight, so `tests/test_video_geometry.c` can check them on their own.

## The frame

The frame is `240 * W / H` NES pixels wide, rounded down and then up to an even number so the picture
lands exactly in the middle, kept between 256 (the picture) and 864 (32:9, wider than any monitor).
So 16:9 is 426, 16:10 is 384, 21:9 is 560, 32:9 is 854. The window is sized `frame x 240` times the
scale, and `SDL_RenderSetLogicalSize` does the scaling: pixels stay square at any window size, and
`IntegerScale = 1` (the default) only ever uses whole multiples. On a 1920 x 1080 screen the 426-wide
frame fits 4 times (1704 x 960) with it, and 4.5 times (1917 x 1080) with `IntegerScale = 0`.

Nothing is stretched and nothing new is invented: there is no art off the edge of the NES screen to
show — a room's picture is a 14 x 14 tile map (written to `$2082` by `draw_game_screen`, src/game.c)
and the rest of the nametable is the goods list, exits and text — so the extra width can only be the
game's own black, or the game's own pieces moved apart.

## The layout

`video_pieces` splits a room's screen along the two lines the game itself keeps clear, tile edges
where its own areas already end:

| Piece | The game drew it at | In a wide frame |
|---|---|---|
| room picture, menus, left border | x 0-143, y 0-151 | where a centred picture would put it |
| goods list, address book, right border | x 144-255, y 0-151 | hard against the frame's right edge |
| message text, commands, exits | x 0-255, y 152-239 | centred, unmoved |

Only the right column moves, by exactly the extra width, so the black it leaves behind is as wide as
the black at the left and the screen reads as one wide screen. Which lines to cut along was measured,
not guessed: over every room frame of `tests/movies/play_basics.moves` (8,434 of them), a run of drawn
pixels crosses a line through the middle of the room picture some 135 times a frame and through the
list some 26, while x 144 — where the list starts — is crossed 16 times a frame, exactly as often as
the bare border column at x 240 is, so it is only the screen's own border reaching past the split and
no content. Below the split, y 152 is crossed exactly twice a frame — the two columns of that border —
and y 153 already a hundred and ten times, where the message text begins (src/video_geometry.h calls
these `kLayoutSplitX` and `kLayoutSplitY`). What does cross is the room's border and the odd sprite
near the split, so a cursor sitting right on the line can look a pixel-group apart from its room for
a moment. That is the whole cost, and it buys the goods list a place at the right edge of the screen
instead of the middle.

Every other screen — the title, the file menus, the logo, the endings — is one RLE nametable drawn
across all 256 columns (`draw_rle_screen_2000`, src/screens.c), and stays in one piece, centred.
`g_room_on_screen` says which kind is up; `game_main` sets it around its `game_screen_loop` and
`game_reset` clears it.

## The pointer

With `MouseAndTouch` on, SDL reports the mouse in the frame's pixels; `video_pointer_x` takes it back
through the same pieces the picture went out through, so a click lands where it looks like it will.
Over the black between two pieces it counts as the nearer edge, and the game clamps the result to its
own cursor bounds anyway. Touch goes through `SDL_RenderWindowToLogical` first, since a finger's place
is a fraction of the window, not of the frame. The mouse is kept inside the pieces that are up: a
room's screen reaches the frame's right edge, any other screen stops where the picture does.

## The settings menu

`F1` opens a panel at the frame's right edge. The panel's model is `src/menu.c`: the rows, what they
hold, and a 5×7 capital font cut into the source the way `src/png.c` carries its own bytes — nothing
to load, and nothing for the window to know about words. The window paints it into a texture with one
logical pixel per font pixel, so it scales square with the picture; at twenty characters it is as wide
as its longest hint. A wide frame has black at the right for it to sit in; a stock 4:3 frame doesn't,
so there it covers the right of the picture — with the game stood still, as it does paused, that's
nothing lost.

It walks on the game's own buttons — the player's keys and the controller's — read as events, not
polled, so no press is too quick to land and a held one repeats at the system's own pace. Volume,
frame, scaling and fullscreen the window carries out as they're chosen; SwapAB and MouseAndTouch
belong to `main.c`, which reads them back through `platform_menu()` between frames. The menu writes
nothing to any file: what it sets rides until the run ends.

## What stays the same

`--no-window`, `--screenshot` without a window, and every check write the same 256 x 240 pixels with
`Widescreen` on or off or unset — the layout happens after `ppu_render_frame`, in the window only.
`Widescreen = off` (the default) draws one piece, centred, which is exactly the plain frame. The tests
compare a wide room frame against the plain frame of the same movie piece by piece, and a wide title
frame against the plain title pixel for pixel.
