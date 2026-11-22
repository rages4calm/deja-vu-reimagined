// Checks the hand-rolled PNG writer (src/png.h) by reading the file back: the chunks and their
// sums, what the image says it is, and the picture after taking the stored deflate blocks apart.
// A real decoder is the live check (a screenshot read with an image library); this one catches the
// framing, which is where writing a format by hand goes wrong.
//
// usage: test_png DIR    (DIR: a place to put its file)
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "png.h"

static int failures;

#define CHECK(cond)                                                            \
  do {                                                                         \
    if(!(cond)) {                                                              \
      fprintf(stderr, "%s:%d: check failed: %s\n", __FILE__, __LINE__, #cond); \
      failures++;                                                              \
    }                                                                          \
  } while(0)

static uint32_t crc_table[256];

static void make_crc_table(void) {
  for(uint32_t n = 0; n < 256; n++) {
    uint32_t c = n;
    for(int bit = 0; bit < 8; bit++) {
      c = c & 1 ? (c >> 1) ^ 0xEDB88320u : c >> 1;
    }
    crc_table[n] = c;
  }
}

static uint32_t crc_of(uint32_t start, const uint8_t *bytes, size_t n) {
  for(size_t i = 0; i < n; i++) {
    start = crc_table[(start ^ bytes[i]) & 0xFF] ^ (start >> 8);
  }
  return start;
}

static uint32_t be32(const uint8_t *p) {
  return ((uint32_t)p[0] << 24) | ((uint32_t)p[1] << 16) | ((uint32_t)p[2] << 8) | p[3];
}

static uint8_t *whole_file(const char *path, size_t *size) {
  FILE *f = fopen(path, "rb");
  if(!f) {
    return NULL;
  }
  fseek(f, 0, SEEK_END);
  long n = ftell(f);
  fseek(f, 0, SEEK_SET);
  uint8_t *b = n > 0 ? malloc((size_t)n) : NULL;
  if(b && fread(b, 1, (size_t)n, f) != (size_t)n) {
    free(b);
    b = NULL;
  }
  fclose(f);
  *size = (size_t)n;
  return b;
}

// One chunk at `at`: its type and data, with its own sum checked. Returns the next offset, or 0.
static size_t next_chunk(const uint8_t *p, size_t n, size_t at, char type[5], const uint8_t **data,
                         size_t *len) {
  if(at + 12 > n) {
    return 0;
  }
  size_t body = be32(p + at);
  if(at + 12 + body > n) {
    return 0;
  }
  memcpy(type, p + at + 4, 4);
  type[4] = 0;
  *data = p + at + 8;
  *len = body;
  uint32_t want = ~crc_of(~0u, p + at + 4, body + 4);
  if(be32(p + at + 8 + body) != want) {
    fprintf(stderr, "test_png: %s chunk's sum is wrong\n", type);
    failures++;
  }
  return at + 12 + body;
}

// Takes the picture back out of a file's IDAT: this writer's own zlib, stored blocks only.
static uint8_t *unstore(const uint8_t *z, size_t n, size_t *out_size) {
  if(n < 6 || z[0] != 0x78) {
    return NULL;
  }
  size_t cap = n;  // stored data can't be bigger than the stream holding it
  uint8_t *out = malloc(cap);
  if(!out) {
    return NULL;
  }
  size_t w = 0, at = 2;
  for(;;) {
    if(at + 5 > n) {
      free(out);
      return NULL;
    }
    int last = z[at] & 1;
    size_t len = (size_t)z[at + 1] | ((size_t)z[at + 2] << 8);
    uint16_t nlen = (uint16_t)((uint16_t)z[at + 3] | ((uint16_t)z[at + 4] << 8));
    if(nlen != (uint16_t)~(uint16_t)len || at + 5 + len > n || w + len > cap) {
      free(out);
      return NULL;
    }
    memcpy(out + w, z + at + 5, len);
    w += len;
    at += 5 + len;
    if(last) {
      break;
    }
  }
  if(at + 4 != n) {  // the adler is what's left, and it stays for the caller's data to match
    free(out);
    return NULL;
  }
  *out_size = w;
  return out;
}

int main(int argc, char **argv) {
  if(argc != 2) {
    fprintf(stderr, "usage: test_png DIR\n");
    return 2;
  }
  make_crc_table();
  char path[1100];
  snprintf(path, sizeof(path), "%s/test_png.png", argv[1]);

  // A 4 x 2 picture whose every pixel says where it is, with a stride roomier than the row.
  enum { kW = 4, kH = 2, kStride = 6 * 3 };
  static uint8_t pixels[kStride * kH];
  for(int y = 0; y < kH; y++) {
    for(int x = 0; x < kW; x++) {
      uint8_t *p = pixels + y * kStride + x * 3;
      p[0] = (uint8_t)(x * 17);
      p[1] = (uint8_t)(y * 60 + 3);
      p[2] = (uint8_t)(x + y * 7 + 1);
    }
  }
  CHECK(png_write_rgb(path, pixels, kW, kH, kStride) == 0);
  CHECK(png_write_rgb(path, pixels, 0, kH, kStride) == -1);   // no such picture
  CHECK(png_write_rgb(path, pixels, kW, -1, kStride) == -1);

  size_t n = 0;
  uint8_t *file = whole_file(path, &n);
  CHECK(file != NULL);
  static const uint8_t kSignature[8] = {137, 80, 78, 71, 13, 10, 26, 10};
  CHECK(n > 8 && !memcmp(file, kSignature, 8));

  size_t at = 8;
  char type[5];
  const uint8_t *data;
  size_t len;

  at = next_chunk(file, n, at, type, &data, &len);
  CHECK(at && !strcmp(type, "IHDR") && len == 13);
  if(at && len == 13) {
    CHECK(be32(data) == kW && be32(data + 4) == kH);
    CHECK(data[8] == 8 && data[9] == 2);       // 8-bit truecolor
    CHECK(data[10] == 0 && data[11] == 0 && data[12] == 0);
  }

  at = next_chunk(file, n, at, type, &data, &len);
  CHECK(at && !strcmp(type, "IDAT"));
  if(at && len) {
    size_t raw_size = 0;
    uint8_t *raw = unstore(data, len, &raw_size);
    CHECK(raw != NULL);
    CHECK(raw && raw_size == (size_t)kH * (1 + kW * 3));
    for(int y = 0; raw && y < kH; y++) {
      CHECK(raw[y * (1 + kW * 3)] == 0);  // the row says "no filter"
      CHECK(!memcmp(raw + y * (1 + kW * 3) + 1, pixels + y * kStride, kW * 3));
    }
    uint32_t a = 1, b = 0;  // the stream's own adler, checked against the picture taken out
    for(size_t i = 0; raw && i < raw_size; i++) {
      a = (a + raw[i]) % 65521;
      b = (b + a) % 65521;
    }
    CHECK(raw && be32(data + len - 4) == ((b << 16) | a));
    free(raw);
  }

  at = next_chunk(file, n, at, type, &data, &len);
  CHECK(at && !strcmp(type, "IEND") && len == 0);
  CHECK(at == n);  // and nothing after it

  free(file);
  remove(path);
  if(failures) {
    fprintf(stderr, "test_png: %d checks failed\n", failures);
    return 1;
  }
  printf("test_png: a picture out and back, chunks, sums and all\n");
  return 0;
}
