//! What the remastered interface reads from the game each frame: the words it has put on screen, the
//! verb chosen, the room's clickable areas. Everything here is read-only. The game still decides what
//! to say, when, and what a click does; the interface only shows it differently.
//! Names and addresses are src/variables.h's and docs/text.md's.
use crate::ffi;

const PRG_SIZE: usize = 128 * 1024;
const BANK: usize = 0x4000;

fn ram() -> &'static [u8] {
    unsafe { std::slice::from_raw_parts(ffi::dv_ram(), 0x800) }
}

fn prg() -> &'static [u8] {
    unsafe { std::slice::from_raw_parts(ffi::dv_prg(), PRG_SIZE) }
}

fn ciram() -> &'static [u8] {
    unsafe { std::slice::from_raw_parts(ffi::dv_ciram(), 0x800) }
}

/// A byte of bank `bank` at CPU address `addr` ($8000-$BFFF).
fn rom(bank: usize, addr: u16) -> u8 {
    prg()[bank * BANK + (addr as usize - 0x8000)]
}

/// The character a font tile shows (docs/text.md, "Font tiles"), or None for a tile that isn't one
/// (the window's frame, the little checkboxes, blank).
pub fn font_char(tile: u8) -> Option<char> {
    Some(match tile {
        0xB1..=0xCA => (b'A' + (tile - 0xB1)) as char,
        0x80..=0x89 => (b'0' + (tile - 0x80)) as char,
        0x7E | 0xB0 => ' ',
        0x8A => '!',
        0x8B => '?',
        0xA1 => '.',
        0xA4 => '-',
        0xA5 => '*',
        0xCB => '=',
        0xCC => '$',
        0xCD => '\'',
        0xCE => '&',
        0xD5 => '"',
        0xD6 => ':',
        0xD7 => ';',
        0xD8 => ',',
        0xD9 => '(',
        0xDA => ')',
        _ => return None,
    })
}

fn decode(tiles: &[u8]) -> String {
    let s: String = tiles.iter().map(|&t| font_char(t).unwrap_or(' ')).collect();
    s.trim_end().to_string()
}

/// The text window is showing (bit 0 of split_nametable, $2B: the lower part of the screen is the
/// second nametable, where the window is).
pub fn text_window_open() -> bool {
    ram()[0x2B] & 1 != 0
}

/// The window's four lines, as the game has typed them so far: text_window ($0628) keeps 8 rows of 26
/// tiles, a blank row above each line, so the lines are rows 1, 3, 5 and 7.
pub fn text_lines() -> [String; 4] {
    let window = &ram()[0x628..0x628 + 208];
    std::array::from_fn(|i| decode(&window[(i * 2 + 1) * 26..(i * 2 + 2) * 26]))
}

/// The right-hand page as the game has drawn it in the first nametable: its heading and seven entries,
/// read off the screen (x $90-$EF; the heading in y $10-$1F, the entries 16 pixels each from $20). Each
/// band is two tile rows; the words are on whichever of them has letters.
pub fn ledger() -> (String, [String; 7]) {
    let nt = &ciram()[..0x400];
    let band = |top_row: usize| -> String {
        let mut best = String::new();
        for row in [top_row, top_row + 1] {
            let line = decode(&nt[row * 32 + 18..row * 32 + 30]);
            if line.trim().len() > best.trim().len() {
                best = line;
            }
        }
        best.trim().to_string()
    };
    (band(2), std::array::from_fn(|i| band(4 + i * 2)))
}

pub fn room() -> u8 {
    ram()[0x514]
}

/// The room's pictures by state: a bit per door flag in the first entries of its list (room_view.c,
/// pick_room_variant): the scene for each combination, from 6:939B, with 6:9522 giving twice the
/// number of doors. One picture for a room without any.
pub fn room_scenes(room: u8) -> Vec<u8> {
    if room as usize >= 78 {
        return Vec::new();
    }
    let doors = (rom(6, 0x9522 + room as u16) / 2).min(4) as u16;
    let at = 0x939B + room as u16 * 2;
    let list = rom(6, at) as u16 | (rom(6, at + 1) as u16) << 8;
    if !(0x8000..0xBFF0).contains(&list) {
        return Vec::new();
    }
    (0..1u16 << doors).map(|v| rom(6, list + v)).collect()
}

/// The command chosen (command, $AC: 0 EXAM. ... $0A MOVE), the area the cursor is in (low nibble of
/// cursor_mode, $C2: 0 the picture, 1 the commands, 2 the goods) and the command it sits on ($C3).
pub fn command() -> u8 {
    ram()[0xAC]
}

pub fn cursor_area() -> u8 {
    ram()[0xC2] & 0x0F
}

pub fn command_cursor() -> u8 {
    ram()[0xC3]
}

/// The game's own cursor, in NES screen pixels ($A5, $A6).
pub fn cursor() -> (i32, i32) {
    (ram()[0xA5] as i32, ram()[0xA6] as i32)
}

/// The room's clickable areas, in NES screen pixels, half-open: x1, x2, y1, y2 (docs/rooms.md:
/// bank 2 at $9C00, a pointer per room to 6-byte records, $FF after the last).
pub fn hotspots(room: u8) -> Vec<(i32, i32, i32, i32)> {
    let at = 0x9C00u16 + room as u16 * 2;
    if room as usize >= 78 {
        return Vec::new();
    }
    let mut p = rom(2, at) as u16 | (rom(2, at + 1) as u16) << 8;
    let mut out = Vec::new();
    while (0x8000..0xBFFA).contains(&p) && rom(2, p) != 0xFF && out.len() < 32 {
        let b = |i: u16| rom(2, p + i) as i32;
        out.push((b(0), b(1), b(2), b(3)));
        p += 6;
    }
    out
}

/// The NES's rectangles for the 14 parts of the command panel (6:8E2D, x1 x2 y1 y2), in the game's
/// order: EXAM., SPEAK, HIT, OPEN, CLOSE, TAKE, LEAVE, USE, SELF, SAVE, MOVE, NOTE back, NOTE on,
/// and the exits map.
pub fn command_rects() -> [(i32, i32, i32, i32); 14] {
    std::array::from_fn(|i| {
        let b = |k: usize| rom(6, 0x8E2D + (i * 4 + k) as u16) as i32;
        (b(0), b(1), b(2), b(3))
    })
}

/// The seven entries' rectangles on the right page (6:8EC4).
pub fn entry_rects() -> [(i32, i32, i32, i32); 7] {
    std::array::from_fn(|i| {
        let b = |k: usize| rom(6, 0x8EC4 + (i * 4 + k) as u16) as i32;
        (b(0), b(1), b(2), b(3))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_font_reads_words() {
        let goods = [0xB7u8, 0xBF, 0xBF, 0xB4, 0xC3];
        assert_eq!(decode(&goods), "GOODS");
        assert_eq!(decode(&[0xB7, 0xC5, 0xBE, 0x81, 0x7E, 0x7E]), "GUN1");
        assert_eq!(font_char(0xA1), Some('.'));
    }
}
