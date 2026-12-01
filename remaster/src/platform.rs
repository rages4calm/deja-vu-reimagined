//! src/platform.h, on winit + wgpu + cpal + gilrs instead of SDL2. main.c drives the game exactly as
//! it does with src/platform_sdl.c, and calls these once a frame; this file mirrors that one's
//! behavior (keys, menu, pause, kept moments, screenshots, mouse, pacing) so the two programs play
//! the same. The window's events are pumped from inside platform_frame (winit's pump_events), since
//! the C loop owns the thread.
use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gilrs::{Button, Gilrs};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::platform::pump_events::{EventLoopExtPumpEvents, PumpStatus};
#[cfg(not(windows))]
use winit::window::CursorGrabMode;
use winit::window::{Fullscreen, Window, WindowId};

use crate::audio::{self, Audio};
use crate::recorder;
use crate::ffi::{self, DvConfig, Menu, VideoPiece, SCREEN_H, SCREEN_W};
use crate::gpu::{Gpu, Panel, Remaster, Shot, Viewport};
use crate::ui::{self, Layout};
use crate::keys::key_from_name;
use crate::looks;

/// The NES's NTSC frame rate: 1,789,772.7 CPU cycles a second, 29,780.5 cycles a frame.
const FRAMES_PER_SECOND: f64 = 60.0988;
const STICK_DEAD_ZONE: f32 = 16000.0 / 32768.0;

// The settings panel (src/menu.h), as src/platform_sdl.c lays it out.
const MENU_COLS: i32 = 20;
const MENU_STEP: i32 = 6;
const MENU_LINE_H: i32 = 8;
const MENU_MARGIN: i32 = 6;
const MENU_LINES: i32 = 1 + 1 + ffi::MENU_ROWS + 1 + 2;
const PANEL_W: i32 = MENU_MARGIN * 2 + MENU_COLS * MENU_STEP;
const PANEL_H: i32 = MENU_MARGIN * 2 + MENU_LINES * MENU_LINE_H;

struct App {
    want_size: Option<PhysicalSize<u32>>,
    want_fullscreen: bool,
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    running: bool,

    frame_width: i32,
    ratio_w: c_int,
    ratio_h: c_int,
    integer_scale: bool,
    fullscreen_wanted: c_int,
    fullscreen_shown: c_int,
    viewport: Viewport,

    key_codes: Vec<Vec<KeyCode>>,
    held: HashSet<KeyCode>,
    modifiers: ModifiersState,
    gilrs: Option<Gilrs>,
    pad: Option<gilrs::GamepadId>,

    volume: c_int,
    muted: bool,
    paused: bool,
    audio: Option<Audio>,

    menu: Menu,
    menu_asked: bool,
    menu_press: u8,
    menu_shown: bool,
    menu_swap_ab: c_int,
    menu_mouse: c_int,

    kept_key: c_int,
    shot_dir: String,
    shot_dir_tried: bool,
    shot_count: u32,
    pending_shot: Option<String>,

    mouse_captured: bool,
    last_cursor: Option<PhysicalPosition<f64>>,
    focused: bool,
    confined: Option<(i32, i32, i32, i32)>,
    looks: Vec<looks::Look>,
    look: usize,
    // The remastered layout (F3 switches it and the classic one): on for a room's screen, with each
    // scene's painting if art/hd has one (src/art.rs).
    remastered: bool,
    art: std::collections::HashMap<u8, (f32, f32, crate::art::Square)>,
    art_layers: std::collections::HashMap<u8, Vec<(crate::art::Shows, (i32, i32, i32, i32))>>, // when each layer shows, and its box on the picture
    layout: Option<Layout>,
    font: Option<crate::font::Font>,
    text_open: bool,
    objects: Vec<ui::Object>, // painted objects on screen, topmost first, for clicks (ui::onto_object)
}

struct Platform {
    event_loop: EventLoop<()>,
    app: App,
    next_frame: Instant,
}

thread_local! {
    static PLATFORM: RefCell<Option<Platform>> = const { RefCell::new(None) };
    static SHOT_DIR: RefCell<String> = const { RefCell::new(String::new()) };
}

fn with<R>(f: impl FnOnce(&mut Platform) -> R) -> Option<R> {
    PLATFORM.with(|p| p.borrow_mut().as_mut().map(f))
}

impl App {
    /// The frame to draw in, and where it sits in the window: square pixels, centered, whole
    /// multiples if IntegerScale says so (as SDL_RenderSetLogicalSize + SetIntegerScale did).
    fn set_frame(&mut self) {
        let Some(gpu) = &self.gpu else { return };
        let (w, h) = gpu.size();
        self.frame_width = unsafe { ffi::video_frame_width(self.ratio_w, self.ratio_h, w as c_int, h as c_int) };
        let fit = (w as f32 / self.frame_width as f32).min(h as f32 / SCREEN_H as f32);
        let scale = if self.integer_scale && fit >= 1.0 { fit.floor() } else { fit };
        self.viewport = Viewport {
            x: ((w as f32 - self.frame_width as f32 * scale) / 2.0).floor(),
            y: ((h as f32 - SCREEN_H as f32 * scale) / 2.0).floor(),
            scale,
        };
    }

    fn pieces(&self) -> Vec<VideoPiece> {
        let mut pieces = [VideoPiece::default(); ffi::MAX_LAYOUT_PIECES];
        let count = unsafe { ffi::video_pieces(self.frame_width, pieces.as_mut_ptr(), pieces.len() as c_int) };
        pieces[..count.max(0) as usize].to_vec()
    }

    /// A place in the window, in the frame's pixels, kept over what the game draws (a room's screen
    /// reaches the frame's edge; any other stops where the picture does).
    fn to_frame(&self, position: PhysicalPosition<f64>) -> (c_int, c_int) {
        let pieces = self.pieces();
        let left = pieces.iter().map(|p| p.x).min().unwrap_or(0);
        let right = pieces.iter().map(|p| p.x + p.width).max().unwrap_or(self.frame_width);
        let x = ((position.x as f32 - self.viewport.x) / self.viewport.scale).floor() as c_int;
        let y = ((position.y as f32 - self.viewport.y) / self.viewport.scale).floor() as c_int;
        (x.clamp(left, (right - 1).max(left)), y.clamp(0, SCREEN_H as c_int - 1))
    }

