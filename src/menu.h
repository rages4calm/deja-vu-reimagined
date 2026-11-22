// The settings menu the window shows for F1: the values a player can reach while playing, and
// the keys that move among them. All numbers, no drawing — the window paints it (src/platform_sdl.c)
// and the tests check it on its own (tests/test_menu.c). The values start from what the settings
// said; choosing changes only this copy, and the window says what that copy asked for when the
// menu closes. Nothing here writes a settings file: making a choice stay is dejavu.ini's job.
#ifndef DV_MENU_H
#define DV_MENU_H

#include <stddef.h>

#include "config.h"

enum {
  kMenuRows = 7,      // volume, widescreen, integer scale, full screen, swap A/B, mouse and touch, close
  kMenuRowText = 24,  // room for a row's name, value and the dots between, and the end
  // Which of the game's own settings the player changed. The window takes the screen and sound
  // rows itself; main.c is the owner of the last two and wants to hear about them.
  kMenuChangedFrame = 1,
  kMenuChangedSound = 2,
  kMenuChangedSwap = 4,
  kMenuChangedMouse = 8,
};

typedef struct Menu {
  int row;      // where the cursor is
  int closed;   // the CLOSE row was picked; the window also ends the menu on B, Esc or F1
  // The values as the menu holds them now, in the settings' own terms (config.h).
  int volume, ratio_w, ratio_h, integer_scale, fullscreen, swap_ab, mouse_and_touch;
  int changed;  // the kMenuChanged* bits
} Menu;

// The menu at its start: cursor on the first row, values as the settings say.
void menu_open(Menu *menu, const DvConfig *settings);

// The game's own buttons, which the window reads through the keys the player named: up and down
// move (and wrap), left and right change the row (volume and widescreen step, the rest flip),
// and A picks — on the last row that closes the menu.
void menu_move(Menu *menu, int up);
void menu_turn(Menu *menu, int back);
void menu_pick(Menu *menu);

// The row's words, for painting: its name, and its value as the player reads it ("60%", "16:9",
// "FIT", "OFF"). Row names are static text; values print into the caller's buffer.
const char *menu_row_name(const Menu *menu, int row);
void menu_row_value(const Menu *menu, int row, char *text, size_t size);

// The two lines under the rows: how to move, how to close.
void menu_hint(const Menu *menu, int line, char *text, size_t size);

// A character of the menu's own font: 1 where the pixel of a 5x7 capital is lit, 0 otherwise,
// and 0 for a character the font doesn't hold. The window paints from here and nothing else.
int menu_glyph_bit(char c, int col, int row);

#endif  // DV_MENU_H
