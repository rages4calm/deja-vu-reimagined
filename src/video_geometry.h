// The frame the picture is drawn in: the NES's own 256 x 240, or a wider one. In a wide one the
// game's own screen is spread out where it has room to be spread out (see the layout below), and the
// black the game already draws stays black. Nothing here needs the window: the numbers can be checked
// on their own (tests/test_video_geometry.c), and the window only carries them out. Why it works this
// way, and what was measured to decide it, is in docs/display.md.
#ifndef DV_VIDEO_GEOMETRY_H
#define DV_VIDEO_GEOMETRY_H

#include "ppu_render.h"

enum {
  // Never narrower than the picture, and never wider than 32:9 of it: past that the picture would
  // be a strip in the middle of a black field, which no monitor asks for.
  kFrameMinWidth = kScreenWidth,
  kFrameMaxWidth = 864,  // 32:9 of 240 rows, rounded up to an even number
  // What a player asks for instead of a ratio, in ratio_w.
  kRatioStock = 0,  // the NES's own frame: 256 x 240
  kRatioFit = -1,   // the window's own, whatever it is and however it is being dragged

  // Where the game's own screen has nothing between its areas, in pixels. A room's picture is 14 tiles
  // from column 2, the goods list and the address book start at column 18 and end at row 18, and the
  // message text, the commands and the exits begin at row 19. These are tile edges, and of every line
  // the screen could be cut along they are the ones least cut across: run over every room in the play
  // scripts, a line here is crossed by something being drawn about a hundredth as often as a line
  // through the picture or the list is (docs/display.md). Anything that does cross one is the odd
  // sprite or a line of the room's name, and the most that happens is one of them sits slightly apart
  // from where it belongs.
  kLayoutSplitX = 18 * 8,
  kLayoutSplitY = 19 * 8,
  kMaxLayoutPieces = 3,
};

// A rectangle of the game's picture, and where in the frame it goes. A frame that isn't wide, or a
// screen that isn't a room, is one piece at the picture's own size, centred.
typedef struct VideoPiece {
  int src_x, src_y, width, height;
  int x, y;
} VideoPiece;

// Nonzero while a room's screen is what the PPU is showing, which the game's own loop says
// (game_main, src/game.c). Only that screen has areas that can be pulled apart. Every other screen —
// the title, the menus around it, the ending — is drawn across all 256 columns and stays in one piece.
extern int g_room_on_screen;

// Reads what the player typed for the frame's ratio: "off", "stock", "nes" or "4:3" for the NES's
// own, "fit", "window" or "auto" for the window's, or "16:9", "16:10", "21:9", "32:9" and so on.
// Sets *ratio_w and *ratio_h to the two numbers, or to kRatioStock or kRatioFit for the first two.
// Returns 0, or -1 for a name it can't use.
int video_parse_ratio(const char *text, int *ratio_w, int *ratio_h);

// The width of the frame in NES pixels: the picture's rows times the ratio, rounded down and then up
// to an even number so the picture lands exactly in the middle, kept inside [256, 864]. kRatioStock
// is the NES's own; kRatioFit takes the ratio from the window's own size, which had better both be
// positive.
int video_frame_width(int ratio_w, int ratio_h, int window_width, int window_height);

// The picture's left edge in a frame of that width. The frame and the picture are both even, so this
// is exact: there is the same black at both sides.
int video_left_edge(int frame_width);

// The pieces to draw into a frame of that width, in the order to draw them, up to `max` of them;
// returns how many there are. The picture goes where a plain letterbox would put it, centred, and one
// piece of a room's screen is moved: everything right of the split and above it — the goods list and
// the address book — goes hard against the frame's right edge instead, which opens black out where the
// game draws black anyway. Any other screen, and any frame no wider than the picture, is one piece.
int video_pieces(int frame_width, VideoPiece *pieces, int max);

// Where a pointer at x, y in a frame of that width lands on the picture. Over the black between two
// pieces it counts as the edge of the nearer one, so the game's cursor goes where you would expect
// rather than stopping short. (The game clamps it again to where its own cursor can go.)
int video_pointer_x(int x, int y, int frame_width);

#endif  // DV_VIDEO_GEOMETRY_H