    /// Where the game should think the pointer is, for a place in the window: through the remastered
    /// layout when it's showing, else through the classic frame.
    /// None where nothing on the NES screen answers (the desk between the remastered panels): the
    /// pointer then stays where it was for the game.
    fn pointer_place(&self, position: PhysicalPosition<f64>) -> Option<(c_int, c_int)> {
        if let Some(layout) = &self.layout {
            let nes = layout.to_nes(position.x as f32, position.y as f32, self.text_open)?;
            return Some(ui::onto_object(&self.objects, nes));
        }
        let (x, y) = self.to_frame(position);
        Some((self.pointer_x(x, y), y))
    }

    fn pointer_x(&self, x: c_int, y: c_int) -> c_int {
        unsafe { ffi::video_pointer_x(x, y, self.frame_width) }
    }

    fn set_mouse_captured(&mut self, captured: bool) {
        self.mouse_captured = captured;
        self.confined = None; // asked again from the top when it is taken back
        if let Some(window) = self.window.as_ref().filter(|_| !fast_capture()) {
            window.set_cursor_visible(!captured);
        }
        self.confine_mouse();
        if !captured {
            unsafe {
                ffi::pointer_button(0, 0); // whatever was down stays down in the game otherwise
                ffi::pointer_button(1, 0);
            }
        }
    }

