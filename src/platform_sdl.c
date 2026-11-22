// The platform on SDL2 (zlib license, not part of this repo: tools/fetch_sdl2.py).
#include "platform.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "png.h"
#include "pointer.h"
#include "save_file.h"
#include "video_geometry.h"

#define SDL_MAIN_HANDLED
#include <SDL.h>

enum {
  kPictureWidth = 256,
  kPictureHeight = 240,
  kStickDeadZone = 16000,
  kPadA = 0x01, kPadB = 0x02, kPadSelect = 0x04, kPadStart = 0x08,
  kPadUp = 0x10, kPadDown = 0x20, kPadLeft = 0x40, kPadRight = 0x80,
  kAudioChunk = 512,      // samples the sound card takes at a time
  kAudioTargetFrames = 3, // how much to keep waiting: enough not to run dry, little enough to feel prompt
  kAudioMaxFrames = 10,   // more than this and it has fallen behind (a stall): start over
  kKeysPerButton = 4,     // names the [Controls] section may give one button
  kNameWords = 8,         // and the commas between them
};

// The NES's NTSC frame rate: 1,789,772.7 CPU cycles a second, 29,780.5 cycles a frame.
static const double kFramesPerSecond = 60.0988;

static SDL_Window *window;
static SDL_Renderer *renderer;
static SDL_Texture *texture;
static SDL_GameController *controller;
static Uint64 next_frame;
static SDL_AudioDeviceID audio;
static unsigned audio_rate;
static int audio_started;
static int mouse_captured;
static int running;  // 0 once the window is closed, said by pump_events
// The frame the picture is drawn in, and how the window is shown (src/video_geometry.h). Both are
// settings, and a window being dragged changes the frame when the setting says "fit".
static int frame_width = kPictureWidth;
static int ratio_w = kRatioStock, ratio_h = kRatioStock;
static int fullscreen_wanted;  // what the settings ask for, so Alt+Enter goes back to that
static int fullscreen_shown;   // what the window is doing now
// The keys for each NES button, by the names the settings gave (src/config.h).
static SDL_Scancode key_codes[kDvKeyCount][kKeysPerButton];
static int key_count[kDvKeyCount];
static int volume_percent = 100;  // the settings' Volume: how loud the card gets what it's given
static int muted;                 // M, again M: silence in between
// P pauses and F12 takes a picture, which is where these live.
static int paused;
// F1 opens the settings menu (src/menu.h) beside the picture.
static Menu menu;        // the menu as it last stood on screen
static int menu_asked;   // F1 said open, or said close
static uint8_t menu_press;  // a menu button asked by an event, waiting for the menu to take it
static int menu_shown;   // there's something for main.c to look at now
static int integer_scale = 1;  // the settings' IntegerScale, which the menu can change live
static int menu_swap_ab;       // main.c owns SwapAB; the menu just holds it for the walk
static int menu_mouse;         // the same for MouseAndTouch — as the setting means it, movie or no
static int kept_key;  // 1 if F5 asked to keep this moment, 2 if F9 asked to go back to it
static char shot_dir[1100];    // the screenshots folder, next to the program (platform_shot_folder)
static int shot_dir_tried;
static unsigned shot_count;    // so two pictures in one second still get two files
static char pending_shot[1200];  // a picture asked for, to write at the next draw
static SDL_Texture *menu_panel;  // the settings panel, repainted while the menu stands open

// Where F12's pictures go: a screenshots folder next to the program, like the saves folder.
int platform_state_key(void) {
  int asked = kept_key;
  kept_key = 0;  // read once: the frame driver acts on it once
  return asked;
}

void platform_shot_folder(const char *dir) {
  snprintf(shot_dir, sizeof(shot_dir), "%s%s", dir, "screenshots");
}

// Named at the press; written at the next draw, where the renderer's buffer holds a whole frame.
static void take_shot(void) {
  if(pending_shot[0] || !shot_dir[0]) {
    return;
  }
  if(!shot_dir_tried) {
    shot_dir_tried = 1;  // it's no error if it's already there, and no disaster if it can't be made
    save_file_make_dir(shot_dir);  // the same two lines that make the saves folder
  }
  snprintf(pending_shot, sizeof(pending_shot), "%s%sdejavu-%ld-%u.bmp", shot_dir,
           "/", (long)time(NULL), ++shot_count);
}

// One name out of "up, w": with the spaces around it gone, which is what SDL looks names up by.
static char *next_name(char **where) {
  char *start = *where;
  while(*start == ',' || *start == ' ' || *start == '\t') {
    start++;
  }
  if(!*start) {
    return NULL;
  }
  char *comma = start + strcspn(start, ",");  // where this name ends in the list
  char *end = comma;
  while(end > start && (end[-1] == ' ' || end[-1] == '\t')) {
    end--;
  }
  *end = 0;
  *where = *comma ? comma + 1 : comma;
  return start;
}

