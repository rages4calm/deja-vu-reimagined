// Checks the settings file (src/config.h) without the ROM.
//
// usage: test_config DIR    (DIR: a place to put its files)
#include <stdio.h>
#include <string.h>

#include "config.h"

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

  // The keys. The names are SDL's; which ones are real is the window's business, not this file's.
  {
    DvConfig keys = read_settings("[Controls]\nKeyA = c\nKeyUp = keypad 8\n");
    CHECK(!strcmp(keys.keys[kDvKeyA], "c"));
    CHECK(!strcmp(keys.keys[kDvKeyUp], "keypad 8"));
    CHECK(!strcmp(keys.keys[kDvKeyB], "z"));  // what it doesn't name is as it was
    CHECK(read_settings("[controls]\nkeyb = v\n").keys[kDvKeyB][0] == 'v');
    // Lines it can't use: no keys at all, a name too long to hold, and one that isn't a Key setting.
    DvConfig bad = read_settings("[Controls]\nKeyA =\nKeyB = zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"
                                "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"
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
