//! What this program uses of the game's C (../src), as its headers declare it.
#![allow(dead_code)]
use std::os::raw::{c_char, c_int, c_longlong};

pub const SCREEN_W: usize = 256;
pub const SCREEN_H: usize = 240;
pub const PPU_COLORS: usize = 512;

pub const KEY_COUNT: usize = 8; // kDvKeyCount: up, down, left, right, A, B, Start, Select
pub const KEY_NAMES_SIZE: usize = 96;

pub const RATIO_STOCK: c_int = 0;
pub const MAX_LAYOUT_PIECES: usize = 3;
pub const MENU_ROWS: c_int = 7;
pub const MENU_ROW_TEXT: usize = 24;

pub const PAD_A: u8 = 0x01;
pub const PAD_B: u8 = 0x02;
pub const PAD_SELECT: u8 = 0x04;
pub const PAD_START: u8 = 0x08;
pub const PAD_UP: u8 = 0x10;
pub const PAD_DOWN: u8 = 0x20;
pub const PAD_LEFT: u8 = 0x40;
pub const PAD_RIGHT: u8 = 0x80;

/// config.h's DvConfig.
#[repr(C)]
#[derive(Clone)]
pub struct DvConfig {
    pub fix_bugs: c_int,
    pub fix_text: c_int,
    pub mouse_and_touch: c_int,
    pub ratio_w: c_int,
    pub ratio_h: c_int,
    pub fullscreen: c_int,
    pub integer_scale: c_int,
    pub volume: c_int,
    pub swap_ab: c_int,
    pub keys: [[c_char; KEY_NAMES_SIZE]; KEY_COUNT],
}

/// menu.h's Menu.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Menu {
    pub row: c_int,
    pub closed: c_int,
    pub volume: c_int,
    pub ratio_w: c_int,
    pub ratio_h: c_int,
    pub integer_scale: c_int,
    pub fullscreen: c_int,
    pub swap_ab: c_int,
    pub mouse_and_touch: c_int,
    pub changed: c_int,
}

/// video_geometry.h's VideoPiece.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct VideoPiece {
    pub src_x: c_int,
    pub src_y: c_int,
    pub width: c_int,
    pub height: c_int,
    pub x: c_int,
    pub y: c_int,
}

extern "C" {
    pub fn dv_main(argc: c_int, argv: *mut *mut c_char) -> c_int;
    pub fn dv_picture_indexed() -> *const u16;
    pub fn dv_palette_rgb() -> *const u32;
    pub fn dv_picture_background() -> *const u16;
    pub fn dv_ram() -> *const u8;
    pub fn dv_prg() -> *const u8;
    pub fn dv_ciram() -> *const u8;
    pub static mut g_want_background_layer: c_int;
    pub static mut g_room_on_screen: c_int;

    pub static mut g_pointer_on: c_int;
    pub static mut g_warp_room: c_int; // src/game.c: a room for the input loop to go to, for tests

    pub fn pointer_move(x: c_int, y: c_int);
    pub fn pointer_button(right: c_int, down: c_int);
    pub fn pointer_finger_down(id: c_longlong, x: c_int, y: c_int);
    pub fn pointer_finger_move(id: c_longlong, x: c_int, y: c_int);
    pub fn pointer_finger_up(id: c_longlong, x: c_int, y: c_int);

    pub fn video_frame_width(ratio_w: c_int, ratio_h: c_int, window_w: c_int, window_h: c_int) -> c_int;
    pub fn video_pieces(frame_width: c_int, pieces: *mut VideoPiece, max: c_int) -> c_int;
    pub fn video_pointer_x(x: c_int, y: c_int, frame_width: c_int) -> c_int;

    pub fn config_defaults(config: *mut DvConfig);

    pub fn menu_open(menu: *mut Menu, settings: *const DvConfig);
    pub fn menu_move(menu: *mut Menu, up: c_int);
    pub fn menu_turn(menu: *mut Menu, back: c_int);
    pub fn menu_pick(menu: *mut Menu);
    pub fn menu_row_name(menu: *const Menu, row: c_int) -> *const c_char;
    pub fn menu_row_value(menu: *const Menu, row: c_int, text: *mut c_char, size: usize);
    pub fn menu_hint(menu: *const Menu, line: c_int, text: *mut c_char, size: usize);
    pub fn menu_glyph_bit(c: c_char, col: c_int, row: c_int) -> c_int;

    pub fn save_file_make_dir(path: *const c_char) -> c_int;
    pub fn png_write_rgb(path: *const c_char, pixels: *const u8, width: c_int, height: c_int, stride: c_int) -> c_int;
}

/// The scene picture number the game is showing ($0515, src/variables.h).
pub unsafe fn g_ram_scene() -> *const u8 {
    unsafe { dv_ram().add(0x515) }
}

/// A C string the game wrote into a buffer, as Rust text.
pub fn c_text(buffer: &[c_char]) -> String {
    let bytes: Vec<u8> = buffer.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}