// Which keys answer to each button. A name SDL doesn't have is said out loud and left out, so a typo
// in the settings costs one key and not the game.
static void read_key_names(const DvConfig *settings) {
  for(int button = 0; button < kDvKeyCount; button++) {
    char names[kDvKeyNamesSize];
    snprintf(names, sizeof(names), "%s", settings->keys[button]);
    char *where = names;
    for(char *name = next_name(&where); name; name = next_name(&where)) {
      SDL_Scancode code = SDL_GetScancodeFromName(name);
      if(code == SDL_SCANCODE_UNKNOWN) {
        fprintf(stderr, "dejavu: \"%s\" isn't a key's name, so nothing answers to it\n", name);
        continue;
      }
      if(key_count[button] < kKeysPerButton) {
        key_codes[button][key_count[button]++] = code;
      } else {
        fprintf(stderr, "dejavu: only %d keys can answer to one button: the rest are left out\n",
                kKeysPerButton);
        break;
      }
    }
  }
}

// Which menu button a key press means: the game's own buttons walk the menu, so the keys the
// player named for them — and their controller's buttons — answer here too. 0 means neither.
static uint8_t menu_bit_for_key(SDL_Scancode code) {
  static const uint8_t kBit[kDvKeyCount] = {
      kPadUp, kPadDown, kPadLeft, kPadRight, kPadA, kPadB, kPadStart, kPadSelect,
  };
  for(int button = 0; button < kDvKeyCount; button++) {
    for(int i = 0; i < key_count[button]; i++) {
      if(key_codes[button][i] == code) {
        return kBit[button];
      }
    }
  }
  return 0;
}

static uint8_t menu_bit_for_controller_button(int button) {
  switch(button) {
    case SDL_CONTROLLER_BUTTON_DPAD_UP: return kPadUp;
    case SDL_CONTROLLER_BUTTON_DPAD_DOWN: return kPadDown;
    case SDL_CONTROLLER_BUTTON_DPAD_LEFT: return kPadLeft;
    case SDL_CONTROLLER_BUTTON_DPAD_RIGHT: return kPadRight;
    case SDL_CONTROLLER_BUTTON_A: return kPadA;
    case SDL_CONTROLLER_BUTTON_B: return kPadB;
    case SDL_CONTROLLER_BUTTON_START: return kPadStart;
    case SDL_CONTROLLER_BUTTON_BACK: return kPadSelect;
    default: return 0;
  }
}

// How far across the frame the game draws, which is what the mouse is kept inside of. A room's
// screen reaches the frame's right edge; any other screen stops where the picture does.
static void pieces_bounds(const VideoPiece *pieces, int count, int *left, int *right) {
  *left = frame_width;
  *right = 0;
  for(int i = 0; i < count; i++) {
    if(pieces[i].x < *left) {
      *left = pieces[i].x;
    }
    if(pieces[i].x + pieces[i].width > *right) {
      *right = pieces[i].x + pieces[i].width;
    }
  }
}

static int confined_left = -1, confined_right = -1;  // what the window was last told

// Keeps the mouse over what the game draws, in the window's own units: the black outside it has no
// pointer to see, and neither has any letterboxing the window's shape asks for.
static void confine_mouse(void) {
  VideoPiece pieces[kMaxLayoutPieces];
  int count = video_pieces(frame_width, pieces, kMaxLayoutPieces);
  int left, right;
  pieces_bounds(pieces, count, &left, &right);
  confined_left = left;
  confined_right = right;
  int x1, y1, x2, y2;
  SDL_RenderLogicalToWindow(renderer, left, 0, &x1, &y1);
  SDL_RenderLogicalToWindow(renderer, right, kPictureHeight, &x2, &y2);
  SDL_Rect rect = {x1, y1, x2 - x1, y2 - y1};
  SDL_SetWindowMouseRect(window, &rect);
}

// The game's screen changes shape between a room and everything else, so this is looked at again every
// frame; the window is only told when it actually moves.
static void keep_mouse_over_the_game(const VideoPiece *pieces, int count) {
  if(!mouse_captured) {
    return;
  }
  int left, right;
  pieces_bounds(pieces, count, &left, &right);
  if(left != confined_left || right != confined_right) {
    confine_mouse();
  }
}

// The frame to draw in, and the window's own shape if that's what was asked for. Then the picture's
// place in it: centred, with the game's own black at either side.
static void set_frame(void) {
  int width, height;
  SDL_GetRendererOutputSize(renderer, &width, &height);
  frame_width = video_frame_width(ratio_w, ratio_h, width, height);
  SDL_RenderSetLogicalSize(renderer, frame_width, kPictureHeight);
  if(mouse_captured) {
    confine_mouse();
  }
}