    /// Keeps the system's cursor over what the game draws, as SDL_SetWindowMouseRect did: the black
    /// outside it has no pointer to see. On Windows that's ClipCursor to that rectangle on the screen,
    /// asked again whenever it moves (the screen changes shape between a room and everything else,
    /// and the window can be moved or resized); while the window isn't in front it's let go.
    /// winit's own Confined grab isn't used: on Windows it held the cursor still in the window's middle.
    fn confine_mouse(&mut self) {
        let Some(window) = &self.window else { return };
        if fast_capture() {
            return; // a headless run never touches the real mouse (its window isn't even shown)
        }
        let want = if self.mouse_captured && self.focused && self.layout.is_some() {
            let origin = window.inner_position().unwrap_or_default();
            let size = window.inner_size();
            Some((origin.x, origin.y, origin.x + size.width as i32, origin.y + size.height as i32))
        } else if self.mouse_captured && self.focused {
            let pieces = self.pieces();
            let left = pieces.iter().map(|p| p.x).min().unwrap_or(0);
            let right = pieces.iter().map(|p| p.x + p.width).max().unwrap_or(self.frame_width);
            let origin = window.inner_position().unwrap_or_default();
            let v = self.viewport;
            Some((
                origin.x + (v.x + left as f32 * v.scale) as i32,
                origin.y + v.y as i32,
                origin.x + (v.x + right as f32 * v.scale) as i32,
                origin.y + (v.y + SCREEN_H as f32 * v.scale) as i32,
            ))
        } else {
            None
        };
        if want == self.confined {
            return;
        }
        self.confined = want;
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::Foundation::RECT;
            use windows_sys::Win32::UI::WindowsAndMessaging::ClipCursor;
            match want {
                Some((left, top, right, bottom)) => {
                    let rect = RECT { left, top, right, bottom };
                    ClipCursor(&rect);
                }
                None => {
                    ClipCursor(std::ptr::null());
                }
            }
        }
        #[cfg(not(windows))]
        {
            let mode = if want.is_some() { CursorGrabMode::Confined } else { CursorGrabMode::None };
            let _ = window.set_cursor_grab(mode);
        }
    }

    /// Picks how the frame is shown (src/looks.rs): a built-in filter or a RetroArch preset. A preset
    /// that won't load is said out loud and skipped, keeping the look before it.
    fn set_look(&mut self, index: usize) {
        let Some(gpu) = &mut self.gpu else { return };
        let look = &self.looks[index];
        let result = match &look.kind {
            looks::Kind::Builtin(mode) => {
                gpu.set_builtin(*mode);
                Ok(())
            }
            looks::Kind::Preset(path) => gpu.load_preset(path),
        };
        match result {
            Ok(()) => {
                self.look = index;
                println!("dejavu: the picture is {} now (F2 for the next)", look.name);
                if let Some(window) = &self.window {
                    window.set_title(&format!("Deja Vu - {}", look.name));
                }
            }
            Err(e) => eprintln!("dejavu: the shader {} didn't load: {e}", look.name),
        }
    }

    fn set_fullscreen(&mut self, mode: c_int) {
        if let Some(window) = &self.window {
            // Both of the settings' full screens are the desktop's own mode here: an exclusive mode
            // change buys nothing for a 256 x 240 picture, and it's what fails most on laptops.
            window.set_fullscreen(if mode != 0 { Some(Fullscreen::Borderless(None)) } else { None });
            self.fullscreen_shown = mode;
        }
    }

    fn take_shot(&mut self) {
        if self.pending_shot.is_some() || self.shot_dir.is_empty() {
            return;
        }
        if !self.shot_dir_tried {
            self.shot_dir_tried = true;
            if let Ok(dir) = CString::new(self.shot_dir.clone()) {
                unsafe { ffi::save_file_make_dir(dir.as_ptr()) };
            }
        }
        self.shot_count += 1;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        self.pending_shot = Some(format!("{}/dejavu-{}-{}.bmp", self.shot_dir, now, self.shot_count));
    }

    fn menu_bit_for_key(&self, code: KeyCode) -> u8 {
        const BITS: [u8; ffi::KEY_COUNT] =
            [ffi::PAD_UP, ffi::PAD_DOWN, ffi::PAD_LEFT, ffi::PAD_RIGHT, ffi::PAD_A, ffi::PAD_B, ffi::PAD_START, ffi::PAD_SELECT];
        for (button, codes) in self.key_codes.iter().enumerate() {
            if codes.contains(&code) {
                return BITS[button];
            }
        }
        0
    }

    fn key_down(&mut self, code: KeyCode, repeat: bool) {
        if self.menu_asked {
            self.menu_press |= self.menu_bit_for_key(code);
        }
        if repeat {
            return; // the window's own keys act once a press
        }
        match code {
            KeyCode::Escape if self.mouse_captured => self.set_mouse_captured(false),
            KeyCode::F11 => self.toggle_fullscreen(),
            KeyCode::Enter | KeyCode::NumpadEnter if self.modifiers.alt_key() || self.modifiers.super_key() => {
                self.toggle_fullscreen()
            }
            KeyCode::F12 => self.take_shot(),
            KeyCode::F5 => self.kept_key = 1,
            KeyCode::F9 => self.kept_key = 2,
            KeyCode::KeyM => {
                self.muted = !self.muted;
                if let Some(audio) = &self.audio {
                    audio.clear();
                }
                println!("{}", if self.muted { "dejavu: sound off" } else { "dejavu: sound on" });
            }
            KeyCode::F1 => self.menu_asked = !self.menu_asked,
            KeyCode::F3 => {
                self.remastered = !self.remastered;
                println!("dejavu: {} layout (F3 for the other)", if self.remastered { "remastered" } else { "classic" });
            }
            KeyCode::F2 => {
                let next = if self.modifiers.shift_key() { self.look + self.looks.len() - 1 } else { self.look + 1 };
                self.set_look(next % self.looks.len());
            }
            KeyCode::KeyP => self.paused = !self.paused,
            _ => {}
        }
    }

    fn toggle_fullscreen(&mut self) {
        let mode = if self.fullscreen_shown != 0 { 0 } else if self.fullscreen_wanted != 0 { self.fullscreen_wanted } else { 1 };
        self.set_fullscreen(mode);
    }

    fn poll_gamepads(&mut self) {
        let Some(gilrs) = &mut self.gilrs else { return };
        while let Some(event) = gilrs.next_event() {
            if self.pad.is_none() {
                self.pad = Some(event.id);
            }
            match event.event {
                gilrs::EventType::Disconnected if Some(event.id) == self.pad => self.pad = None,
                gilrs::EventType::ButtonPressed(button, _) if self.menu_asked && Some(event.id) == self.pad => {
                    self.menu_press |= match button {
                        Button::DPadUp => ffi::PAD_UP,
                        Button::DPadDown => ffi::PAD_DOWN,
                        Button::DPadLeft => ffi::PAD_LEFT,
                        Button::DPadRight => ffi::PAD_RIGHT,
                        Button::East => ffi::PAD_A,
                        Button::South => ffi::PAD_B,
                        Button::Start => ffi::PAD_START,
                        Button::Select => ffi::PAD_SELECT,
                        _ => 0,
                    };
                }
                _ => {}
            }
        }
    }

    fn read_buttons(&self) -> u8 {
        let mut pad = 0u8;
        const BITS: [u8; ffi::KEY_COUNT] =
            [ffi::PAD_UP, ffi::PAD_DOWN, ffi::PAD_LEFT, ffi::PAD_RIGHT, ffi::PAD_A, ffi::PAD_B, ffi::PAD_START, ffi::PAD_SELECT];
        for (button, codes) in self.key_codes.iter().enumerate() {
            if codes.iter().any(|c| self.held.contains(c)) {
                pad |= BITS[button];
            }
        }
        if let (Some(gilrs), Some(id)) = (&self.gilrs, self.pad) {
            if let Some(g) = gilrs.connected_gamepad(id) {
                // By position: the NES's A is on the right and its B to the left of it.
                let map = [
                    (Button::East, ffi::PAD_A),
                    (Button::South, ffi::PAD_B),
                    (Button::Select, ffi::PAD_SELECT),
                    (Button::Start, ffi::PAD_START),
                    (Button::DPadUp, ffi::PAD_UP),
                    (Button::DPadDown, ffi::PAD_DOWN),
                    (Button::DPadLeft, ffi::PAD_LEFT),
                    (Button::DPadRight, ffi::PAD_RIGHT),
                ];
                for (button, bit) in map {
                    if g.is_pressed(button) {
                        pad |= bit;
                    }
                }
                let x = g.value(gilrs::Axis::LeftStickX);
                let y = g.value(gilrs::Axis::LeftStickY); // up is positive here, unlike SDL
                if y > STICK_DEAD_ZONE {
                    pad |= ffi::PAD_UP;
                }
                if y < -STICK_DEAD_ZONE {
                    pad |= ffi::PAD_DOWN;
                }
                if x < -STICK_DEAD_ZONE {
                    pad |= ffi::PAD_LEFT;
                }
                if x > STICK_DEAD_ZONE {
                    pad |= ffi::PAD_RIGHT;
                }
            }
        }
        pad
    }

    /// The settings panel, painted in the menu's own 5x7 capitals (src/menu.c).
    fn paint_panel(&self) -> Vec<u8> {
        let (w, h) = (PANEL_W, PANEL_H);
        let mut px = vec![0u32; (w * h) as usize];
        let (bg, edge, ink, title) = (0xFF101418u32, 0xFF90A0B0u32, 0xFFE8E8E8u32, 0xFFE8D858u32);
        let (pick, picked, note) = (0xFF2850A0u32, 0xFFFFFFFFu32, 0xFFA8A8A8u32);
        for y in 0..h {
            for x in 0..w {
                px[(y * w + x) as usize] = if x == 0 || y == 0 || x == w - 1 || y == h - 1 { edge } else { bg };
            }
        }
        let row_y = MENU_MARGIN + (2 + self.menu.row) * MENU_LINE_H - 1;
        for y in row_y..(row_y + MENU_LINE_H).min(h - 1) {
            for x in 2..w - 2 {
                px[(y * w + x) as usize] = pick;
            }
        }
        let mut text = |x: i32, y: i32, s: &str, color: u32| {
            let mut x = x;
            for ch in s.bytes() {
                let letter = ch.to_ascii_uppercase() as c_char;
                for row in 0..7 {
                    for col in 0..5 {
                        if unsafe { ffi::menu_glyph_bit(letter, col, row) } != 0 {
                            let (px_x, px_y) = (x + col, y + row);
                            if px_x >= 0 && px_x < w && px_y >= 0 && px_y < h {
                                px[(px_y * w + px_x) as usize] = color;
                            }
                        }
                    }
                }
                x += MENU_STEP;
            }
        };
        text(MENU_MARGIN, MENU_MARGIN, "SETTINGS MENU", title);
        let mut buffer = [0 as c_char; ffi::MENU_ROW_TEXT];
        for row in 0..ffi::MENU_ROWS {
            let y = MENU_MARGIN + (2 + row) * MENU_LINE_H;
            let color = if row == self.menu.row { picked } else { ink };
            let name = unsafe { CStr::from_ptr(ffi::menu_row_name(&self.menu, row)) }.to_string_lossy().into_owned();
            text(MENU_MARGIN, y, &name, color);
            unsafe { ffi::menu_row_value(&self.menu, row, buffer.as_mut_ptr(), buffer.len()) };
            let value = ffi::c_text(&buffer);
            text(w - MENU_MARGIN - value.len() as i32 * MENU_STEP, y, &value, color);
        }
        for line in 0..2 {
            unsafe { ffi::menu_hint(&self.menu, line, buffer.as_mut_ptr(), buffer.len()) };
            let hint = ffi::c_text(&buffer);
            text(MENU_MARGIN, MENU_MARGIN + (2 + ffi::MENU_ROWS + 1 + line) * MENU_LINE_H, &hint, note);
        }
        px.iter().flat_map(|&c| [(c >> 16) as u8, (c >> 8) as u8, c as u8, (c >> 24) as u8]).collect()
    }

    /// Which painting shows the room, and which door layers go on it. The scene's own painting if there
    /// is one; else the room is in a state (doors open or shut, lights on or off) that a painting of
    /// another of the room's pictures shows with door layers on top. The room's pictures are listed by
    /// state, a bit per door (gamestate::room_scenes); the base is the state with the most of the
    /// current doors already in its painting, and each remaining door needs its layer. With none of
    /// that painted, the scene itself, which has no painting, so the NES picture shows.
    fn painted_room(&self, scene: u8) -> (u8, Vec<u8>) {
        if self.art.contains_key(&scene) {
            return (scene, Vec::new());
        }
        let scenes = crate::gamestate::room_scenes(crate::gamestate::room());
        let Some(state) = scenes.iter().position(|&s| s == scene) else { return (scene, Vec::new()) };
        let mut bases: Vec<usize> = (0..scenes.len()).filter(|&b| b & !state == 0).collect();
        bases.sort_by_key(|&b| std::cmp::Reverse(b.count_ones()));
        for base in bases {
            let painted = scenes[base];
            if !self.art.contains_key(&painted) {
                continue;
            }
            let layers = self.art_layers.get(&painted);
            let doors: Option<Vec<u8>> = (0..8)
                .filter(|k| (state & !base) >> k & 1 != 0)
                .map(|k| {
                    let door = scenes[base | 1 << k];
                    layers.filter(|l| l.iter().any(|e| e.0 == crate::art::Shows::Door(door))).map(|_| door)
                })
                .collect();
            if let Some(doors) = doors {
                return (painted, doors);
            }
        }
        (scene, Vec::new())
    }

    fn draw(&mut self, with_panel: bool, screenshot: Option<&str>) {
        let room = unsafe { ffi::g_room_on_screen } != 0;
        let remaster = self.remastered && room && !with_panel;
        let mut pieces = self.pieces();
        let mut frame_width = self.frame_width;
        let mut sprites = Vec::new();
        let mut layers = Vec::new();
        let mut objects = Vec::new();
        let scene = unsafe { *ffi::g_ram_scene() };
        let mut painted = scene;
        if remaster {
            // The frame as the NES drew it, whole: the layout takes its parts from there.
            pieces = vec![VideoPiece { src_x: 0, src_y: 0, width: SCREEN_W as i32, height: SCREEN_H as i32, x: 0, y: 0 }];
            frame_width = SCREEN_W as i32;
            sprites = self.picture_sprites();
            let (w, h) = self.gpu.as_ref().map(|g| g.size()).unwrap_or((1, 1));
            let doors;
            (painted, doors) = self.painted_room(scene);
            for door in doors {
                if let Some(i) = self.art_layers.get(&painted).and_then(|l| l.iter().position(|e| e.0 == crate::art::Shows::Door(door))) {
                    layers.push((painted, i));
                }
            }
            let art = self.art.get(&painted).copied();
            self.layout = Some(ui::compute(w as f32, h as f32, art));
            self.text_open = crate::gamestate::text_window_open();
            // A painted layer (the coat) stands in for the game's own object sprite while the game draws
            // that sprite (object_sprite_list, $C5: x, y, sprite, ending $FF), and the game's pixels
            // under it are left out. The game draws its list's first object on top, so layers go down
            // last first.
            if let Some(list) = self.art_layers.get(&painted) {
                let ram = unsafe { std::slice::from_raw_parts(ffi::dv_ram(), 0x800) };
                let shown: Vec<u8> = ram[0xC5..0xC5 + 40].chunks(3).take_while(|e| e[0] != 0xFF).map(|e| e[2]).collect();
                for &sprite in shown.iter().rev() {
                    for (i, &(shows, (x0, y0, x1, y1))) in list.iter().enumerate() {
                        if shows != crate::art::Shows::Sprite(sprite) {
                            continue;
                        }
                        layers.push((painted, i));
                        // where a click on it goes: the middle of the clickable area under the sprite's
                        // first tile (its place on the list is its top left)
                        if let Some(e) = ram[0xC5..0xC5 + 40].chunks(3).take_while(|e| e[0] != 0xFF).find(|e| e[2] == sprite) {
                            // The game's own sprite goes too, wherever the painting put the object: the
                            // pixels joined to its first tile, as a painting may put it to one side.
                            hide_sprite_at(&mut sprites, e[0] as i32 - crate::layout::PICTURE.0 as i32, e[1] as i32 - crate::layout::PICTURE.1 as i32);
                            let (sx, sy) = (e[0] as i32 + 4, e[1] as i32 + 4);
                            if let Some(h) = crate::gamestate::hotspots(crate::gamestate::room())
                                .into_iter()
                                .find(|h| (h.0..h.1).contains(&sx) && (h.2..h.3).contains(&sy))
                            {
                                objects.insert(0, ui::Object { paint: (x0, y0, x1, y1), target: ((h.0 + h.1) / 2, (h.2 + h.3) / 2) });
                            }
                        }
                        for y in y0.max(0)..y1.min(112) {
                            for x in x0.max(0)..x1.min(112) {
                                sprites[((y * 112 + x) * 4 + 3) as usize] = 0;
                            }
                        }
                    }
                }
            }
        } else {
            self.layout = None;
        }
        self.objects = objects;
        let panel_pixels = if with_panel { Some(self.paint_panel()) } else { None };
        let panel = panel_pixels.as_ref().map(|pixels| Panel {
            pixels,
            width: PANEL_W as u32,
            height: PANEL_H as u32,
            x: self.frame_width - PANEL_W - 4,
            y: (SCREEN_H as i32 - PANEL_H) / 2,
        });
        self.confine_mouse();
        let layout = self.layout;
        let exits_ink = if layout.is_some() { exits_ink() } else { Vec::new() };
        let waiting = layout.is_some() && self.text_open && more_marker_shown();
        let mouse = if self.mouse_captured { self.last_cursor.map(|p| (p.x as f32, p.y as f32)) } else { None };
        // Our pointer replaces the game's hand over the room's picture: its pixels come out of the
        // sprites drawn there (it's at most 16 x 16 from the cursor's place).
        if layout.is_some() {
            let (cx, cy) = crate::gamestate::cursor();
            for y in (cy - 32 - 4).max(0)..(cy - 32 + 16).min(112) {
                for x in (cx - 16 - 4).max(0)..(cx - 16 + 16).min(112) {
                    sprites[((y * 112 + x) * 4 + 3) as usize] = 0;
                }
            }
        }
        let quads = match (&layout, &self.font) {
            (Some(l), Some(font)) => {
                let (w, h) = self.gpu.as_ref().map(|g| g.size()).unwrap_or((1, 1));
                ui::draw(
                    &ui::Frame {
                        layout: l,
                        font,
                        scene: painted,
                        painting: self.art.contains_key(&painted),
                        layers: &layers,
                        objects: &self.objects,
                        mouse,
                        waiting,
                    },
                    (w as f32, h as f32),
                )
            }
            _ => Vec::new(),
        };
        let Some(gpu) = &mut self.gpu else { return };
        let path = screenshot.map(str::to_string).or_else(|| self.pending_shot.take());
        let rm = layout.map(|_| Remaster { quads, sprites: &sprites, exits_ink: &exits_ink });
        let recording = recorder::active();
        let shot = gpu.draw(frame_width, &pieces, panel, self.viewport, path.is_some() || recording, rm.as_ref());
        if let (true, Some(shot)) = (recording, &shot) {
            recorder::frame(shot);
        }
        if let (Some(path), Some(shot)) = (path, shot) {
            write_screenshot(&shot, &path);
            if screenshot.is_none() {
                println!("dejavu: saved {path}");
            }
        }
    }

    /// What the game draws over the room's picture this frame (its objects, the cursor), as 112 x 112
    /// RGBA, transparent where the picture shows through: the frame against the same frame drawn
    /// without sprites (main.c's background layer).
    fn picture_sprites(&self) -> Vec<u8> {
        let (px, py) = (crate::layout::PICTURE.0 as usize, crate::layout::PICTURE.1 as usize);
        let full = unsafe { std::slice::from_raw_parts(ffi::dv_picture_indexed(), SCREEN_W * SCREEN_H) };
        let bg = unsafe { std::slice::from_raw_parts(ffi::dv_picture_background(), SCREEN_W * SCREEN_H) };
        let palette = unsafe { std::slice::from_raw_parts(ffi::dv_palette_rgb(), ffi::PPU_COLORS) };
        let mut out = vec![0u8; 112 * 112 * 4];
        for y in 0..112 {
            for x in 0..112 {
                let i = (py + y) * SCREEN_W + px + x;
                if full[i] != bg[i] {
                    let c = palette[(full[i] as usize) & (ffi::PPU_COLORS - 1)];
                    out[(y * 112 + x) * 4..(y * 112 + x) * 4 + 4].copy_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]);
                }
            }
        }
        out
    }
}

