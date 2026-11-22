// See png.h. The format is the PNG specification's own pieces, assembled by hand; a picture is
// small enough to hold the whole file's data in buffers and write it in one pass.
#include "png.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void put_be32(uint8_t *p, uint32_t v) {
  p[0] = (uint8_t)(v >> 24);
  p[1] = (uint8_t)(v >> 16);
  p[2] = (uint8_t)(v >> 8);
  p[3] = (uint8_t)v;
}

// CRC-32, the PNG one, running: start at ~0 and finish by flipping back, so a chunk's type and
// its data can feed it in pieces.
static uint32_t crc_next(uint32_t running, const uint8_t *bytes, size_t n) {
  for(size_t i = 0; i < n; i++) {
    running ^= bytes[i];
    for(int bit = 0; bit < 8; bit++) {
      running = running & 1 ? (running >> 1) ^ 0xEDB88320u : running >> 1;
    }
  }
  return running;
}

static void put_chunk(FILE *f, const char *type, const uint8_t *data, size_t n, int *ok) {
  uint8_t head[8];
  put_be32(head, (uint32_t)n);
  memcpy(head + 4, type, 4);
  uint32_t crc = crc_next(0xFFFFFFFFu, head + 4, 4);
  if(n) {
    crc = crc_next(crc, data, n);
  }
  uint8_t tail[4];
  put_be32(tail, ~crc);
  if(*ok && (fwrite(head, 1, 8, f) != 8 || (n && fwrite(data, 1, n, f) != n)
             || fwrite(tail, 1, 4, f) != 4)) {
    *ok = 0;
  }
}

static uint32_t adler32_of(const uint8_t *bytes, size_t n) {
  uint32_t a = 1, b = 0;
  for(size_t i = 0; i < n; i++) {
    a = (a + bytes[i]) % 65521;
    b = (b + a) % 65521;
  }
  return (b << 16) | a;
}

// The rows with their filter bytes, in `image`, as a zlib stream of stored deflate blocks.
// Returns the length written, or 0 if there wasn't room.
static size_t make_zlib(uint8_t *out, size_t out_size, const uint8_t *image, size_t raw) {
  size_t blocks = (raw + 65534) / 65535;  // at least one, and raw is never zero from here
  size_t need = 2 + blocks * 5 + raw + 4;  // five bytes per stored block: its mark and its two sums
  if(out_size < need) {
    return 0;
  }
  size_t w = 0;
  out[w++] = 0x78;  // zlib: deflate, 32K window
  out[w++] = 0x01;  // no preset dictionary, fastest
  for(size_t done = 0; done < raw;) {
    size_t n = raw - done > 65535 ? 65535 : raw - done;
    uint16_t len = (uint16_t)n, nlen = (uint16_t)~len;
    out[w++] = (uint8_t)(done + n == raw);  // the last block says so
    out[w++] = (uint8_t)len;
    out[w++] = (uint8_t)(len >> 8);
    out[w++] = (uint8_t)nlen;
    out[w++] = (uint8_t)(nlen >> 8);
    memcpy(out + w, image + done, n);
    w += n;
    done += n;
  }
  put_be32(out + w, adler32_of(image, raw));
  w += 4;
  return w;
}

int png_write_rgb(const char *path, const uint8_t *pixels, int width, int height, int stride) {
  if(width <= 0 || height <= 0) {
    return -1;
  }
  size_t row = 1 + (size_t)width * 3;  // the filter byte first, then the pixels
  size_t raw = row * (size_t)height;   // the whole image as the deflate sees it
  size_t zcap = 2 + ((raw + 65534) / 65535) * 5 + raw + 4;
  uint8_t *image = malloc(raw);
  uint8_t *zlib = malloc(zcap);
  if(!image || !zlib) {
    free(image);
    free(zlib);
    return -1;
  }
  for(int y = 0; y < height; y++) {
    image[(size_t)y * row] = 0;  // no filter: the rows are already what they are
    memcpy(image + (size_t)y * row + 1, pixels + (size_t)y * (size_t)stride, (size_t)width * 3);
  }
  size_t zlen = make_zlib(zlib, zcap, image, raw);

  int ok = zlen != 0;
  FILE *f = ok ? fopen(path, "wb") : NULL;
  ok = f != NULL;
  static const uint8_t kSignature[8] = {137, 80, 78, 71, 13, 10, 26, 10};
  if(ok && fwrite(kSignature, 1, sizeof(kSignature), f) != sizeof(kSignature)) {
    ok = 0;
  }
  uint8_t ihdr[13];
  put_be32(ihdr, (uint32_t)width);
  put_be32(ihdr + 4, (uint32_t)height);
  ihdr[8] = 8;  // bits per channel
  ihdr[9] = 2;  // truecolor
  ihdr[10] = ihdr[11] = ihdr[12] = 0;
  put_chunk(f, "IHDR", ihdr, sizeof(ihdr), &ok);
  put_chunk(f, "IDAT", zlib, zlen, &ok);
  put_chunk(f, "IEND", NULL, 0, &ok);
  free(image);
  free(zlib);
  if(ok && fclose(f)) {
    return -1;
  }
  return ok ? 0 : -1;
}