// 0 a window, 1 the whole desktop, 2 the monitor's own mode. The window keeps its shape to come back to.
static void set_fullscreen(int mode) {
  Uint32 flags = mode == 1 ? SDL_WINDOW_FULLSCREEN_DESKTOP : mode == 2 ? SDL_WINDOW_FULLSCREEN : 0;
  if(SDL_SetWindowFullscreen(window, flags)) {
    fprintf(stderr, "dejavu: can't change how the window is shown: %s\n", SDL_GetError());
    return;
  }
  fullscreen_shown = mode;
  set_frame();
}

int platform_open(int scale, const DvConfig *settings) {
  read_key_names(settings);
  volume_percent = settings->volume;
  ratio_w = settings->ratio_w;
  ratio_h = settings->ratio_h;
  integer_scale = settings->integer_scale;
  menu_swap_ab = settings->swap_ab;
  menu_mouse = settings->mouse_and_touch;
  fullscreen_wanted = settings->fullscreen;
  SDL_SetMainReady();
  if(SDL_Init(SDL_INIT_VIDEO | SDL_INIT_GAMECONTROLLER)) {
    fprintf(stderr, "dejavu: can't start SDL: %s\n", SDL_GetError());
    return -1;
  }
  // A fixed ratio opens at that ratio, so the first thing you see is what you asked for. "Fit" opens
  // at the picture's own size and follows the window from then on.
  int width = video_frame_width(ratio_w, ratio_h, kPictureWidth * scale, kPictureHeight * scale);
  int flags = SDL_WINDOW_RESIZABLE;
  if(fullscreen_wanted == 1) {
    flags |= SDL_WINDOW_FULLSCREEN_DESKTOP;
  } else if(fullscreen_wanted == 2) {
    flags |= SDL_WINDOW_FULLSCREEN;
  }
  fullscreen_shown = fullscreen_wanted;
  window = SDL_CreateWindow("Deja Vu", SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED,
                            width * scale, kPictureHeight * scale, flags);
  if(!window) {
    fprintf(stderr, "dejavu: can't open a window: %s\n", SDL_GetError());
    return -1;
  }
  renderer = SDL_CreateRenderer(window, -1, 0);
  if(!renderer) {
    fprintf(stderr, "dejavu: can't draw in the window: %s\n", SDL_GetError());
    return -1;
  }
  SDL_SetHint(SDL_HINT_RENDER_SCALE_QUALITY, "0");  // sharp pixels
  // The frame's own size in NES pixels, so the scaling keeps every one of them square whatever the
  // window is: a wide frame is black at the sides, never a stretched picture.
  SDL_RenderSetIntegerScale(renderer, settings->integer_scale ? SDL_TRUE : SDL_FALSE);
  texture = SDL_CreateTexture(renderer, SDL_PIXELFORMAT_ARGB8888, SDL_TEXTUREACCESS_STREAMING,
                              kPictureWidth, kPictureHeight);
  if(!texture) {
    fprintf(stderr, "dejavu: can't make the picture's texture: %s\n", SDL_GetError());
    return -1;
  }
  set_frame();
  next_frame = SDL_GetPerformanceCounter();
  running = 1;
  return 0;
}

void platform_open_audio(unsigned sample_rate) {
  SDL_AudioSpec want = {0};
  want.freq = (int)sample_rate;
  want.format = AUDIO_S16SYS;
  want.channels = 1;
  want.samples = kAudioChunk;
  if(SDL_InitSubSystem(SDL_INIT_AUDIO)) {
    fprintf(stderr, "dejavu: no sound: %s\n", SDL_GetError());
    return;
  }
  audio = SDL_OpenAudioDevice(NULL, 0, &want, NULL, 0);  // SDL converts if the card wants otherwise
  if(!audio) {
    fprintf(stderr, "dejavu: no sound: %s\n", SDL_GetError());
    return;
  }
  audio_rate = sample_rate;
}

// Samples waiting, in the audio's units.
static unsigned audio_waiting(void) {
  return SDL_GetQueuedAudioSize(audio) / sizeof(int16_t);
}