/// The exits map (the NES's square beside MOVE), inked for the brass plate: the panel's pale paper
/// color left out, dark pixels as pencil, colored ones (where you are) kept.
fn exits_ink() -> Vec<u8> {
    let full = unsafe { std::slice::from_raw_parts(ffi::dv_picture_indexed(), SCREEN_W * SCREEN_H) };
    let palette = unsafe { std::slice::from_raw_parts(ffi::dv_palette_rgb(), ffi::PPU_COLORS) };
    let (w, h) = (crate::gpu::EXITS_W as usize, crate::gpu::EXITS_H as usize);
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let c = palette[(full[(0xB4 + y) * SCREEN_W + 0x86 + x] as usize) & (ffi::PPU_COLORS - 1)];
            let (r, g, b) = ((c >> 16) as u8, (c >> 8) as u8, c as u8);
            let lum = (r as u32 * 3 + g as u32 * 6 + b as u32) / 10;
            let spread = r.max(g).max(b) - r.min(g).min(b);
            let px = if spread > 90 && lum < 200 {
                [r, g, b, 255]
            } else if lum < 90 {
                [40, 30, 22, 150]
            } else {
                [0, 0, 0, 0]
            };
            out[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&px);
        }
    }
    out
}

/// The game shows its "more to read" bullet, a sprite in the text window's area, while it waits for a
/// press at the end of a page.
pub fn more_marker() -> bool {
    more_marker_shown()
}

