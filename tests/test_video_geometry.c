// Checks the wide frame's numbers (src/video_geometry.h). No window and no ROM.
#include <stdio.h>
#include <string.h>

#include "video_geometry.h"

static int failures;

#define CHECK(cond)                                                            \
  do {                                                                         \
    if(!(cond)) {                                                              \
      fprintf(stderr, "%s:%d: check failed: %s\n", __FILE__, __LINE__, #cond); \
      failures++;                                                              \
    }                                                                          \
  } while(0)

// What video_parse_ratio says about a name: 12345 for a name it can't use, else the two numbers.
static void ratio(const char *text, int w, int h) {
  int got_w = 12345, got_h = 12345;
  if(video_parse_ratio(text, &got_w, &got_h)) {
    CHECK(w == 12345 && h == 12345);
    CHECK(got_w == 12345 && got_h == 12345);  // it leaves the answer alone when it says no
    return;
  }
  CHECK(w != 12345 || h != 12345);
  CHECK(got_w == w && got_h == h);
}

int main(void) {
  // The names, as the settings file and --widescreen document them.
  ratio("off", kRatioStock, kRatioStock);
  ratio("stock", kRatioStock, kRatioStock);
  ratio("4:3", kRatioStock, kRatioStock);  // 4:3 means "not wide": the NES's picture is 16:15
  ratio("0", kRatioStock, kRatioStock);
  ratio("FIT", kRatioFit, kRatioFit);  // case doesn't matter
  ratio(" fit ", kRatioFit, kRatioFit);
  ratio("16:9", 16, 9);
  ratio(" 16:9 ", 16, 9);  // spaces around it are what a shell leaves there
  ratio("16:10", 16, 10);
  ratio("21:9", 21, 9);
  ratio("32:9", 32, 9);
  ratio("5:4", 5, 4);
  // What a player might type by mistake.
  ratio("", 12345, 12345);
  ratio("wide", 12345, 12345);
  ratio("16", 12345, 12345);
  ratio("16:", 12345, 12345);
  ratio(":9", 12345, 12345);
  ratio("16/9", 12345, 12345);
  ratio("16:0", 12345, 12345);
  ratio("-16:9", 12345, 12345);
  ratio("16:9x", 12345, 12345);
  ratio("16:9 and more", 12345, 12345);
  ratio(NULL, 12345, 12345);

  // The frame the picture is drawn in, in NES pixels. Every one of these keeps the pixels square:
  // the width is always the picture's 240 rows times the ratio it was asked for.
  CHECK(video_frame_width(kRatioStock, kRatioStock, 1920, 1080) == 256);
  CHECK(video_frame_width(kRatioStock, 1, 0, 0) == 256);  // a window it knows nothing about
  CHECK(video_frame_width(4, 3, 0, 0) == 320);
  CHECK(video_frame_width(16, 10, 0, 0) == 384);
  CHECK(video_frame_width(16, 9, 0, 0) == 426);
  CHECK(video_frame_width(21, 9, 0, 0) == 560);
  CHECK(video_frame_width(32, 9, 0, 0) == 854);
  // Round down, then up to even, so the picture is never a pixel off centre.
  CHECK(video_frame_width(257, 240, 0, 0) == 258);
  // "Fit", from the window's own size: the ratios of the monitors people actually have.
  CHECK(video_frame_width(kRatioFit, kRatioFit, 1280, 720) == 426);
  CHECK(video_frame_width(kRatioFit, kRatioFit, 1920, 1080) == 426);
  CHECK(video_frame_width(kRatioFit, kRatioFit, 2560, 1080) == 568);
  CHECK(video_frame_width(kRatioFit, kRatioFit, 3360, 1440) == 560);  // 21:9 exactly
  CHECK(video_frame_width(kRatioFit, kRatioFit, 3440, 1440) == 574);  // the 21.5:9 monitor
  CHECK(video_frame_width(kRatioFit, kRatioFit, 256, 240) == 256);
  CHECK(video_frame_width(kRatioFit, kRatioFit, 0, 0) == 256);
  // The limits: never narrower than the picture, never wider than 32:9 of it.
  CHECK(video_frame_width(kRatioFit, kRatioFit, 600, 1000) == 256);
  CHECK(video_frame_width(1, 2, 0, 0) == 256);
  CHECK(video_frame_width(16, 15, 0, 0) == 256);  // what the NES's own frame works out to
  CHECK(video_frame_width(64, 9, 0, 0) == 864);
  CHECK(video_frame_width(kRatioFit, kRatioFit, 8000, 1000) == 864);

  // Where the picture sits, and where a pointer in the wide frame lands on it, with the game's own
  // screens left as they are.
  CHECK(video_left_edge(256) == 0);
  CHECK(video_left_edge(426) == 85);
  CHECK(video_left_edge(864) == 304);
  CHECK(video_pointer_x(0, 50, 256) == 0);
  CHECK(video_pointer_x(128, 50, 256) == 128);
  CHECK(video_pointer_x(300, 50, 256) == 255);
  CHECK(video_pointer_x(85, 50, 426) == 0);
  CHECK(video_pointer_x(340, 50, 426) == 255);
  CHECK(video_pointer_x(200, 50, 426) == 115);
  CHECK(video_pointer_x(0, 50, 426) == 0);    // over the black at the left is the left edge
  CHECK(video_pointer_x(425, 50, 426) == 255);
  CHECK(video_pointer_x(863, 50, 864) == 255);
  CHECK(video_pointer_x(0, 200, 426) == 0);   // the same along the bottom, where the text goes
  CHECK(video_pointer_x(425, 200, 426) == 255);

  // A room's screen, spread out: the goods list goes to the right edge and everything else stays
  // where a letterbox would put it.
  g_room_on_screen = 1;
  {
    VideoPiece plain[kMaxLayoutPieces];
    CHECK(video_pieces(256, plain, kMaxLayoutPieces) == 1);  // no room for a wider layout
    CHECK(plain[0].x == 0 && plain[0].src_x == 0 && plain[0].width == 256);

    VideoPiece wide[kMaxLayoutPieces];
    int split_x = kLayoutSplitX, split_y = kLayoutSplitY, list = 256 - split_x;
    CHECK(video_pieces(426, wide, kMaxLayoutPieces) == 3);
    CHECK(wide[0].src_x == 0 && wide[0].src_y == 0 && wide[0].width == split_x && wide[0].height == split_y);
    CHECK(wide[0].x == 85 && wide[0].y == 0);  // the room's picture, centred in what's left
    CHECK(wide[1].src_x == split_x && wide[1].src_y == 0 && wide[1].width == list && wide[1].height == split_y);
    CHECK(wide[1].x == 426 - list && wide[1].y == 0);  // the goods list, hard against the right edge
    CHECK(wide[2].src_x == 0 && wide[2].src_y == split_y && wide[2].width == 256 && wide[2].height == 240 - split_y);
    CHECK(wide[2].x == 85 && wide[2].y == split_y);  // the text, the commands and the exits, centred
    // Nothing is drawn twice, and nothing is left out: the pieces are the picture, apart.
    CHECK(wide[0].x + wide[0].width <= wide[1].x);
    CHECK(wide[1].x + wide[1].width <= 426);
    CHECK(wide[0].width * wide[0].height + wide[1].width * wide[1].height +
              wide[2].width * wide[2].height == 256 * 240);

    // The pointer, back through the same layout.
    CHECK(video_pointer_x(85 + 16, 50, 426) == 16);          // the room's picture, where it was
    CHECK(video_pointer_x(85 + split_x - 1, 50, 426) == split_x - 1);
    CHECK(video_pointer_x(426 - list + 1, 50, 426) == split_x + 1);  // the list, where it now is
    CHECK(video_pointer_x(425, 50, 426) == 255);
    CHECK(video_pointer_x(0, 50, 426) == 0);
    CHECK(video_pointer_x(85 + split_x - 1, 50, 426) == split_x - 1);  // the black between two is the
    CHECK(video_pointer_x(wide[1].x, 50, 426) == split_x);              // nearer edge of the two
    CHECK(video_pointer_x(85 + 16, 200, 426) == 16);          // the bottom is unshifted
    CHECK(video_pointer_x(85 + 200, 200, 426) == 200);
    // A frame so wide the list has a lot of black to itself: the split stays where the game's is.
    VideoPiece ultrawide[kMaxLayoutPieces];
    CHECK(video_pieces(854, ultrawide, kMaxLayoutPieces) == 3);
    CHECK(ultrawide[0].x == (854 - 256) / 2 && ultrawide[1].x == 854 - list);
    CHECK(video_pointer_x(853, 50, 854) == 255);
    CHECK(video_pointer_x((854 - 256) / 2, 50, 854) == 0);
  }

  // Any other screen — the title, the menus, the ending — is drawn across all 256 columns, so a wide
  // frame holds it in one piece, centred, however wide it is.
  g_room_on_screen = 0;
  {
    VideoPiece one[kMaxLayoutPieces];
    CHECK(video_pieces(854, one, kMaxLayoutPieces) == 1);
    CHECK(one[0].src_x == 0 && one[0].src_y == 0 && one[0].width == 256 && one[0].height == 240);
    CHECK(one[0].x == (854 - 256) / 2);
    CHECK(video_pointer_x(853, 50, 854) == 255);
    CHECK(video_pointer_x(299, 50, 854) == 0);
  }

  if(failures) {
    fprintf(stderr, "test_video_geometry: %d checks failed\n", failures);
    return 1;
  }
  printf("test_video_geometry: all checks passed\n");
  return 0;
}
