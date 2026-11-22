// See video_geometry.h. Only numbers: what the window does with them is src/platform_sdl.c.
#include "video_geometry.h"

#include <ctype.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>

int g_room_on_screen;

// Is this word the whole of `text`, spaces around it aside? Case doesn't matter, so "16:9" and "Fit"
// both work.
static int is_word(const char *text, const char *word) {
  size_t i = 0;
  while(*text && *text != ' ' && *text != '\t') {
    if(tolower((unsigned char)*text) != word[i]) {
      return 0;
    }
    text++;
    i++;
  }
  return word[i] == 0;  // the word ends where the text does, and not before
}

// The number at the start of `text`, and where it ended. Returns -1 if there isn't a plain positive
// number there.
static int parse_number(const char *text, const char **end) {
  char *stop;
  long value = strtol(text, &stop, 10);
  if(stop == text || value <= 0 || value > 1000000) {
    return -1;
  }
  *end = stop;
  return (int)value;
}

int video_parse_ratio(const char *text, int *ratio_w, int *ratio_h) {
  if(!text) {
    return -1;
  }
  while(isspace((unsigned char)*text)) {
    text++;
  }
  // "4:3" means "not wide". The NES's picture is 256 x 240, which is 16:15: its pixels were never
  // square on a 4:3 television either. What a player means by 4:3 here is the game as it was.
  if(is_word(text, "off") || is_word(text, "stock") || is_word(text, "nes") || is_word(text, "no") ||
     is_word(text, "0") || is_word(text, "4:3")) {
    *ratio_w = kRatioStock;
    *ratio_h = kRatioStock;
    return 0;
  }
  if(is_word(text, "fit") || is_word(text, "window") || is_word(text, "auto")) {
    *ratio_w = kRatioFit;
    *ratio_h = kRatioFit;
    return 0;
  }
  const char *end;
  int w = parse_number(text, &end);
  if(w < 0 || *end != ':') {
    return -1;
  }
  int h = parse_number(end + 1, &end);
  if(h < 0) {
    return -1;
  }
  while(*end == ' ' || *end == '\t') {
    end++;
  }
  if(*end) {
    return -1;  // something after the ratio: a typo, not a ratio
  }
  *ratio_w = w;
  *ratio_h = h;
  return 0;
}

int video_frame_width(int ratio_w, int ratio_h, int window_width, int window_height) {
  if(ratio_w == kRatioFit) {
    if(window_width <= 0 || window_height <= 0) {
      return kFrameMinWidth;
    }
    ratio_w = window_width;
    ratio_h = window_height;
  }
  if(ratio_w <= kRatioStock || ratio_h <= 0) {
    return kFrameMinWidth;
  }
  // Kept inside the range by comparing across the two fractions, so neither a division nor a
  // rounding decides where the limit falls.
  if((long long)ratio_w * kScreenHeight < (long long)kFrameMinWidth * ratio_h) {
    return kFrameMinWidth;
  }
  if((long long)ratio_w * kScreenHeight > (long long)kFrameMaxWidth * ratio_h) {
    return kFrameMaxWidth;
  }
  int width = (int)((long long)kScreenHeight * ratio_w / ratio_h);
  return width + (width & 1);  // even, so both sides get the same black
}

int video_left_edge(int frame_width) {
  return frame_width > kScreenWidth ? (frame_width - kScreenWidth) / 2 : 0;
}

static int clamp_int(int v, int low, int high) {
  return v < low ? low : v > high ? high : v;
}

// One more piece, if there's room for it. Returns how many there are now.
static int add_piece(VideoPiece *pieces, int max, int count, int x, int y, int width, int height,
                     int at_x, int at_y) {
  if(count >= max) {
    return count;
  }
  pieces[count] = (VideoPiece){x, y, width, height, at_x, at_y};
  return count + 1;
}

int video_pieces(int frame_width, VideoPiece *pieces, int max) {
  // Where a plain letterbox would put the whole picture. The parts of a room's screen that stay put
  // go there; the one that moves is the goods list, and the black it leaves behind is exactly as wide
  // as the black at the left, so the screen reads as one wide screen and not as two pictures.
  int centred = video_left_edge(frame_width);
  int extra = frame_width > kScreenWidth ? frame_width - kScreenWidth : 0;
  if(!extra || !g_room_on_screen) {
    return add_piece(pieces, max, 0, 0, 0, kScreenWidth, kScreenHeight, centred, 0);
  }
  int list_width = kScreenWidth - kLayoutSplitX, list_at = frame_width - list_width;
  int count = add_piece(pieces, max, 0, 0, 0, kLayoutSplitX, kLayoutSplitY, centred, 0);
  count = add_piece(pieces, max, count, kLayoutSplitX, 0, list_width, kLayoutSplitY, list_at, 0);
  count = add_piece(pieces, max, count, 0, kLayoutSplitY, kScreenWidth, kScreenHeight - kLayoutSplitY,
                    centred, kLayoutSplitY);
  return count;
}

int video_pointer_x(int x, int y, int frame_width) {
  VideoPiece pieces[kMaxLayoutPieces];
  int count = video_pieces(frame_width, pieces, kMaxLayoutPieces);
  const VideoPiece *found = NULL;
  int best_distance = 0;
  for(int i = 0; i < count; i++) {
    if(y < pieces[i].y || y >= pieces[i].y + pieces[i].height) {
      continue;
    }
    // The nearest piece in this row: over the black between two, that is the edge of the nearer one.
    int distance = x < pieces[i].x ? pieces[i].x - x
                   : x >= pieces[i].x + pieces[i].width
                       ? x - (pieces[i].x + pieces[i].width - 1)
                       : 0;
    if(!found || distance < best_distance) {
      found = &pieces[i];
      best_distance = distance;
    }
  }
  if(!found) {
    return clamp_int(x - video_left_edge(frame_width), 0, kScreenWidth - 1);
  }
  return found->src_x + clamp_int(x, found->x, found->x + found->width - 1) - found->x;
}
