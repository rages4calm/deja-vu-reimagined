// See menu.h. Numbers and words only; the window does the painting, and tests/test_menu.c walks
// this through with the game's buttons fed in by hand.
#include "menu.h"

#include <stdint.h>
#include <stdio.h>
#include <string.h>

#include "video_geometry.h"

enum { kFontWidth = 5, kFontHeight = 7 };

// One glyph per character the menu's own words use, in the order the table below names, seven
// rows of five pixels as a byte's low five bits. Hand-cut capitals: the window has no font of
// its own, and a picture off a frozen menu can wait for nothing to load.
static const uint8_t kFont[][kFontHeight] = {
    { 0, 0, 0, 0, 0, 0, 0 },  //
    { 14, 17, 19, 21, 25, 17, 14 },  // 0
    { 4, 12, 4, 4, 4, 4, 14 },  // 1
    { 14, 17, 1, 2, 4, 8, 31 },  // 2
    { 30, 1, 2, 6, 1, 17, 14 },  // 3
    { 2, 6, 21, 31, 1, 1, 1 },  // 4
    { 31, 16, 30, 1, 1, 17, 14 },  // 5
    { 6, 8, 16, 30, 17, 17, 14 },  // 6
    { 31, 1, 2, 4, 8, 8, 8 },  // 7
    { 14, 17, 17, 14, 17, 17, 14 },  // 8
    { 14, 17, 17, 15, 1, 2, 14 },  // 9
    { 14, 17, 17, 31, 17, 17, 17 },  // A
    { 30, 17, 30, 17, 17, 17, 30 },  // B
    { 14, 17, 16, 16, 16, 17, 14 },  // C
    { 30, 17, 17, 17, 17, 17, 30 },  // D
    { 31, 16, 30, 16, 16, 16, 31 },  // E
    { 31, 16, 30, 16, 16, 16, 16 },  // F
    { 14, 17, 16, 23, 17, 17, 15 },  // G
    { 17, 17, 31, 17, 17, 17, 17 },  // H
    { 14, 4, 4, 4, 4, 4, 14 },  // I
    { 7, 2, 2, 2, 18, 21, 10 },  // J
    { 17, 18, 20, 24, 20, 18, 17 },  // K
    { 16, 16, 16, 16, 16, 16, 31 },  // L
    { 17, 27, 21, 17, 17, 17, 17 },  // M
    { 17, 25, 21, 19, 17, 17, 17 },  // N
    { 14, 17, 17, 17, 17, 17, 14 },  // O
    { 30, 17, 17, 30, 16, 16, 16 },  // P
    { 14, 17, 17, 17, 21, 18, 13 },  // Q
    { 30, 17, 17, 30, 20, 18, 17 },  // R
    { 15, 16, 16, 14, 1, 1, 30 },  // S
    { 31, 4, 4, 4, 4, 4, 4 },  // T
    { 17, 17, 17, 17, 17, 17, 14 },  // U
    { 17, 17, 17, 17, 17, 10, 4 },  // V
    { 17, 17, 17, 21, 21, 27, 17 },  // W
    { 17, 17, 10, 4, 10, 17, 17 },  // X
    { 17, 17, 10, 4, 4, 4, 4 },  // Y
    { 31, 1, 2, 4, 8, 16, 31 },  // Z
    { 25, 25, 2, 4, 8, 19, 19 },  // %
    { 0, 4, 4, 0, 4, 4, 0 },  // :
    { 1, 2, 4, 4, 4, 8, 16 },  // /
};

static int glyph_index(char c) {
  static const char kOrder[] =
      " 0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ%:/";
  const char *at = memchr(kOrder, c, sizeof(kOrder) - 1);
  return at ? (int)(at - kOrder) : -1;  // the table is in this same order; space is the blank
}

int menu_glyph_bit(char c, int col, int row) {
  int at = glyph_index(c);
  if(at < 0 || col < 0 || col >= kFontWidth || row < 0 || row >= kFontHeight) {
    return 0;
  }
  return (kFont[at][row] >> (kFontWidth - 1 - col)) & 1;
}

// The widescreen row walks the ratios the settings have words for. Anything else the ini may
// have named (a 5:4 nobody asked for here, say) keeps its own "W:H" until the row is turned,
// and then joins this list.
typedef struct RatioChoice {
  int w, h;
  const char *name;
} RatioChoice;

