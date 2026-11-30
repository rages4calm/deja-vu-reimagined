// Renders the game's scene pictures one at a time, for remastered art to be painted from: each one
// with its own CHR banks, palette and attributes, by the game's own loaders (src/scenes.c), drawn by
// its own PPU (src/ppu_render.c). Nothing here runs in play: `dejavu-remaster --export-scenes` only.
//
// The PPU is first brought to a room's real state by playing a recorded movie into the game (so the
// scroll, the pattern tables and the split are what a room has), then each picture is loaded over the
// one on screen and the frame rendered again.
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#include "cpu6502.h"
#include "dv_cpu_infra.h"
#include "funcs.h"
#include "nes_hw.h"
#include "ppu_render.h"
#include "variables.h"

enum {
  kPictureX = 16,   // the picture's place on screen: tile column 2, row 4, 14 x 14 tiles
  kPictureY = 32,
  kPictureSize = 112,
  kTiles = 14,
};

static uint16_t frame[kScreenWidth * kScreenHeight];
static uint32_t rgb_of[kPpuColors];

// Boots the game and plays `count` frames of `pads` into it. Returns the scene on screen at the end,
// or -1 if the game couldn't start or stopped.
int dv_export_begin(const uint8_t *prg, const uint8_t *chr, const uint8_t *pads, long count) {
  if(dv_boot(prg, chr)) {
    return -1;
  }
  char err[256];
  int last = -1;
  for(long i = 0; i < count; i++) {
    g_nes.pad[0] = pads[i];
    if(emu_run_frame(err, sizeof(err))) {
      return -1;
    }
    int now = room << 8 | scene;
    if(now != last) {
      printf("frame %ld: room %02X scene %02X\n", i, room, scene);
      last = now;
    }
  }
  ppu_make_palette(rgb_of);
  printf("objects drawn now (x y sprite):");
  for(int i = 0; i < 40 && object_sprite_list[i] != 0xFF; i += 3) {
    printf(" (%02X %02X %02X)", object_sprite_list[i], object_sprite_list[i + 1], object_sprite_list[i + 2]);
  }
  printf("\n");
  return scene;
}

static void crop(uint8_t *rgb) {
  for(int y = 0; y < kPictureSize; y++) {
    for(int x = 0; x < kPictureSize; x++) {
      uint32_t c = rgb_of[frame[(kPictureY + y) * kScreenWidth + kPictureX + x] & (kPpuColors - 1)];
      uint8_t *p = rgb + (y * kPictureSize + x) * 3;
      p[0] = (uint8_t)(c >> 16);
      p[1] = (uint8_t)(c >> 8);
      p[2] = (uint8_t)c;
    }
  }
}

// The picture as the game shows it right now, 112 x 112 RGB: with its sprites (the room's objects,
// the cursor) if `sprites`, or without, which is what an export is checked against.
void dv_export_current(uint8_t *rgb, int sprites) {
  uint8_t oam[sizeof(g_nes.oam)];
  memcpy(oam, g_nes.oam, sizeof(oam));
  if(!sprites) {
    memset(g_nes.oam, 0xFF, sizeof(g_nes.oam));
  }
  ppu_render_frame(frame);
  crop(rgb);
  memcpy(g_nes.oam, oam, sizeof(oam));
}

// Scene `which`, alone: its tiles, attributes, CHR banks and palette, no sprites. `rgb` gets 112 x 112
// RGB and `tiles` its 196 tile numbers. Returns 0.
int dv_export_scene(int which, uint8_t *rgb, uint8_t *tiles) {
  scene = (uint8_t)which;
  select_scene_bank();
  scene_pointer();
  uint16_t at = (uint16_t)(data_ptr[0] | data_ptr[1] << 8);
  for(int i = 0; i < kTiles * kTiles; i++) {
    tiles[i] = cpu_bus_read((uint16_t)(at + i));
  }
  load_scene_attrs();
  pop_bank();
  far_call_8000(0x61);  // load_scene_chr_banks
  far_call_8000(0x60);  // load_scene_palette
  // Nametable $2000 is CIRAM's first page under either mirroring.
  for(int r = 0; r < kTiles; r++) {
    for(int c = 0; c < kTiles; c++) {
      g_nes.ciram[(4 + r) * 32 + 2 + c] = tiles[r * kTiles + c];
    }
  }
  memcpy(g_nes.ciram + 0x3C0, attr_buffer_2000, 64);
  memcpy(g_nes.palette, palette_buffer, 32);
  memset(g_nes.oam, 0xFF, sizeof(g_nes.oam));  // no sprites: the room's objects come and go
  ppu_render_frame(frame);
  crop(rgb);
  return 0;
}

// Scene `which` with one of the game's object sprites drawn on it, at x, y on the screen, by the game's
// own draw_object_sprites (6:A808): `rgb` gets the 112 x 112 picture with it. Returns 0.
int dv_export_object(int which, int x, int y, int sprite, uint8_t *rgb) {
  uint8_t tiles[kTiles * kTiles];
  dv_export_scene(which, rgb, tiles);
  uint8_t reserved = sprite0_reserved;
  uint8_t list[4];
  memcpy(list, object_sprite_list, 4);
  memset(oam_buffer, 0xFF, 256);
  object_sprite_list[0] = (uint8_t)x;
  object_sprite_list[1] = (uint8_t)y;
  object_sprite_list[2] = (uint8_t)sprite;
  object_sprite_list[3] = 0xFF;
  far_call_8020(0x65);  // draw_object_sprites
  memcpy(g_nes.oam, oam_buffer, sizeof(g_nes.oam));
  ppu_render_frame(frame);
  crop(rgb);
  memset(g_nes.oam, 0xFF, sizeof(g_nes.oam));
  memcpy(object_sprite_list, list, 4);
  sprite0_reserved = reserved;
  return 0;
}