void platform_queue_audio(const int16_t *samples, size_t count) {
  if(!audio || muted) {
    return;  // M: what the game makes isn't going to the card, and can't arrive late
  }
  // Volume is ours to apply, not the card's: it costs one multiply per sample, works on every sound
  // card SDL can open, and 100 gets here is the samples exactly as the game made them.
  if(volume_percent != 100) {
    static int16_t quieter[4096];  // the most any caller hands over
    if(count > sizeof(quieter) / sizeof(quieter[0])) {
      count = sizeof(quieter) / sizeof(quieter[0]);  // can't happen; said so the buffer can't be
    }
    for(size_t i = 0; i < count; i++) {
      quieter[i] = (int16_t)(samples[i] * volume_percent / 100);
    }
    samples = quieter;
  }
  unsigned frame = audio_rate / 60;
  if(audio_waiting() > frame * kAudioMaxFrames) {
    SDL_ClearQueuedAudio(audio);
    SDL_PauseAudioDevice(audio, 1);
    audio_started = 0;
  }
  SDL_QueueAudio(audio, samples, (Uint32)(count * sizeof(int16_t)));
  if(!audio_started && audio_waiting() >= frame * kAudioTargetFrames) {
    SDL_PauseAudioDevice(audio, 0);  // it starts paused, until there's enough not to run dry at once
    audio_started = 1;
  }
}

void platform_drop_audio(void) {
  if(audio) {
    SDL_ClearQueuedAudio(audio);  // what's queued is the sound of frames that won't come
  }
}

void platform_show_error(const char *message) {
#if defined(NDEBUG) && defined(_WIN32)
  SDL_ShowSimpleMessageBox(SDL_MESSAGEBOX_ERROR, "Deja Vu", message, NULL);
#else
  (void)message;
#endif
}

static int key_is_held(int button, const Uint8 *keys) {
  for(int i = 0; i < key_count[button]; i++) {
    if(keys[key_codes[button][i]]) {
      return 1;
    }
  }
  return 0;
}

static uint8_t read_buttons(void) {
  const Uint8 *keys = SDL_GetKeyboardState(NULL);
  uint8_t pad = 0;
  if(key_is_held(kDvKeyUp, keys)) pad |= kPadUp;
  if(key_is_held(kDvKeyDown, keys)) pad |= kPadDown;
  if(key_is_held(kDvKeyLeft, keys)) pad |= kPadLeft;
  if(key_is_held(kDvKeyRight, keys)) pad |= kPadRight;
  if(key_is_held(kDvKeyA, keys)) pad |= kPadA;
  if(key_is_held(kDvKeyB, keys)) pad |= kPadB;
  if(key_is_held(kDvKeyStart, keys)) pad |= kPadStart;
  if(key_is_held(kDvKeySelect, keys)) pad |= kPadSelect;
  if(controller) {
    // By position: the NES's A is on the right and its B to the left of it.
    if(SDL_GameControllerGetButton(controller, SDL_CONTROLLER_BUTTON_B)) pad |= kPadA;
    if(SDL_GameControllerGetButton(controller, SDL_CONTROLLER_BUTTON_A)) pad |= kPadB;
    if(SDL_GameControllerGetButton(controller, SDL_CONTROLLER_BUTTON_BACK)) pad |= kPadSelect;
    if(SDL_GameControllerGetButton(controller, SDL_CONTROLLER_BUTTON_START)) pad |= kPadStart;
    if(SDL_GameControllerGetButton(controller, SDL_CONTROLLER_BUTTON_DPAD_UP)) pad |= kPadUp;
    if(SDL_GameControllerGetButton(controller, SDL_CONTROLLER_BUTTON_DPAD_DOWN)) pad |= kPadDown;
    if(SDL_GameControllerGetButton(controller, SDL_CONTROLLER_BUTTON_DPAD_LEFT)) pad |= kPadLeft;
    if(SDL_GameControllerGetButton(controller, SDL_CONTROLLER_BUTTON_DPAD_RIGHT)) pad |= kPadRight;
    int x = SDL_GameControllerGetAxis(controller, SDL_CONTROLLER_AXIS_LEFTX);
    int y = SDL_GameControllerGetAxis(controller, SDL_CONTROLLER_AXIS_LEFTY);
    if(y < -kStickDeadZone) pad |= kPadUp;
    if(y > kStickDeadZone) pad |= kPadDown;
    if(x < -kStickDeadZone) pad |= kPadLeft;
    if(x > kStickDeadZone) pad |= kPadRight;
  }
  return pad;
}

// The same picture as a PNG beside the BMP: same name, .png on the end, the window's pixels as
// truecolor. A file too big for the buffer isn't a disaster — the BMP is already written.
static void write_picture_png(const char *bmp_path, const SDL_Surface *surface, int width, int height) {
  size_t base = strlen(bmp_path);
  char png_path[1200];
  if(base < 5 || strcmp(bmp_path + base - 4, ".bmp") || base - 4 >= sizeof(png_path) - 5) {
    return;  // not a name this can put .png on; the picture still has its BMP
  }
  snprintf(png_path, sizeof(png_path), "%.*s.png", (int)(base - 4), bmp_path);
  size_t size = (size_t)width * (size_t)height * 3;
  uint8_t *rgb = malloc(size);
  if(!rgb) {
    return;
  }
  for(int y = 0; y < height; y++) {
    const uint32_t *row = (const uint32_t *)((const uint8_t *)surface->pixels + (size_t)y * surface->pitch);
    uint8_t *out = rgb + (size_t)y * (size_t)width * 3;
    for(int x = 0; x < width; x++) {
      out[x * 3] = (uint8_t)(row[x] >> 16);      // red
      out[x * 3 + 1] = (uint8_t)(row[x] >> 8);   // green
      out[x * 3 + 2] = (uint8_t)row[x];          // blue
    }
  }
  png_write_rgb(png_path, rgb, width, height, width * 3);
  free(rgb);
}

