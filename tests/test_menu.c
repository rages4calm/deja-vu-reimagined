// Walks the settings menu (src/menu.h) with the game's buttons fed in by hand: the cursor wraps,
// volume steps and stops at the ends, the ratio row walks its list both ways, the flips flip and
// only set the bits that belong to them, CLOSE closes, and every word it shows is words the
// window's own font can paint.
#include <stdio.h>
#include <string.h>

#include "menu.h"
#include "video_geometry.h"

static int failures;

#define CHECK(cond)                                                            \
  do {                                                                         \
    if(!(cond)) {                                                              \
      fprintf(stderr, "%s:%d: check failed: %s\n", __FILE__, __LINE__, #cond); \
      failures++;                                                              \
    }                                                                          \
  } while(0)

static int all_in_font(const char *text) {
  static const char kKnown[] = " 0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ%:/";
  for(const char *c = text; *c; c++) {
    if(!memchr(kKnown, *c, sizeof(kKnown) - 1)) {
      fprintf(stderr, "test_menu: \"%s\" has a '%c' the font can't paint\n", text, *c);
      return 0;
    }
  }
  return 1;
}

int main(void) {
  DvConfig settings;
  Menu menu;
  char text[kMenuRowText];
  config_defaults(&settings);

  menu_open(&menu, &settings);
  CHECK(menu.row == 0 && !menu.closed && menu.changed == 0);
  CHECK(menu.volume == 100);
  menu_row_value(&menu, 0, text, sizeof(text));
  CHECK(!strcmp(text, "100%"));

  // Volume: by fives, and the ends are ends.
  menu_turn(&menu, 1);
  CHECK(menu.volume == 95 && menu.changed == kMenuChangedSound);
  for(int i = 0; i < 30; i++) {
    menu_turn(&menu, 1);
  }
  CHECK(menu.volume == 0);
  menu.changed = 0;
  menu_turn(&menu, 1);
  CHECK(menu.volume == 0 && menu.changed == 0);  // nothing to give up
  menu_turn(&menu, 0);
  CHECK(menu.volume == 5);
  menu_pick(&menu);  // picking a step row steps
  CHECK(menu.volume == 10);

  // The cursor: wraps both ways, and there are the rows the header counts.
  menu_open(&menu, &settings);
  for(int i = 0; i < kMenuRows; i++) {
    menu_move(&menu, 0);
  }
  CHECK(menu.row == 0);
  menu_move(&menu, 1);
  CHECK(menu.row == kMenuRows - 1);
  CHECK(!strcmp(menu_row_name(&menu, kMenuRows - 1), "CLOSE"));

  // The ratio row, around its own list both ways, naming each stop as the settings would.
  menu.row = 1;
  const char *expected[] = {"FIT", "16:9", "16:10", "21:9", "32:9", "OFF"};
  for(int i = 0; i < 6; i++) {
    menu_turn(&menu, 0);
    menu_row_value(&menu, 1, text, sizeof(text));
    CHECK(!strcmp(text, expected[i]));
  }
  menu_turn(&menu, 1);  // and back the other way, one step at a time
  CHECK(!strcmp((menu_row_value(&menu, 1, text, sizeof(text)), text), "32:9"));
  // A ratio this list doesn't hold keeps its own name until the row is turned.
  menu.ratio_w = 5;
  menu.ratio_h = 4;
  CHECK(!strcmp((menu_row_value(&menu, 1, text, sizeof(text)), text), "5:4"));
  menu_turn(&menu, 0);
  CHECK(!strcmp((menu_row_value(&menu, 1, text, sizeof(text)), text), "OFF"));

  // The settings' own "fit" and "off", as they come from dejavu.ini, are stops on the list too.
  CHECK(!video_parse_ratio("fit", &settings.ratio_w, &settings.ratio_h));
  menu_open(&menu, &settings);
  CHECK(!strcmp((menu_row_value(&menu, 1, text, sizeof(text)), text), "FIT"));
  menu.row = 1;
  menu_turn(&menu, 0);
  CHECK(!strcmp((menu_row_value(&menu, 1, text, sizeof(text)), text), "16:9"));
  CHECK(!video_parse_ratio("off", &settings.ratio_w, &settings.ratio_h));
  menu_open(&menu, &settings);
  CHECK(!strcmp((menu_row_value(&menu, 1, text, sizeof(text)), text), "OFF"));

  // The flips: each sets only its own bit.
  menu_open(&menu, &settings);
  menu.row = 2;
  menu_turn(&menu, 0);
  CHECK(menu.integer_scale == 0 && menu.changed == kMenuChangedFrame);
  menu_turn(&menu, 1);
  CHECK(menu.integer_scale == 1);
  menu.row = 4;
  menu_turn(&menu, 0);
  CHECK(menu.swap_ab == 1 && menu.changed == (kMenuChangedFrame | kMenuChangedSwap));
  menu.row = 5;
  menu_pick(&menu);
  CHECK(menu.mouse_and_touch == 1 &&
        menu.changed == (kMenuChangedFrame | kMenuChangedSwap | kMenuChangedMouse));

  // CLOSE closes and changes nothing.
  menu_open(&menu, &settings);
  menu.row = kMenuRows - 1;
  int volume_was = menu.volume;
  menu_pick(&menu);
  CHECK(menu.closed && menu.changed == 0 && menu.volume == volume_was);

  // The words themselves: rows, values and hints, all paintable, none overflowing.
  menu_open(&menu, &settings);
  for(int row = 0; row < kMenuRows; row++) {
    CHECK(all_in_font(menu_row_name(&menu, row)));
    CHECK(*menu_row_name(&menu, row));
    menu_row_value(&menu, row, text, sizeof(text));
    CHECK(all_in_font(text));
    CHECK(*text);
  }
  menu_hint(&menu, 0, text, sizeof(text));
  CHECK(all_in_font(text) && strlen(text) < kMenuRowText);
  menu_hint(&menu, 1, text, sizeof(text));
  CHECK(all_in_font(text) && strlen(text) < kMenuRowText);

  // The font: an A has lit pixels, a space and an unknown character have none, and the edges
  // answer without running off the glyph.
  int lit = 0;
  for(int r = 0; r < 7; r++) {
    for(int c = 0; c < 5; c++) {
      lit += menu_glyph_bit('A', c, r);
    }
  }
  CHECK(lit >= 10 && lit <= 35);
  CHECK(!menu_glyph_bit(' ', 2, 3));
  CHECK(!menu_glyph_bit('a', 2, 3));   // the font holds capitals; the window writes in them
  CHECK(!menu_glyph_bit('Q', -1, 0));
  CHECK(!menu_glyph_bit('Q', 5, 0));
  CHECK(!menu_glyph_bit('Q', 0, -1));
  CHECK(!menu_glyph_bit('Q', 0, 7));

  if(failures) {
    fprintf(stderr, "test_menu: %d checks failed\n", failures);
    return 1;
  }
  printf("test_menu: every row walked, every word paintable\n");
  return 0;
}