fn more_marker_shown() -> bool {
    let full = unsafe { std::slice::from_raw_parts(ffi::dv_picture_indexed(), SCREEN_W * SCREEN_H) };
    let bg = unsafe { std::slice::from_raw_parts(ffi::dv_picture_background(), SCREEN_W * SCREEN_H) };
    (152 * SCREEN_W..SCREEN_H * SCREEN_W).any(|i| full[i] != bg[i])
}

/// Clears, in the 112 x 112 RGBA of the picture's sprites, the sprite whose first tile is at (x, y): every
/// drawn pixel joined to that tile, up to 48 pixels from it (a metasprite is at most a few tiles).
fn hide_sprite_at(sprites: &mut [u8], x: i32, y: i32) {
    let drawn = |s: &[u8], px: i32, py: i32| (0..112).contains(&px) && (0..112).contains(&py) && s[((py * 112 + px) * 4 + 3) as usize] != 0;
    let mut todo: Vec<(i32, i32)> = (y..y + 8).flat_map(|py| (x..x + 8).map(move |px| (px, py))).collect();
    while let Some((px, py)) = todo.pop() {
        if (px - x).abs() > 48 || (py - y).abs() > 48 || !drawn(sprites, px, py) {
            continue;
        }
        sprites[((py * 112 + px) * 4 + 3) as usize] = 0;
        todo.extend([(px + 1, py), (px - 1, py), (px, py + 1), (px, py - 1)]);
    }
}

/// DV_FAST=1: for taking screenshots of a recorded movie (--movie, --frames, --screenshot), as fast as
/// the machine goes, without pacing to 60 frames a second and without taking focus from other windows.
/// Never for play.
fn fast_capture() -> bool {
    std::env::var_os("DV_FAST").is_some_and(|v| v == "1")
}

/// F12's picture: what the window shows of the game, filter and all, as a BMP and a PNG beside it.
fn write_screenshot(shot: &Shot, path: &str) {
    let (w, h) = (shot.width as usize, shot.height as usize);
    if path.ends_with(".png") {
        if let Ok(png) = CString::new(path) {
            unsafe { ffi::png_write_rgb(png.as_ptr(), shot.rgb.as_ptr(), w as c_int, h as c_int, (w * 3) as c_int) };
        }
        return;
    }
    let _ = write_bmp(path, &shot.rgb, w, h);
    if let Some(stem) = path.strip_suffix(".bmp") {
        if let Ok(png) = CString::new(format!("{stem}.png")) {
            unsafe { ffi::png_write_rgb(png.as_ptr(), shot.rgb.as_ptr(), w as c_int, h as c_int, (w * 3) as c_int) };
        }
    }
}