static void write_screenshot(const char *path) {
  int width, height;
  SDL_GetRendererOutputSize(renderer, &width, &height);
  SDL_Surface *surface = SDL_CreateRGBSurfaceWithFormat(0, width, height, 32, SDL_PIXELFORMAT_ARGB8888);
  if(surface && !SDL_RenderReadPixels(renderer, NULL, SDL_PIXELFORMAT_ARGB8888, surface->pixels,
                                      surface->pitch)) {
    SDL_SaveBMP(surface, path);
    write_picture_png(path, surface, width, height);  // the same picture again, in the format people share
  }
  SDL_FreeSurface(surface);
}

static void set_mouse_captured(int captured) {
  mouse_captured = captured;
  confined_left = confined_right = -1;  // asked again from the top when it is taken back
  SDL_ShowCursor(captured ? SDL_DISABLE : SDL_ENABLE);
  if(captured) {
    confine_mouse();
  } else {
    SDL_SetWindowMouseRect(window, NULL);
    pointer_button(0, 0);  // whatever was down stays down in the game otherwise
    pointer_button(1, 0);
  }
  SDL_SetWindowMouseGrab(window, captured ? SDL_TRUE : SDL_FALSE);
}

void platform_capture_mouse(void) {
  set_mouse_captured(1);
}

// SDL has already put a mouse's place in the frame's pixels, and a finger's in fractions of the window,
// as the renderer's logical size asks; video_pointer_x takes it from there onto the picture, which is
// what the game thinks in. It also makes a mouse of each finger, which is left out here. A mouse that
// has been let go is the system's, until a click takes it back.
static void pointer_event(const SDL_Event *event) {
  switch(event->type) {
    case SDL_MOUSEMOTION:
      if(mouse_captured && event->motion.which != SDL_TOUCH_MOUSEID) {
        pointer_move(video_pointer_x(event->motion.x, event->motion.y, frame_width), event->motion.y);
      }
      break;
    case SDL_MOUSEBUTTONDOWN:
    case SDL_MOUSEBUTTONUP:
      if(g_pointer_on && !mouse_captured && event->type == SDL_MOUSEBUTTONDOWN &&
         event->button.which != SDL_TOUCH_MOUSEID) {
        set_mouse_captured(1);
      } else if(mouse_captured && event->button.which != SDL_TOUCH_MOUSEID) {
        int down = event->type == SDL_MOUSEBUTTONDOWN;
        if(event->button.button == SDL_BUTTON_LEFT) {
          if(down) {
            pointer_move(video_pointer_x(event->button.x, event->button.y, frame_width),
                        event->button.y);
          }
          pointer_button(0, down);
        } else if(event->button.button == SDL_BUTTON_RIGHT) {
          pointer_button(1, down);
        }
      }
      break;
    case SDL_FINGERDOWN:
    case SDL_FINGERMOTION:
    case SDL_FINGERUP: {
      // A finger's place is a fraction of the window; the renderer's own letterboxing comes off first.
      int window_w, window_h;
      SDL_GetWindowSize(window, &window_w, &window_h);
      float lx, ly;
      SDL_RenderWindowToLogical(renderer, event->tfinger.x * window_w, event->tfinger.y * window_h,
                               &lx, &ly);
      int x = video_pointer_x((int)lx, (int)ly, frame_width), y = (int)ly;
      long long id = (long long)event->tfinger.fingerId;
      if(event->type == SDL_FINGERDOWN) {
        pointer_finger_down(id, x, y);
      } else if(event->type == SDL_FINGERUP) {
        pointer_finger_up(id, x, y);
      } else {
        pointer_finger_move(id, x, y);
      }
      break;
    }
    case SDL_KEYDOWN:
      if(menu_asked) {
        menu_press |= menu_bit_for_key(event->key.keysym.scancode);
      }
      if(mouse_captured && event->key.keysym.scancode == SDL_SCANCODE_ESCAPE) {
        set_mouse_captured(0);
      }
      if(event->key.keysym.scancode == SDL_SCANCODE_F11 ||
         (event->key.keysym.scancode == SDL_SCANCODE_RETURN &&
          (event->key.keysym.mod & (KMOD_ALT | KMOD_GUI)))) {
        set_fullscreen(fullscreen_shown ? 0 : fullscreen_wanted ? fullscreen_wanted : 1);
      }
      if(event->key.keysym.scancode == SDL_SCANCODE_F12) {
        take_shot();  // a picture of the window, no settings to turn on
      }
      if(event->key.keysym.scancode == SDL_SCANCODE_F5 || event->key.keysym.scancode == SDL_SCANCODE_F9) {
        // The frame driver keeps and returns to a moment, between frames; this only remembers asking.
        kept_key = event->key.keysym.scancode == SDL_SCANCODE_F5 ? 1 : 2;
      }
      if(event->key.keysym.scancode == SDL_SCANCODE_M) {
        muted = !muted;  // M is none of the game's default keys either
        if(audio) {
          SDL_ClearQueuedAudio(audio);  // even the half-second already past shouldn't sound
        }
        puts(muted ? "dejavu: sound off" : "dejavu: sound on");
      }
      if(event->key.keysym.scancode == SDL_SCANCODE_F1) {
        menu_asked = !menu_asked;  // F1 opens the menu and F1 closes it again
      }
      if(event->key.keysym.scancode == SDL_SCANCODE_P) {
        paused = !paused;  // P is none of the game's keys, so this is purely the window's
      }
      break;
    case SDL_WINDOWEVENT:
      // The frame follows the window when it is dragged, and when full screen changes its size.
      if(event->window.event == SDL_WINDOWEVENT_SIZE_CHANGED) {
        set_frame();
      }
      break;
    default:
      break;
  }
}

