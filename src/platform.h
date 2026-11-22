// What the game needs from the machine it runs on: a window, the buttons, and the pace of a frame.
#ifndef DV_PLATFORM_H
#define DV_PLATFORM_H

#include <stddef.h>
#include <stdint.h>

#include "config.h"
#include "menu.h"

// Opens the window: `scale` times the game's picture, or of the frame the settings ask for when they
// ask for a wide one (src/video_geometry.h). What the settings say about the screen and the keys is
// read here and then never needed again. Returns 0, or -1 after saying why on stderr.
int platform_open(int scale, const DvConfig *settings);

// Starts the sound, mono, 16-bit samples at `sample_rate`. No sound card isn't an error: it says so on
// stderr, and platform_queue_audio does nothing.
void platform_open_audio(unsigned sample_rate);

// Sound to play after what's already waiting.
void platform_queue_audio(const int16_t *samples, size_t count);

// Shows a frame (`rgb`: 256 x 240 pixels by rows, 0x00RRGGBB) in the middle of the window, waits until
// it is time for the next, and returns 0 if the player has closed the window. *pad gets the buttons
// held, in the bits of g_nes.pad. screenshot, if not NULL, names a BMP file to write what the window
// shows.
int platform_frame(const uint32_t *rgb, uint8_t *pad, const char *screenshot);

// For playing with the mouse: hides the system's cursor and keeps it over the picture, as the game draws
// its own. Esc lets it go, and a click in the window takes it back.
void platform_capture_mouse(void);

// Where F12's pictures go: a screenshots folder is made in this directory, as the saves folder is
// (main.c). Call after platform_open, before the first platform_frame.
void platform_shot_folder(const char *dir);

// The frame driver's rewind keys: 1 for F5 (keep this moment), 2 for F9 (go back to the kept
// one), 0 for nothing asked. Reading one here is reading it once; a no-window run never has one.
int platform_state_key(void);

// Forgets the sound the card has been given but hasn't played: after going back to a kept
// moment, that sound is from a future that isn't coming.
void platform_drop_audio(void);

// F1 opens the settings menu (src/menu.h) inside the window: the game stands still the way it
// does paused, the frame carries a panel of choices at its right edge, and the game's own buttons
// walk it. Once a menu has stood on screen, this points at what the player left there — the
// window has already carried out its own share (sound and frame); the SwapAB and MouseAndTouch
// answers are for whoever owns them, as often as asked, until a new menu replaces them. NULL in
// a run without a window, and before any menu. Nothing here writes a settings file: keeping a
// choice for the next run is dejavu.ini's job.
const Menu *platform_menu(void);

void platform_close(void);

// Shows an error that stops the game where the player will see it: a message box in a release build on
// Windows (it works before platform_open, and needs no console), as zelda3's Die. Elsewhere, nothing.
void platform_show_error(const char *message);

#endif  // DV_PLATFORM_H