fn write_bmp(path: &str, rgb: &[u8], w: usize, h: usize) -> std::io::Result<()> {
    let row = (w * 3).div_ceil(4) * 4;
    let size = 54 + row * h;
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(size as u32).to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    for y in (0..h).rev() {
        for x in 0..w {
            let p = &rgb[(y * w + x) * 3..];
            out.extend_from_slice(&[p[2], p[1], p[0]]);
        }
        out.resize(out.len() + row - w * 3, 0);
    }
    std::fs::write(path, out)
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let Some(size) = self.want_size else { return };
        let mut attributes = Window::default_attributes().with_title("Deja Vu").with_inner_size(size).with_resizable(true);
        if fast_capture() {
            // a capture or a scripted run is headless: the window is never shown and never takes the
            // keyboard from whoever is working (it's still drawn into, for screenshots)
            attributes = attributes.with_active(false).with_visible(false);
        }
        if self.want_fullscreen {
            attributes = attributes.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        match event_loop.create_window(attributes) {
            Ok(window) => self.window = Some(Arc::new(window)),
            Err(e) => eprintln!("dejavu: can't open a window: {e}"),
        }
    }

    fn window_event(&mut self, _event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.running = false,
            WindowEvent::Resized(size) => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(size.width, size.height);
                }
                self.set_frame();
            }
            WindowEvent::ScaleFactorChanged { .. } => self.set_frame(),
            WindowEvent::Focused(focused) => {
                self.focused = focused;
                if !focused {
                    self.held.clear(); // a key let go elsewhere isn't held here
                }
                self.confine_mouse();
            }
            WindowEvent::Moved(_) => self.confine_mouse(),
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    if event.state == ElementState::Pressed {
                        self.held.insert(code);
                        self.key_down(code, event.repeat);
                    } else {
                        self.held.remove(&code);
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if std::env::var_os("DV_DEBUG_MOUSE").is_some() {
                    eprintln!("mouse: {position:?} captured={} frame={:?} vp={:?}", self.mouse_captured, self.to_frame(position), self.viewport);
                }
                if self.mouse_captured {
                    let place = self.pointer_place(position);
                    if std::env::var_os("DV_DEBUG_MOUSE").is_some() {
                        eprintln!("  -> game {place:?} layout={}", self.layout.is_some());
                    }
                    if let Some((x, y)) = place {
                        unsafe { ffi::pointer_move(x, y) };
                    }
                }
                self.last_cursor = Some(position);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if std::env::var_os("DV_DEBUG_MOUSE").is_some() {
                    eprintln!("click: {button:?} {state:?} captured={} pointer_on={}", self.mouse_captured, unsafe { ffi::g_pointer_on });
                }
                let down = state == ElementState::Pressed;
                let pointer_on = unsafe { ffi::g_pointer_on } != 0;
                if pointer_on && !self.mouse_captured && down {
                    self.set_mouse_captured(true);
                } else if self.mouse_captured {
                    match button {
                        MouseButton::Left => {
                            if down {
                                if let Some(position) = self.last_cursor {
                                    if let Some((x, y)) = self.pointer_place(position) {
                                        unsafe { ffi::pointer_move(x, y) };
                                    }
                                }
                            }
                            unsafe { ffi::pointer_button(0, down as c_int) };
                        }
                        MouseButton::Right => unsafe { ffi::pointer_button(1, down as c_int) },
                        _ => {}
                    }
                }
            }
            WindowEvent::Touch(touch) => {
                let Some((x, y)) = self.pointer_place(touch.location) else { return };
                let id = touch.id as i64;
                unsafe {
                    match touch.phase {
                        TouchPhase::Started => ffi::pointer_finger_down(id, x, y),
                        TouchPhase::Moved => ffi::pointer_finger_move(id, x, y),
                        TouchPhase::Ended | TouchPhase::Cancelled => ffi::pointer_finger_up(id, x, y),
                    }
                }
            }
            _ => {}
        }
    }
}

impl Platform {
    fn pump(&mut self) {
        if let PumpStatus::Exit(_) = self.event_loop.pump_app_events(Some(Duration::ZERO), &mut self.app) {
            self.app.running = false;
        }
        self.app.poll_gamepads();
    }

    /// While paused: the same picture goes on being drawn, buttons are not read, the game does not step,
    /// and the queued sound is dropped so that what you hear after P picks up from now.
    fn hold_paused(&mut self) {
        if let Some(audio) = &self.app.audio {
            audio.hold(true);
        }
        while self.app.paused && self.app.running {
            std::thread::sleep(Duration::from_millis(10));
            self.pump();
            self.app.draw(false, None);
        }
    }

    /// While the menu is open: the game stands still, but the sound goes on playing.
    fn hold_menu(&mut self) {
        let app = &mut self.app;
        let mut now: DvConfig = unsafe { std::mem::zeroed() };
        unsafe { ffi::config_defaults(&mut now) };
        now.volume = app.volume;
        now.ratio_w = app.ratio_w;
        now.ratio_h = app.ratio_h;
        now.integer_scale = app.integer_scale as c_int;
        now.fullscreen = app.fullscreen_shown;
        now.swap_ab = app.menu_swap_ab;
        now.mouse_and_touch = app.menu_mouse;
        unsafe { ffi::menu_open(&mut app.menu, &now) };
        app.menu_press = 0;
        while self.app.menu_asked && self.app.running && self.app.menu.closed == 0 {
            std::thread::sleep(Duration::from_millis(16));
            self.pump();
            let app = &mut self.app;
            let fresh = std::mem::take(&mut app.menu_press);
            unsafe {
                if fresh & ffi::PAD_UP != 0 {
                    ffi::menu_move(&mut app.menu, 1);
                }
                if fresh & ffi::PAD_DOWN != 0 {
                    ffi::menu_move(&mut app.menu, 0);
                }
                if fresh & ffi::PAD_LEFT != 0 {
                    ffi::menu_turn(&mut app.menu, 1);
                }
                if fresh & ffi::PAD_RIGHT != 0 {
                    ffi::menu_turn(&mut app.menu, 0);
                }
                if fresh & (ffi::PAD_A | ffi::PAD_START) != 0 {
                    ffi::menu_pick(&mut app.menu);
                }
            }
            if fresh & (ffi::PAD_B | ffi::PAD_SELECT) != 0 {
                app.menu.closed = 1; // B is the game's own way out of everything
            }
            app.volume = app.menu.volume;
            if app.menu.ratio_w != app.ratio_w || app.menu.ratio_h != app.ratio_h {
                app.ratio_w = app.menu.ratio_w;
                app.ratio_h = app.menu.ratio_h;
                app.set_frame();
            }
            if (app.menu.integer_scale != 0) != app.integer_scale {
                app.integer_scale = app.menu.integer_scale != 0;
                app.set_frame();
            }
            if (app.menu.fullscreen != 0) != (app.fullscreen_shown != 0) {
                app.set_fullscreen(if app.menu.fullscreen != 0 { 1 } else { 0 });
            }
            app.draw(true, None);
        }
        let app = &mut self.app;
        app.menu_asked = false;
        app.menu_shown = true;
        app.menu_swap_ab = app.menu.swap_ab;
        app.menu_mouse = app.menu.mouse_and_touch;
        if app.menu.mouse_and_touch == 0 && app.mouse_captured {
            app.set_mouse_captured(false);
        }
    }

