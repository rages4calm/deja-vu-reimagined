// The settings file, as zelda3 has it: dejavu.ini next to the program, or dejavu.user.ini in its place, so
// that your settings survive a new version's file. A setting the file doesn't name keeps its default.
#ifndef DV_CONFIG_H
#define DV_CONFIG_H

#include <stddef.h>

enum {
  // The keys the player can name, in this order, as the [Controls] section's Key* settings.
  kDvKeyUp, kDvKeyDown, kDvKeyLeft, kDvKeyRight, kDvKeyA, kDvKeyB, kDvKeyStart, kDvKeySelect,
  kDvKeyCount,
  kDvKeyNamesSize = 96,  // "up, w" and the like: names separated by commas
};

typedef struct DvConfig {
  int fix_bugs;  // [Features] FixBugs
  int fix_text;  // [Features] FixText
  int mouse_and_touch;  // [Features] MouseAndTouch
  // [Display] Widescreen: the frame the picture is drawn in, as src/video_geometry.h reads it.
  int ratio_w, ratio_h;
  int fullscreen;  // [Display] Fullscreen: 0 a window, 1 the whole desktop, 2 the monitor's own mode
  int integer_scale;  // [Display] IntegerScale: only whole multiples of the NES's pixels
  int volume;  // [Sound] Volume: percent of the game's own loudness, 0 to 100
  int swap_ab;   // [Controls] SwapAB: the A and B buttons change places, keys and controller alike
  // [Controls] Key*: the keys for each NES button, by the names SDL gives them, because that is what
  // the window looks them up by (src/platform_sdl.c). A name it doesn't know is reported and left out.
  char keys[kDvKeyCount][kDvKeyNamesSize];
} DvConfig;

// The settings as if no file had said anything: the game as the NES played it, with the keys the
// README's Controls table says. Call this before config_read, which changes only what the file names.
void config_defaults(DvConfig *config);

// Reads the file at `path` over what's in `config`. A line it can't use is reported on stderr and skipped,
// so a typo doesn't stop the game. Returns 0, or -1 if there's no such file, with a reason in err.
int config_read(const char *path, DvConfig *config, char *err, size_t err_size);

#endif  // DV_CONFIG_H
