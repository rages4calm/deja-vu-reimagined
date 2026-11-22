// Checks the settings file (src/config.h) without the ROM.
//
// usage: test_config DIR    (DIR: a place to put its files)
#include <stdio.h>
#include <string.h>

#include "config.h"
#include "video_geometry.h"

static int failures;

#define CHECK(cond)                                                    \
  do {                                                                 \
    if(!(cond)) {                                                      \
      fprintf(stderr, "%s:%d: check failed: %s\n", __FILE__, __LINE__, #cond); \
      failures++;                                                      \
    }                                                                  \
  } while(0)

static char path[1024], err[1200];

// Puts this text in the file.
static void write_text(const char *text) {
  FILE *f = fopen(path, "wb");
  CHECK(f != NULL);
  fputs(text, f);
  fclose(f);
}

// Reads this text as a file over the defaults, starting from `start` for fix_bugs; returns that
// setting, or -1 if the read failed.
static int read_text(const char *text, int start) {
  write_text(text);
  DvConfig c;
  config_defaults(&c);
  c.fix_bugs = start;
  return config_read(path, &c, err, sizeof(err)) ? -1 : c.fix_bugs;
}

// Reads this text as a file over the defaults, and gives back the whole of it.
static DvConfig read_settings(const char *text) {
  DvConfig c;
  config_defaults(&c);
  write_text(text);
  config_read(path, &c, err, sizeof(err));
  return c;
}

int main(int argc, char **argv) {
  if(argc != 2) {
    fprintf(stderr, "usage: test_config DIR\n");
    return 2;
  }
  snprintf(path, sizeof(path), "%s/test_config.ini", argv[1]);

  // The defaults, which the README's Controls and Settings tables describe.
  {
    DvConfig d;
    config_defaults(&d);
    CHECK(d.fix_bugs == 0 && d.fix_text == 0 && d.mouse_and_touch == 0);
    CHECK(d.ratio_w == kRatioStock && d.ratio_h == kRatioStock);  // the NES's own frame
    CHECK(d.fullscreen == 0 && d.integer_scale == 1);
    CHECK(d.volume == 100);  // as loud as the game made it
    CHECK(d.swap_ab == 0);   // the buttons as the controller names them
    CHECK(!strcmp(d.keys[kDvKeyUp], "up, w") && !strcmp(d.keys[kDvKeyDown], "down, s"));
    CHECK(!strcmp(d.keys[kDvKeyA], "x") && !strcmp(d.keys[kDvKeySelect], "right shift"));
  }

  CHECK(read_text("[Features]\nFixBugs = 0\n", 1) == 0);
  CHECK(read_text("[Features]\nFixBugs = 1\n", 0) == 1);
  // As an editor might leave it: other line ends, case, spaces, comments, no last line end.
  CHECK(read_text("# a comment\r\n\r\n; another\r\n  [features]  \r\n  fixbugs=OFF\r\n", 1) == 0);
  CHECK(read_text("[Features]\nFixBugs = yes", 0) == 1);
  // What it doesn't name keeps its default.
  CHECK(read_text("", 1) == 1);
  CHECK(read_text("", 0) == 0);
  // A line it can't use is skipped, and the rest still count.
  CHECK(read_text("[Features]\nFixBugs = maybe\n", 1) == 1);
  CHECK(read_text("[Features]\nNoSuchSetting = 1\nFixBugs = 0\n", 1) == 0);
  CHECK(read_text("nonsense\n[Features\nFixBugs = 0\n", 1) == 1);
  // The right key in another section isn't the setting.
  CHECK(read_text("[General]\nFixBugs = 0\n", 1) == 1);

  // The other setting, on its own.
  {
    DvConfig other = read_settings("[Features]\nFixText = 1\n");
    CHECK(other.fix_text == 1 && other.fix_bugs == 0);
    DvConfig mouse = read_settings("[Features]\nMouseAndTouch = 1\n");
    CHECK(mouse.mouse_and_touch == 1 && mouse.fix_text == 0 && mouse.fix_bugs == 0);
  }

  // The screen: the frame the picture is drawn in, how the window is shown, and the size of a pixel.
  {
    DvConfig wide = read_settings("[Display]\nWidescreen = 16:9\n");
    CHECK(wide.ratio_w == 16 && wide.ratio_h == 9);
    CHECK(read_settings("[Display]\nWidescreen = off\n").ratio_w == kRatioStock);
    CHECK(read_settings("[Display]\nWidescreen = fit\n").ratio_w == kRatioFit);
    // A frame it can't read keeps what it had, and the rest of the file still counts.
    DvConfig bad = read_settings("[Display]\nWidescreen = wider\nFullscreen = 1\n");
    CHECK(bad.ratio_w == kRatioStock && bad.fullscreen == 1);
    CHECK(read_settings("[Display]\nFullscreen = 2\n").fullscreen == 2);
    CHECK(read_settings("[Display]\nFullscreen = on\n").fullscreen == 1);  // a yes means yes
    CHECK(read_settings("[Display]\nFullscreen = 3\n").fullscreen == 0);   // no third way it can't do
    CHECK(read_settings("[Display]\nFullscreen = -1\n").fullscreen == 0);
    CHECK(read_settings("[Display]\nIntegerScale = off\n").integer_scale == 0);
    // Nothing about the screen in a file changes anything else about it.
    DvConfig none = read_settings("");
    CHECK(none.ratio_w == kRatioStock && none.fullscreen == 0 && none.integer_scale == 1);
  }

  // The sound. A number of percent, and only a number: "yes" would read as 1, which would be near
  // silence, and nobody means that.
  {
    CHECK(read_settings("[Sound]\nVolume = 60\n").volume == 60);
    CHECK(read_settings("[Sound]\nVolume = 0\n").volume == 0);
    CHECK(read_settings("[Sound]\nVolume = 101\n").volume == 100);  // over the top: keeps its default
    CHECK(read_settings("[Sound]\nVolume = yes\n").volume == 100);
    CHECK(read_settings("[Sound]\nVolume = -1\n").volume == 100);
    CHECK(read_settings("[Sound]\nVolume = 100\n").volume == 100);
    // Sections mind their own: a screen setting read under [Sound] is nothing, and the rest counts.
    DvConfig mixed = read_settings("[Sound]\nVolume = 60\nFullscreen = 1\n[Display]\nFullscreen = 1\n");
    CHECK(mixed.volume == 60 && mixed.fullscreen == 1);
  }

  // The keys. The names are SDL's; which ones are real is the window's business, not this file's.
  {
    CHECK(read_settings("[Controls]\nSwapAB = 1\n").swap_ab == 1);
    CHECK(read_settings("[Controls]\nSwapAB = 0\n").swap_ab == 0);
    CHECK(read_settings("[Controls]\nSwapAB = 2\n").swap_ab == 0);  // not the switch's own numbers
    DvConfig both = read_settings("[Controls]\nSwapAB = 1\nKeyA = c\n");
    CHECK(both.swap_ab == 1 && !strcmp(both.keys[kDvKeyA], "c"));  // one doesn't hide the other
    DvConfig keys = read_settings("[Controls]\nKeyA = c\nKeyUp = keypad 8\n");
    CHECK(!strcmp(keys.keys[kDvKeyA], "c"));
    CHECK(!strcmp(keys.keys[kDvKeyUp], "keypad 8"));
    CHECK(!strcmp(keys.keys[kDvKeyB], "z"));  // what it doesn't name is as it was
    CHECK(read_settings("[controls]\nkeyb = v\n").keys[kDvKeyB][0] == 'v');
    // Lines it can't use: no keys at all, a name too long to hold, and one that isn't a Key setting.
    DvConfig bad = read_settings("[Controls]\nKeyA =\nKeyB = zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"
                                "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"
                                "zzzzzzzzzzzzzzzzzzzzzzz\nKeyHome = q\nKeyA = j\n");
    CHECK(bad.keys[kDvKeyA][0] == 'j');   // the good line after the bad ones still counts
    CHECK(bad.keys[kDvKeyB][0] == 'z');   // the too-long list was skipped
  }

  // No file: it says so, and the settings stay.
  remove(path);
  DvConfig c;
  config_defaults(&c);
  c.fix_bugs = 1;
  err[0] = 0;
  CHECK(config_read(path, &c, err, sizeof(err)) == -1);
  CHECK(err[0] != 0 && c.fix_bugs == 1);

  if(failures) {
    fprintf(stderr, "test_config: %d checks failed\n", failures);
    return 1;
  }
  printf("test_config: all checks passed\n");
  return 0;
}