    /// To the frame's time: most of the way asleep, the rest watching the clock. The sound card's
    /// clock and this one drift apart, so the frame time leans by up to 1% to keep the queue level.
    fn pace(&mut self) {
        if fast_capture() {
            return;
        }
        let mut frame_time = 1.0 / FRAMES_PER_SECOND;
        if let Some(audio) = &self.app.audio {
            if audio.started() {
                let target = audio.rate() as f64 / FRAMES_PER_SECOND * audio::TARGET_FRAMES as f64;
                let error = (audio.waiting() as f64 - target) / target;
                frame_time *= 1.0 + error.clamp(-1.0, 1.0) * 0.01;
            }
        }
        self.next_frame += Duration::from_secs_f64(frame_time);
        let now = Instant::now();
        if now > self.next_frame + Duration::from_millis(250) {
            self.next_frame = now; // far behind (the window was being dragged, say): don't rush
        }
        loop {
            let now = Instant::now();
            if now >= self.next_frame {
                break;
            }
            let left = self.next_frame - now;
            if left > Duration::from_millis(2) {
                std::thread::sleep(left - Duration::from_millis(2));
            } else {
                std::hint::spin_loop();
            }
        }
    }
}

// --- src/platform.h -------------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn platform_shot_folder(dir: *const c_char) {
    let dir = unsafe { CStr::from_ptr(dir) }.to_string_lossy().into_owned();
    let folder = format!("{dir}screenshots");
    if with(|p| p.app.shot_dir = folder.clone()).is_none() {
        SHOT_DIR.with(|s| *s.borrow_mut() = folder);
    }
}

#[no_mangle]
pub extern "C" fn platform_open(scale: c_int, settings: *const DvConfig) -> c_int {
    let settings = unsafe { &*settings };
    let mut key_codes = vec![Vec::new(); ffi::KEY_COUNT];
    for (button, codes) in key_codes.iter_mut().enumerate() {
        let names = ffi::c_text(&settings.keys[button]);
        for name in names.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            match key_from_name(name) {
                Some(code) if codes.len() < 4 => codes.push(code),
                Some(_) => {
                    eprintln!("dejavu: only 4 keys can answer to one button: the rest are left out");
                    break;
                }
                None => eprintln!("dejavu: \"{name}\" isn't a key's name, so nothing answers to it"),
            }
        }
    }
    let event_loop = match EventLoop::new() {
        Ok(l) => l,
        Err(e) => {
            eprintln!("dejavu: can't start the window system: {e}");
            return -1;
        }
    };
    let width = unsafe { ffi::video_frame_width(settings.ratio_w, settings.ratio_h, 256 * scale, 240 * scale) };
    let app = App {
        want_size: Some(
            // DV_SIZE=WxH sets the window's size for a headless run (a recording at 1920x1080)
            std::env::var("DV_SIZE")
                .ok()
                .filter(|_| fast_capture())
                .and_then(|s| s.split_once('x').and_then(|(w, h)| Some(PhysicalSize::new(w.parse().ok()?, h.parse().ok()?))))
                .unwrap_or(PhysicalSize::new((width * scale) as u32, (SCREEN_H as c_int * scale) as u32)),
        ),
        want_fullscreen: settings.fullscreen != 0,
        window: None,
        gpu: None,
        running: true,
        frame_width: SCREEN_W as i32,
        ratio_w: settings.ratio_w,
        ratio_h: settings.ratio_h,
        integer_scale: settings.integer_scale != 0,
        fullscreen_wanted: settings.fullscreen,
        fullscreen_shown: settings.fullscreen,
        viewport: Viewport { x: 0.0, y: 0.0, scale: 1.0 },
        key_codes,
        held: HashSet::new(),
        modifiers: ModifiersState::empty(),
        gilrs: Gilrs::new().ok(),
        pad: None,
        volume: settings.volume,
        muted: false,
        paused: false,
        audio: None,
        menu: Menu::default(),
        menu_asked: false,
        menu_press: 0,
        menu_shown: false,
        menu_swap_ab: settings.swap_ab,
        menu_mouse: settings.mouse_and_touch,
        kept_key: 0,
        shot_dir: SHOT_DIR.with(|s| s.borrow().clone()),
        shot_dir_tried: false,
        shot_count: 0,
        pending_shot: None,
        mouse_captured: false,
        last_cursor: None,
        focused: true,
        confined: None,
        looks: looks::list(),
        look: 0,
        remastered: !looks::setting("Layout").is_some_and(|l| l.eq_ignore_ascii_case("classic")),
        art: Default::default(),
        art_layers: Default::default(),
        layout: None,
        font: None,
        text_open: false,
        objects: Vec::new(),
    };
    let mut platform = Platform { event_loop, app, next_frame: Instant::now() };
    for _ in 0..100 {
        platform.pump();
        if platform.app.window.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let Some(window) = platform.app.window.clone() else {
        eprintln!("dejavu: the window never opened");
        return -1;
    };
    match Gpu::new(window) {
        Ok(gpu) => platform.app.gpu = Some(gpu),
        Err(e) => {
            eprintln!("dejavu: can't draw in the window: {e}");
            return -1;
        }
    }
    platform.app.set_frame();
    if let Some(dir) = crate::art::folder(looks::setting("Art")) {
        let (scenes, layers) = crate::art::load(&dir);
        let app = &mut platform.app;
        for (scene, painting) in &scenes {
            if let Some(gpu) = &mut app.gpu {
                gpu.add_painting(*scene, &painting.image);
            }
            app.art.insert(*scene, (painting.image.width as f32, painting.image.height as f32, painting.square));
        }
        for (scene, list) in &layers {
            for layer in list {
                let shows = layer.shows;
                let layer = &layer.painting;
                // Where the layer's paint is, on the 112 x 112 picture: through its scene's square.
                let Some(&(_, _, sq)) = app.art.get(scene) else { continue };
                let img = &layer.image;
                let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
                for y in 0..img.height {
                    for x in 0..img.width {
                        if img.rgba[((y * img.width + x) * 4 + 3) as usize] > 64 {
                            x0 = x0.min(x);
                            y0 = y0.min(y);
                            x1 = x1.max(x + 1);
                            y1 = y1.max(y + 1);
                        }
                    }
                }
                if x1 == 0 {
                    continue;
                }
                let to = |v: u32, o: f32| ((v as f32 - o) / sq.size * 112.0) as i32;
                if let Some(gpu) = &mut app.gpu {
                    gpu.add_layer(*scene, img);
                }
                app.art_layers.entry(*scene).or_default().push((shows, (to(x0, sq.x), to(y0, sq.y), to(x1, sq.x), to(y1, sq.y))));
            }
        }
    }
    if let Some(dir) = crate::art::folder(looks::setting("Art")) {
        let ui_dir = dir.parent().map(|p| p.join("ui")).unwrap_or_default();
        let app = &mut platform.app;
        for (which, file) in ui::UI_FILES {
            match crate::art::decode_png(&ui_dir.join(file)) {
                Ok(image) => {
                    if let Some(gpu) = &mut app.gpu {
                        gpu.add_ui(which, &image);
                    }
                }
                Err(e) => eprintln!("dejavu: art/ui/{file}: {e}"),
            }
        }
    }
    match crate::font::Font::load(include_bytes!("../fonts/CourierPrime-Regular.ttf")) {
        Ok(font) => {
            if let Some(gpu) = &mut platform.app.gpu {
                gpu.set_atlas(&font.atlas);
            }
            platform.app.font = Some(font);
        }
        Err(e) => eprintln!("dejavu: the interface's font: {e}"),
    }
    unsafe { ffi::g_want_background_layer = 1 };
    let wanted = looks::wanted();
    let index = platform.app.looks.iter().position(|l| l.matches(&wanted)).unwrap_or_else(|| {
        eprintln!("dejavu: [Remaster] Shader = {wanted} isn't a filter or a preset I can find; sharp it is");
        1
    });
    platform.app.set_look(index);
    platform.next_frame = Instant::now();
    PLATFORM.with(|p| *p.borrow_mut() = Some(platform));
    0
}

