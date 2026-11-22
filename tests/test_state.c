// Keeps a moment the way F5 does, plays on, and puts it back the way F9 does — and checks
// that replaying the frames after the moment lands exactly where the first run of them did,
// as many times as the moment is put back. That's the whole promise of a kept moment.
//
// usage: test_state ROM
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "apu.h"
#include "dv_cpu_infra.h"
#include "funcs.h"
#include "nes_hw.h"
#include "ppu_render.h"
#include "variables.h"

enum {
  kWarmupFrames = 400,   // enough to be past the reset screen and into the title
  kPlayFrames = 600,
  kSeed = 0x51A7E0,
};

static int failures;

#define CHECK(cond)                                                    \
  do {                                                                 \
    if(!(cond)) {                                                      \
      fprintf(stderr, "%s:%d: check failed: %s\n", __FILE__, __LINE__, #cond); \
      failures++;                                                      \
    }                                                                  \
  } while(0)

static uint16_t picture[kScreenWidth * kScreenHeight];

static void render(void) {
  ppu_render_frame(picture);
}

// What the whole game looks like from outside: every memory, the CPU, the sound chip's
// place, and what the screen shows.
typedef struct Looking {
  uint32_t ram, sram, ciram, palette, oam;
  uint32_t ppu, mmc3, apu;
  uint64_t cycles;
  uint16_t pc;
  uint8_t a, x, y, s, p;
  uint32_t place_room, place_scene;  // `room` and `scene` themselves are macro names (variables.h)
  uint32_t picture;
} Looking;

static uint32_t hash_u32(uint32_t h, uint32_t v) {
  h = (h ^ (v & 0xFF)) * 16777619u;
  return (h ^ (v >> 8)) * 16777619u ^ ((v >> 16) * 16777619u) ^ ((v >> 24) * 16777619u);
}

static uint32_t hash_bytes(const void *bytes, size_t n) {
  const uint8_t *b = bytes;
  uint32_t h = 2166136261u;
  for(size_t i = 0; i < n; i++) {
    h = (h ^ b[i]) * 16777619u;
  }
  return h;
}

static void look(Looking *l) {
  memset(l, 0, sizeof(*l));
  l->ram = hash_bytes(g_nes.ram, sizeof(g_nes.ram));
  l->sram = hash_bytes(g_nes.sram, sizeof(g_nes.sram));
  l->ciram = hash_bytes(g_nes.ciram, sizeof(g_nes.ciram));
  l->palette = hash_bytes(g_nes.palette, sizeof(g_nes.palette));
  l->oam = hash_bytes(g_nes.oam, sizeof(g_nes.oam));
  l->ppu = hash_u32(hash_u32(2166136261u, g_nes.ppu_ctrl), g_nes.ppu_mask);
  l->ppu = hash_u32(hash_u32(l->ppu, g_nes.vram_addr), g_nes.write_toggle);
  l->ppu = hash_u32(hash_u32(l->ppu, g_nes.fine_x), g_nes.vblank_cycle);
  l->mmc3 = hash_u32(hash_u32(2166136261u, g_nes.bank_select), g_nes.mirroring);
  l->mmc3 = hash_bytes(g_nes.bank_regs, sizeof(g_nes.bank_regs));
  l->apu = hash_u32(2166136261u, (uint32_t)g_apu.cycle);
  l->apu = hash_u32(l->apu, g_apu.pulse[0].period);
  l->apu = hash_u32(l->apu, g_apu.triangle.period);
  l->apu = hash_u32(l->apu, g_apu.noise.shift);
  l->cycles = g_nes.cpu.cycles;
  l->pc = g_nes.cpu.pc;
  l->a = g_nes.cpu.a;
  l->x = g_nes.cpu.x;
  l->y = g_nes.cpu.y;
  l->s = g_nes.cpu.s;
  l->p = g_nes.cpu.p;
  l->place_room = room;
  l->place_scene = scene;
  l->picture = hash_bytes(picture, sizeof(picture));
}

static int look_same(const Looking *a, const Looking *b) {
  if(!memcmp(a, b, sizeof(*a))) {
    return 1;
  }
  fprintf(stderr, "test_state: looks differ:\n");
#define FIELD(name)                                                        \
  if(a->name != b->name) {                                                 \
    fprintf(stderr, "  %s: %llu then, %llu now\n", #name,                  \
            (unsigned long long)(a->name), (unsigned long long)(b->name)); \
  }
  FIELD(ram) FIELD(sram) FIELD(ciram) FIELD(palette) FIELD(oam) FIELD(ppu) FIELD(mmc3)
  FIELD(apu) FIELD(cycles) FIELD(pc) FIELD(a) FIELD(x) FIELD(y) FIELD(s) FIELD(p)
  FIELD(place_room) FIELD(place_scene) FIELD(picture)
#undef FIELD
  return 0;
}

// Buttons held for a while, as a hand does, so the frames after the moment do things.
static void make_buttons(uint8_t *pad, long n) {
  uint32_t rng = kSeed;
  long left = 0;
  for(long f = 0; f < n; f++) {
    if(!left) {
      rng ^= rng << 13;
      rng ^= rng >> 17;
      rng ^= rng << 5;
      left = 1 + (rng >> 8 & 15);
      pad[f] = 0;
      switch(rng & 7) {
        case 0: pad[f] = 0x10; break;  // up
        case 1: pad[f] = 0x20; break;  // down
        case 2: pad[f] = 0x40; break;  // left
        case 3: pad[f] = 0x80; break;  // right
        case 4:
        case 5: pad[f] = 0x01; left = 2; break;  // A
        case 6: pad[f] = 0x02; left = 2; break;  // B
        default: break;
      }
    }
    left--;
  }
}

static int play(long from, const uint8_t *pad, long n, Looking *out, char *err, size_t err_size) {
  for(long f = 0; f < n; f++) {
    g_nes.pad[0] = pad[(from + f) % n];
    if(emu_run_frame(err, err_size)) {
      fprintf(stderr, "test_state: frame %ld: %s\n", from + f, err);
      return -1;
    }
    g_nes.apu_count = 0;
  }
  look(out);
  return 0;
}

int main(int argc, char **argv) {
  if(argc < 2) {
    fprintf(stderr, "usage: test_state ROM\n");
    return 2;
  }
  FILE *f = fopen(argv[1], "rb");
  if(!f) {
    fprintf(stderr, "test_state: can't read %s\n", argv[1]);
    return 2;
  }
  static uint8_t rom[16 + kPrgSize + kChrSize];
  size_t got = fread(rom, 1, sizeof(rom), f);
  fclose(f);
  if(got != sizeof(rom)) {
    fprintf(stderr, "test_state: %s isn't the size of the game's ROM\n", argv[1]);
    return 2;
  }

  emu_set_frame_hook(render);
  if(dv_boot(rom + 16, rom + 16 + kPrgSize)) {
    fprintf(stderr, "test_state: can't start the game's coroutine\n");
    return 1;
  }

  static uint8_t pad[kPlayFrames];
  make_buttons(pad, kPlayFrames);
  char err[256];
  Looking then, now, again;

  if(play(0, pad, kWarmupFrames, &then, err, sizeof(err))) {  // warmup just needs to run
    return 1;
  }

  EmuState *kept = emu_state_new();
  CHECK(kept != NULL);
  long back = -1;
  CHECK(emu_state_restore(kept, &back) == -1);  // nothing kept yet
  CHECK(emu_state_capture(kept, kWarmupFrames) == 0);
  if(play(kWarmupFrames, pad, kPlayFrames, &then, err, sizeof(err))) {
    return 1;
  }

  // Back to the moment, whole: and the same frames run again look the same as the first time.
  CHECK(emu_state_restore(kept, &back) == 0);
  CHECK(back == kWarmupFrames);
  CHECK(emu_state_frame(kept) == kWarmupFrames);
  if(play(kWarmupFrames, pad, kPlayFrames, &now, err, sizeof(err))) {
    return 1;
  }
  CHECK(look_same(&then, &now));

  // as many times as you go back
  for(int round = 0; round < 2; round++) {
    CHECK(emu_state_restore(kept, &back) == 0);
    if(play(kWarmupFrames, pad, kPlayFrames, &again, err, sizeof(err))) {
      return 1;
    }
    CHECK(look_same(&then, &again));
  }

  // and a moment kept after the replay works too: one slot, always the latest
  long mid = kWarmupFrames + kPlayFrames / 2;
  CHECK(emu_state_restore(kept, &back) == 0);
  if(play(kWarmupFrames, pad, kPlayFrames / 2, &now, err, sizeof(err))) {
    return 1;
  }
  CHECK(emu_state_capture(kept, mid) == 0);
  if(play(mid, pad, kPlayFrames / 2, &then, err, sizeof(err))) {  // then = the half after mid
    return 1;
  }
  CHECK(emu_state_restore(kept, &back) == 0);
  CHECK(back == mid);
  if(play(mid, pad, kPlayFrames / 2, &now, err, sizeof(err))) {
    return 1;
  }
  CHECK(look_same(&then, &now));

  printf("test_state: a moment kept at frame %d, played %d frames past, replayed the same "
         "3 times over: all alike\n", kWarmupFrames, kPlayFrames);
  emu_state_free(kept);
  return failures ? 1 : 0;
}