// The window's and the controller's news, including all of what pointer_event is about. A closed
// window is remembered here so the paused hold below can end on it too.
static void pump_events(void) {
  SDL_Event event;
  while(SDL_PollEvent(&event)) {
    if(event.type == SDL_QUIT) {
      running = 0;
    } else if(event.type == SDL_CONTROLLERDEVICEADDED && !controller) {
      controller = SDL_GameControllerOpen(event.cdevice.which);
    } else if(event.type == SDL_CONTROLLERDEVICEREMOVED && controller &&
              event.cdevice.which == SDL_JoystickInstanceID(SDL_GameControllerGetJoystick(controller))) {
      SDL_GameControllerClose(controller);
      controller = NULL;
    } else if(event.type == SDL_CONTROLLERBUTTONDOWN && menu_asked) {
      menu_press |= menu_bit_for_controller_button(event.cbutton.button);
    } else {
      pointer_event(&event);
    }
  }
}

// The picture in the window, its parts where video_pieces says they go — without presenting, so
// the menu can stand between the parts and the showing.
static void paint_frame(const uint32_t *rgb) {
  SDL_UpdateTexture(texture, NULL, rgb, kPictureWidth * (int)sizeof(rgb[0]));
  SDL_SetRenderDrawColor(renderer, 0, 0, 0, 255);
  SDL_RenderClear(renderer);
  // The game's own black is what its parts sit in, so a wide frame reads as more of the same screen
  // and not as a picture pasted on a page. A room's screen comes in three parts, spread out; anything
  // else comes in one.
  VideoPiece pieces[kMaxLayoutPieces];
  int count = video_pieces(frame_width, pieces, kMaxLayoutPieces);
  for(int i = 0; i < count; i++) {
    SDL_Rect from = {pieces[i].src_x, pieces[i].src_y, pieces[i].width, pieces[i].height};
    SDL_Rect to = {pieces[i].x, pieces[i].y, pieces[i].width, pieces[i].height};
    SDL_RenderCopy(renderer, texture, &from, &to);
  }
  keep_mouse_over_the_game(pieces, count);
}

// Screenshots are written here because at this moment the renderer's buffer holds one whole frame:
// the one about to be shown.
static void draw_frame(const uint32_t *rgb, const char *screenshot) {
  paint_frame(rgb);
  if(screenshot) {
    write_screenshot(screenshot);
  }
  if(pending_shot[0]) {
    write_screenshot(pending_shot);
    pending_shot[0] = 0;
  }
  SDL_RenderPresent(renderer);
}

// While paused: the same picture goes on being drawn, buttons are not read, the game does not step,
// and the queued sound is dropped so that what you hear after P picks up from now, not from before.
// The next frame's own catch-up guard keeps the clock from racing after a long pause.
static void hold_paused(const uint32_t *rgb) {
  if(audio) {
    SDL_ClearQueuedAudio(audio);
    SDL_PauseAudioDevice(audio, 1);
  }
  while(paused && running) {
    SDL_Delay(10);  // prompt enough to feel live, slow enough that the window isn't being spun
    pump_events();
    draw_frame(rgb, NULL);
  }
  if(audio && audio_started) {
    SDL_PauseAudioDevice(audio, 0);
  }
}