#[no_mangle]
pub extern "C" fn platform_open_audio(sample_rate: u32) {
    if fast_capture() {
        return; // a capture or a scripted run is silent: no sound device is opened at all
    }
    with(|p| match Audio::open(sample_rate) {
        Ok(audio) => p.app.audio = Some(audio),
        Err(e) => eprintln!("dejavu: no sound: {e}"),
    });
}

#[no_mangle]
pub extern "C" fn platform_queue_audio(samples: *const i16, count: usize) {
    let samples = unsafe { std::slice::from_raw_parts(samples, count) };
    with(|p| {
        if let (Some(audio), false) = (&p.app.audio, p.app.muted) {
            audio.push(samples, p.app.volume);
        }
    });
}

#[no_mangle]
pub extern "C" fn platform_drop_audio() {
    with(|p| {
        if let Some(audio) = &p.app.audio {
            audio.clear();
        }
    });
}

#[no_mangle]
pub extern "C" fn platform_frame(_rgb: *const u32, pad: *mut u8, screenshot: *const c_char) -> c_int {
    // _rgb is the same frame as dv_picture_indexed() through the palette: the GPU makes its own.
    let screenshot = (!screenshot.is_null())
        .then(|| unsafe { CStr::from_ptr(screenshot) }.to_string_lossy().into_owned())
        .or_else(crate::tour::frame);
    if screenshot.is_some() {
        crate::tour::finish();
    }
    with(|p| {
        p.pump();
        let buttons = p.app.read_buttons();
        let in_room = unsafe { ffi::g_room_on_screen } != 0;
        let text_open = in_room && crate::gamestate::text_window_open();
        let waiting = text_open && more_marker_shown();
        if crate::control::QUIT.load(std::sync::atomic::Ordering::Relaxed) {
            p.app.running = false;
        }
        // a scripted run can switch the layout and the look, as F3 and F2 do
        if crate::control::TOGGLE_LAYOUT.swap(false, std::sync::atomic::Ordering::Relaxed) {
            p.app.remastered = !p.app.remastered;
        }
        let look = crate::control::SET_LOOK.swap(-1, std::sync::atomic::Ordering::Relaxed);
        if look >= 0 && !p.app.looks.is_empty() {
            p.app.set_look(look as usize % p.app.looks.len());
        }
        let mut control_shot = None;
        unsafe {
            *pad = match crate::control::frame(text_open, waiting) {
                Some((b, shot)) => {
                    control_shot = shot;
                    b
                }
                None => buttons,
            }
        };
        p.app.draw(false, screenshot.as_deref().or(control_shot.as_deref()));
        if p.app.paused {
            p.hold_paused();
        }
        if p.app.menu_asked {
            p.hold_menu();
        }
        p.pace();
        p.app.running as c_int
    })
    .unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn platform_capture_mouse() {
    with(|p| p.app.set_mouse_captured(true));
}

#[no_mangle]
pub extern "C" fn platform_state_key() -> c_int {
    with(|p| std::mem::take(&mut p.app.kept_key)).unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn platform_menu() -> *const Menu {
    // The Menu lives inside the thread-local platform, which isn't dropped until platform_close.
    with(|p| if p.app.menu_shown { &p.app.menu as *const Menu } else { std::ptr::null() }).unwrap_or(std::ptr::null())
}

#[no_mangle]
pub extern "C" fn platform_close() {
    recorder::finish();
    with(|p| {
        p.app.mouse_captured = false;
        p.app.confine_mouse(); // the clip is the whole system's: give it back before going
    });
    PLATFORM.with(|p| p.borrow_mut().take());
}

#[no_mangle]
pub extern "C" fn platform_show_error(message: *const c_char) {
    let text = unsafe { CStr::from_ptr(message) }.to_string_lossy().into_owned();
    if fast_capture() {
        eprintln!("dejavu: {text}"); // a headless run never puts a box on anyone's screen
        return;
    }
    #[cfg(all(windows, not(debug_assertions)))]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        MessageBoxW(std::ptr::null_mut(), wide(&text).as_ptr(), wide("Deja Vu").as_ptr(), MB_ICONERROR);
    }
    let _ = text;
}
