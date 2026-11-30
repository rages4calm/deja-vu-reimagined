// See config.h. Sections in [brackets], "Key = value" lines, and # or ; to the end of a comment line.
#include "config.h"

#include <ctype.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "video_geometry.h"

static int same_text(const char *a, const char *b) {
  for(; *a && *b; a++, b++) {
    if(tolower((unsigned char)*a) != tolower((unsigned char)*b)) {
      return 0;
    }
  }
  return *a == *b;
}

static char *trim(char *s) {
  while(isspace((unsigned char)*s)) {
    s++;
  }
  size_t n = strlen(s);
  while(n && isspace((unsigned char)s[n - 1])) {
    s[--n] = 0;
  }
  return s;
}

// Returns 1 and sets *v, or returns 0 if the text isn't a yes or a no.
static int parse_bool(const char *text, int *v) {
  if(same_text(text, "1") || same_text(text, "yes") || same_text(text, "true") || same_text(text, "on")) {
    *v = 1;
    return 1;
  }
  if(same_text(text, "0") || same_text(text, "no") || same_text(text, "false") || same_text(text, "off")) {
    *v = 0;
    return 1;
  }
  return 0;
}

// A number between `low` and `high`, or the words a yes and a no stand for where they mean 1 and 0.
static int parse_number(const char *text, int low, int high, int *v) {
  int yes_or_no;
  if(parse_bool(text, &yes_or_no)) {
    if(yes_or_no < low || yes_or_no > high) {
      return 0;
    }
    *v = yes_or_no;
    return 1;
  }
  char *end;
  long value = strtol(text, &end, 10);
  if(*end || end == text || value < low || value > high) {
    return 0;
  }
  *v = (int)value;
  return 1;
}

// A whole number between `low` and `high`, and only one written as a number: a yes here would read
// as a 1, which for Volume would be near-silence, so the words stay out.
static int parse_count(const char *text, int low, int high, int *v) {
  char *end;
  long value = strtol(text, &end, 10);
  if(*end || end == text || value < low || value > high) {
    return 0;
  }
  *v = (int)value;
  return 1;
}

// The keys the game answers to unless the file says otherwise. The first of each is what the README's
// Controls table promises; the rest are for hands that rest somewhere else. Escape is not one of them:
// with the mouse on it lets the mouse go (src/platform_sdl.c).
void config_defaults(DvConfig *config) {
  static const char *const kKeys[kDvKeyCount] = {
      "up, w", "down, s", "left, a", "right, d", "x", "z", "return, kp_enter", "right shift",
  };
  config->fix_bugs = 0;
  config->fix_text = 0;
  config->mouse_and_touch = 0;
  config->ratio_w = kRatioStock;
  config->ratio_h = kRatioStock;
  config->fullscreen = 0;
  config->integer_scale = 1;  // every pixel of the game the same size on the screen
  config->volume = 100;       // as loud as the game made it
  config->swap_ab = 0;        // the buttons as the controller names them
  for(int i = 0; i < kDvKeyCount; i++) {
    snprintf(config->keys[i], kDvKeyNamesSize, "%s", kKeys[i]);
  }
}

// Which of the [Controls] Key* settings this is, or -1.
static int key_setting(const char *key) {
  static const char *const kNames[kDvKeyCount] = {
      "keyup",   "keydown",  "keyleft",  "keyright",
      "keya",    "keyb",     "keystart", "keyselect",
  };
  for(int i = 0; i < kDvKeyCount; i++) {
    if(same_text(key, kNames[i])) {
      return i;
    }
  }
  return -1;
}

// Returns whether the setting exists and its value is good.
static int apply(DvConfig *config, const char *section, const char *key, const char *value) {
  if(same_text(section, "Remaster")) {
    return 1;  // the GPU window's own settings (remaster/), which it reads itself; this build has none
  }
  if(same_text(section, "Features") && same_text(key, "FixBugs")) {
    return parse_bool(value, &config->fix_bugs);
  }
  if(same_text(section, "Features") && same_text(key, "FixText")) {
    return parse_bool(value, &config->fix_text);
  }
  if(same_text(section, "Features") && same_text(key, "MouseAndTouch")) {
    return parse_bool(value, &config->mouse_and_touch);
  }
  if(same_text(section, "Display") && same_text(key, "Widescreen")) {
    return video_parse_ratio(value, &config->ratio_w, &config->ratio_h) == 0;
  }
  if(same_text(section, "Display") && same_text(key, "Fullscreen")) {
    return parse_number(value, 0, 2, &config->fullscreen);
  }
  if(same_text(section, "Display") && same_text(key, "IntegerScale")) {
    return parse_bool(value, &config->integer_scale);
  }
  if(same_text(section, "Sound") && same_text(key, "Volume")) {
    return parse_count(value, 0, 100, &config->volume);
  }
  if(same_text(section, "Controls") && same_text(key, "SwapAB")) {
    return parse_bool(value, &config->swap_ab);
  }
  if(same_text(section, "Controls")) {
    int which = key_setting(key);
    if(which < 0) {
      return 0;
    }
    if(!*value || strlen(value) >= kDvKeyNamesSize) {
      return 0;  // nothing to answer to, or a list too long to hold
    }
    snprintf(config->keys[which], kDvKeyNamesSize, "%s", value);
    return 1;
  }
  return 0;
}

int config_read(const char *path, DvConfig *config, char *err, size_t err_size) {
  FILE *f = fopen(path, "r");
  if(!f) {
    snprintf(err, err_size, "can't read the settings file %s", path);
    return -1;
  }
  char line[512], section[64] = "";
  for(int number = 1; fgets(line, sizeof(line), f); number++) {
    char *text = trim(line);
    if(!*text || *text == '#' || *text == ';') {
      continue;
    }
    if(*text == '[') {
      char *end = strchr(text, ']');
      if(end) {
        *end = 0;
        snprintf(section, sizeof(section), "%s", trim(text + 1));
        continue;
      }
    }
    char *equals = strchr(text, '=');
    if(equals) {
      *equals = 0;
    }
    if(!equals || !apply(config, section, trim(text), trim(equals + 1))) {
      fprintf(stderr, "dejavu: %s, line %d: this isn't a setting I know, so it's skipped\n", path, number);
    }
  }
  fclose(f);
  return 0;
}