static const RatioChoice kRatios[] = {
    {kRatioStock, kRatioStock, "OFF"}, {kRatioFit, kRatioFit, "FIT"}, {16, 9, "16:9"},
    {16, 10, "16:10"},        {21, 9, "21:9"},       {32, 9, "32:9"},
};

enum { kRatioCount = (int)(sizeof(kRatios) / sizeof(kRatios[0])) };

static int ratio_slot(const Menu *menu) {
  for(int i = 0; i < kRatioCount; i++) {
    if(kRatios[i].w == menu->ratio_w && kRatios[i].h == menu->ratio_h) {
      return i;
    }
  }
  return -1;  // the settings named a ratio this row doesn't hold
}

void menu_open(Menu *menu, const DvConfig *settings) {
  memset(menu, 0, sizeof(*menu));
  menu->volume = settings->volume;
  menu->ratio_w = settings->ratio_w;
  menu->ratio_h = settings->ratio_h;
  menu->integer_scale = settings->integer_scale;
  menu->fullscreen = settings->fullscreen;
  menu->swap_ab = settings->swap_ab;
  menu->mouse_and_touch = settings->mouse_and_touch;
}

void menu_move(Menu *menu, int up) {
  menu->row = (menu->row + (up ? kMenuRows - 1 : 1)) % kMenuRows;
}

static void flip(int *value, int bit, Menu *menu) {
  *value = !*value;
  menu->changed |= bit;
}

void menu_turn(Menu *menu, int back) {
  switch(menu->row) {
    case 0: {  // volume, by fives
      int to = menu->volume + (back ? -5 : 5);
      if(to < 0) {
        to = 0;
      }
      if(to > 100) {
        to = 100;
      }
      if(to != menu->volume) {
        menu->volume = to;
        menu->changed |= kMenuChangedSound;
      }
      return;
    }
    case 1: {  // widescreen, around the list
      int at = ratio_slot(menu);
      int next = (at + (back ? kRatioCount - 1 : 1) + kRatioCount) % kRatioCount;
      menu->ratio_w = kRatios[next].w;
      menu->ratio_h = kRatios[next].h;
      menu->changed |= kMenuChangedFrame;
      return;
    }
    case 2:
      flip(&menu->integer_scale, kMenuChangedFrame, menu);
      return;
    case 3:
      flip(&menu->fullscreen, kMenuChangedFrame, menu);
      return;
    case 4:
      flip(&menu->swap_ab, kMenuChangedSwap, menu);
      return;
    case 5:
      flip(&menu->mouse_and_touch, kMenuChangedMouse, menu);
      return;
    default:  // the CLOSE row: turning it is nothing
      return;
  }
}

void menu_pick(Menu *menu) {
  if(menu->row == kMenuRows - 1) {
    menu->closed = 1;
    return;
  }
  menu_turn(menu, 0);
}

const char *menu_row_name(const Menu *menu, int row) {
  static const char *const kNames[kMenuRows] = {
      "VOLUME", "WIDESCREEN", "INTEGER SCALE", "FULLSCREEN", "SWAP A/B", "MOUSE TOUCH", "CLOSE",
  };
  (void)menu;
  return 0 <= row && row < kMenuRows ? kNames[row] : "";
}

void menu_row_value(const Menu *menu, int row, char *text, size_t size) {
  switch(row) {
    case 0:
      snprintf(text, size, "%d%%", menu->volume);
      return;
    case 1: {
      int at = ratio_slot(menu);
      if(at >= 0) {
        snprintf(text, size, "%s", kRatios[at].name);
      } else {
        snprintf(text, size, "%d:%d", menu->ratio_w, menu->ratio_h);
      }
      return;
    }
    case 2:
      snprintf(text, size, "%s", menu->integer_scale ? "ON" : "OFF");
      return;
    case 3:
      snprintf(text, size, "%s", menu->fullscreen ? "ON" : "OFF");
      return;
    case 4:
      snprintf(text, size, "%s", menu->swap_ab ? "ON" : "OFF");
      return;
    case 5:
      snprintf(text, size, "%s", menu->mouse_and_touch ? "ON" : "OFF");
      return;
    default:
      snprintf(text, size, "F1");  // the way out that doesn't need the cursor
      return;
  }
}

void menu_hint(const Menu *menu, int line, char *text, size_t size) {
  (void)menu;
  snprintf(text, size, "%s", line == 0 ? "ARROWS CHANGE THINGS" : "X PICKS  B F1 CLOSES");
}