// Paint a word in the menu's own 5×7 capitals (src/menu.c cut the font): one logical pixel per
// font pixel, so the panel scales with the picture and stays square with it. Lower case, if a
// future word brings any, becomes upper.
static void paint_text(uint32_t *px, int pitch_px, int x, int y, const char *text, uint32_t color) {
  enum { kGlyphW = 5, kGlyphH = 7, kStep = 6 };
  for(const char *c = text; *c; c++) {
    char letter = *c >= 'a' && *c <= 'z' ? (char)(*c - 'a' + 'A') : *c;
    for(int row = 0; row < kGlyphH; row++) {
      for(int col = 0; col < kGlyphW; col++) {
        if(menu_glyph_bit(letter, col, row)) {
          px[(y + row) * pitch_px + x + col] = color;
        }
      }
    }
    x += kStep;
  }
}

enum {
  kMenuCols = 20,  // characters across the panel: the longest hint fills it exactly
  kMenuStep = 6,   // a glyph plus the gap after it
  kMenuLineH = 8,  // a glyph plus the gap below it
  kMenuMargin = 6,
  kMenuLines = 1 + 1 + kMenuRows + 1 + 2,  // title, gap, the rows, gap, two hints
};

// The panel of choices, painted fresh into a texture on every frame of a frozen game: it is small,
// and it sits at the frame's right edge, where a wide frame already has black to sit in.
static void paint_panel(void) {
  int w = kMenuMargin * 2 + kMenuCols * kMenuStep, h = kMenuMargin * 2 + kMenuLines * kMenuLineH;
  if(!menu_panel) {
    menu_panel = SDL_CreateTexture(renderer, SDL_PIXELFORMAT_ARGB8888, SDL_TEXTUREACCESS_STREAMING, w,
                                   h);
  }
  uint32_t *px;
  int pitch;
  if(!menu_panel || SDL_LockTexture(menu_panel, NULL, (void **)&px, &pitch)) {
    return;
  }
  int pitch_px = pitch / (int)sizeof(px[0]);
  uint32_t bg = 0xFF101418u, edge = 0xFF90A0B0u, ink = 0xFFE8E8E8u, title = 0xFFE8D858u;
  uint32_t pick = 0xFF2850A0u, picked = 0xFFFFFFFFu, note = 0xFFA8A8A8u;
  for(int y = 0; y < h; y++) {
    for(int x = 0; x < w; x++) {
      px[y * pitch_px + x] = (x == 0 || y == 0 || x == w - 1 || y == h - 1) ? edge : bg;
    }
  }
  for(int y = kMenuMargin + (2 + menu.row) * kMenuLineH - 1;
      y < kMenuMargin + (2 + menu.row) * kMenuLineH + kMenuLineH - 1 && y < h - 1; y++) {
    for(int x = 2; x < w - 2; x++) {
      px[y * pitch_px + x] = pick;
    }
  }
  paint_text(px, pitch_px, kMenuMargin, kMenuMargin, "SETTINGS MENU", title);
  char text[kMenuRowText];
  for(int row = 0; row < kMenuRows; row++) {
    int y = kMenuMargin + (2 + row) * kMenuLineH;
    uint32_t ink_row = row == menu.row ? picked : ink;
    paint_text(px, pitch_px, kMenuMargin, y, menu_row_name(&menu, row), ink_row);
    menu_row_value(&menu, row, text, sizeof(text));
    paint_text(px, pitch_px, w - kMenuMargin - (int)strlen(text) * kMenuStep, y, text, ink_row);
  }
  for(int line = 0; line < 2; line++) {
    menu_hint(&menu, line, text, sizeof(text));
    paint_text(px, pitch_px, kMenuMargin, kMenuMargin + (2 + kMenuRows + 1 + line) * kMenuLineH, text,
               note);
  }
  SDL_UnlockTexture(menu_panel);
  SDL_Rect to = {frame_width - w - 4, (kPictureHeight - h) / 2, w, h};
  SDL_RenderCopy(renderer, menu_panel, NULL, &to);
}

