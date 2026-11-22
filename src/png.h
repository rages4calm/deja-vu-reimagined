// A PNG writer small enough to keep in the repo: 8-bit truecolor, rows unfiltered, and the deflate
// blocks stored rather than compressed — a PNG without a copy of zlib in it. For a picture off the
// window (F12), the one fifth it gives up in size costs nothing anyone can feel.
#ifndef DV_PNG_H
#define DV_PNG_H

#include <stddef.h>
#include <stdint.h>

// Writes `width` by `height` pixels as a PNG. `pixels` is three bytes per pixel, red first,
// `stride` bytes from one row's start to the next. Returns 0, or -1 if the file can't be written.
int png_write_rgb(const char *path, const uint8_t *pixels, int width, int height, int stride);

#endif  // DV_PNG_H