// While the menu is open: the game stands still as it does paused, but the sound goes on playing —
// a setting you can hear while you change it is worth the extra few lines. The buttons that move
// the menu are the game's own — the keys the player named and the controller's buttons — and they
// arrive as events, so no press is too quick and a held one repeats at the system's own pace. The
// window's settings take effect as they're chosen; what main.c owns waits for the close, which is
// what platform_menu is for.
static void hold_menu(const uint32_t *rgb) {
  DvConfig now;
  config_defaults(&now);
  now.volume = volume_percent;
  now.ratio_w = ratio_w;
  now.ratio_h = ratio_h;
  now.integer_scale = integer_scale;
  now.fullscreen = fullscreen_shown;
  now.swap_ab = menu_swap_ab;
  now.mouse_and_touch = menu_mouse;  // the setting's answer, not the pointer's: a movie holds the
  menu_open(&menu, &now);            // mouse off without changing what the setting said
  menu_press = 0;                    // whatever was held on the way in isn't the menu's to take
  while(menu_asked && running && !menu.closed) {
    SDL_Delay(16);  // one frame at a time, as gentle as the pause hold
    pump_events();
    uint8_t fresh = menu_press;
    menu_press = 0;
    if(fresh & kPadUp) {
      menu_move(&menu, 1);
    }
    if(fresh & kPadDown) {
      menu_move(&menu, 0);
    }
    if(fresh & kPadLeft) {
      menu_turn(&menu, 1);
    }
    if(fresh & kPadRight) {
      menu_turn(&menu, 0);
    }
    if(fresh & (kPadA | kPadStart)) {
      menu_pick(&menu);
    }
    if(fresh & (kPadB | kPadSelect)) {
      menu.closed = 1;  // B is the game's own way out of everything
    }
    if(menu.volume != volume_percent) {
      volume_percent = menu.volume;
    }
    if(menu.ratio_w != ratio_w || menu.ratio_h != ratio_h) {
      ratio_w = menu.ratio_w;
      ratio_h = menu.ratio_h;
      set_frame();
    }
    if(menu.integer_scale != integer_scale) {
      integer_scale = menu.integer_scale;
      SDL_RenderSetIntegerScale(renderer, integer_scale ? SDL_TRUE : SDL_FALSE);
      set_frame();
    }
    if((menu.fullscreen != 0) != (fullscreen_shown != 0)) {
      set_fullscreen(menu.fullscreen ? 1 : 0);
    }
    paint_frame(rgb);
    paint_panel();
    SDL_RenderPresent(renderer);
    if(pending_shot[0]) {  // F12 catches the menu as it stands, panel and all
      write_screenshot(pending_shot);
      pending_shot[0] = 0;
    }
  }
  menu_asked = 0;
  menu_shown = 1;
  menu_swap_ab = menu.swap_ab;  // the next walk starts where this one left off
  menu_mouse = menu.mouse_and_touch;
  if(!menu.mouse_and_touch && mouse_captured) {
    set_mouse_captured(0);  // the pointer isn't kept for a game that doesn't want it now
  }
}

// What the last menu left: volume and the frame the window has already carried out, and the two
// settings main.c owns — SwapAB and MouseAndTouch — for it to take when it's ready. NULL until a
// menu has stood on screen at all.
const Menu *platform_menu(void) {
  return menu_shown ? &menu : NULL;
}

int platform_frame(const uint32_t *rgb, uint8_t *pad, const char *screenshot) {
  pump_events();
  *pad = read_buttons();

  draw_frame(rgb, screenshot);
  if(paused) {
    hold_paused(rgb);
  }
  if(menu_asked) {
    hold_menu(rgb);
  }

  // To the frame's time: most of the way asleep, the rest watching the clock.
  Uint64 frequency = SDL_GetPerformanceFrequency();
  double frame_time = (double)frequency / kFramesPerSecond;
  // The sound card's clock and this one drift apart. Leaning the frame time by up to 1% keeps the
  // sound's queue about where it should be, without changing its pitch or any sample.
  if(audio_started) {
    double target = (double)audio_rate / kFramesPerSecond * kAudioTargetFrames;
    double error = ((double)audio_waiting() - target) / target;
    frame_time *= 1.0 + (error > 1 ? 1 : error < -1 ? -1 : error) * 0.01;
  }
  next_frame += (Uint64)frame_time;
  Uint64 now = SDL_GetPerformanceCounter();
  if(now > next_frame + frequency / 4) {
    next_frame = now;  // far behind (the window was being dragged, say): don't rush to catch up
  }
  while(now < next_frame) {
    Uint64 ms = (next_frame - now) * 1000 / frequency;
    if(ms > 2) {
      SDL_Delay((Uint32)(ms - 2));
    }
    now = SDL_GetPerformanceCounter();
  }
  return running;
}

void platform_close(void) {
  if(audio) {
    SDL_CloseAudioDevice(audio);
  }
  if(controller) {
    SDL_GameControllerClose(controller);
  }
  SDL_DestroyTexture(menu_panel);  // NULL until a menu has been painted, which is fine here
  SDL_DestroyTexture(texture);
  SDL_DestroyRenderer(renderer);
  SDL_DestroyWindow(window);
  SDL_Quit();
}
