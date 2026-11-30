//! `dejavu-remaster --export-scenes DIR --rom ROM --movie FILE.inp [--frames N]`: every scene picture
//! as the game draws it, for remastered art to be painted from (c/scene_export.c renders them).
//! Writes, for each scene NN (hex): scene_NN.png (112 x 112, the NES's own pixels) and
//! scene_NN_x8.png (896 x 896, nearest-neighbor, the size an image model wants as a reference),
//! guide_NN.png (1536 x 1024, the picture in the middle square of a 3:2 canvas, to be painted
//! out to the sides), plus scenes.json (each scene's tile numbers, for tools that compare pictures).
//! Then each object the game draws as a sprite over a room (the coat), on that room's picture:
//! object_SS_x8.png (SS the sprite, hex), and objects.txt saying which room, scene and where.
use std::ffi::CString;
use std::os::raw::c_int;
use std::path::PathBuf;

use crate::ffi;

extern "C" {
    fn dv_export_begin(prg: *const u8, chr: *const u8, pads: *const u8, count: std::os::raw::c_long) -> c_int;
    fn dv_export_current(rgb: *mut u8, sprites: c_int);
    fn dv_export_scene(which: c_int, rgb: *mut u8, tiles: *mut u8) -> c_int;
    fn dv_export_object(which: c_int, x: c_int, y: c_int, sprite: c_int, rgb: *mut u8) -> c_int;
}

const SIZE: usize = 112;
const SCENES: usize = 156;
const PRG_SIZE: usize = 128 * 1024;

fn write_png(path: &PathBuf, rgb: &[u8], w: usize, h: usize) {
    let c = CString::new(path.to_string_lossy().into_owned()).unwrap();
    unsafe { ffi::png_write_rgb(c.as_ptr(), rgb.as_ptr(), w as c_int, h as c_int, (w * 3) as c_int) };
}

fn upscale(rgb: &[u8], k: usize) -> Vec<u8> {
    let w = SIZE * k;
    let mut out = vec![0u8; w * w * 3];
    for y in 0..w {
        for x in 0..w {
            let from = ((y / k) * SIZE + x / k) * 3;
            out[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(&rgb[from..from + 3]);
        }
    }
    out
}

// The canvas a remastered painting is made on: 3:2 (what ChatGPT's image model makes, 1536 x 1024),
// with the original picture filling the middle square, 1024 x 1024 from x = 256, and flat grey to
// either side for the model to paint the rest of the room into. The square is where the game's
// clickable areas are measured, so it stays where it is.
const GUIDE_W: usize = 1536;
const GUIDE_H: usize = 1024;
pub const GUIDE_SQUARE_X: usize = (GUIDE_W - GUIDE_H) / 2;

fn guide(rgb: &[u8]) -> Vec<u8> {
    let mut out = vec![128u8; GUIDE_W * GUIDE_H * 3];
    for y in 0..GUIDE_H {
        for x in 0..GUIDE_H {
            let from = ((y * SIZE / GUIDE_H) * SIZE + x * SIZE / GUIDE_H) * 3;
            let to = (y * GUIDE_W + GUIDE_SQUARE_X + x) * 3;
            out[to..to + 3].copy_from_slice(&rgb[from..from + 3]);
        }
    }
    out
}

fn movie(path: &str) -> Vec<u8> {
    const ORDER: &[u8] = b"UDLRTSBA";
    const BITS: [u8; 8] = [0x10, 0x20, 0x40, 0x80, 0x08, 0x04, 0x02, 0x01];
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("can't read {path}: {e}"));
    text.lines()
        .map(|line| line.bytes().take(8).enumerate().filter(|&(i, b)| b == ORDER[i]).fold(0u8, |p, (i, _)| p | BITS[i]))
        .collect()
}

pub fn run(args: &[String]) -> i32 {
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let (Some(dir), Some(rom), Some(movie_path)) = (arg("--export-scenes"), arg("--rom"), arg("--movie")) else {
        eprintln!("usage: dejavu-remaster --export-scenes DIR --rom ROM --movie FILE.inp [--frames N]");
        return 2;
    };
    let rom = std::fs::read(&rom).expect("the ROM");
    let (prg, chr) = (&rom[16..16 + PRG_SIZE], &rom[16 + PRG_SIZE..]);
    let pads = movie(&movie_path);
    let frames = arg("--frames").and_then(|f| f.parse().ok()).unwrap_or(pads.len()).min(pads.len());
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("the folder");

    let on_screen = unsafe { dv_export_begin(prg.as_ptr(), chr.as_ptr(), pads.as_ptr(), frames as _) };
    if on_screen < 0 {
        eprintln!("the game didn't run the movie");
        return 1;
    }
    // The check: the picture on screen, as the game drew it, against the same scene exported.
    let mut real = vec![0u8; SIZE * SIZE * 3];
    unsafe { dv_export_current(real.as_mut_ptr(), 1) };
    write_png(&dir.join("check_on_screen.png"), &upscale(&real, 4), SIZE * 4, SIZE * 4);
    unsafe { dv_export_current(real.as_mut_ptr(), 0) };

    let mut json = String::from("{\n");
    let mut check = None;
    for s in 0..SCENES {
        let mut rgb = vec![0u8; SIZE * SIZE * 3];
        let mut tiles = [0u8; 196];
        unsafe { dv_export_scene(s as c_int, rgb.as_mut_ptr(), tiles.as_mut_ptr()) };
        write_png(&dir.join(format!("scene_{s:02X}.png")), &rgb, SIZE, SIZE);
        write_png(&dir.join(format!("scene_{s:02X}_x8.png")), &upscale(&rgb, 8), SIZE * 8, SIZE * 8);
        write_png(&dir.join(format!("guide_{s:02X}.png")), &guide(&rgb), GUIDE_W, GUIDE_H);
        let list: Vec<String> = tiles.iter().map(|t| t.to_string()).collect();
        json += &format!("  \"{s:02X}\": [{}]{}\n", list.join(","), if s + 1 < SCENES { "," } else { "" });
        if s == on_screen as usize {
            let differ = rgb.chunks(3).zip(real.chunks(3)).filter(|(a, b)| a != b).count();
            check = Some(differ);
        }
    }
    json += "}\n";
    std::fs::write(dir.join("scenes.json"), json).unwrap();
    export_objects(&dir);
    println!("exported {SCENES} scenes to {}", dir.display());
    match check {
        Some(differ) => println!(
            "check: scene {on_screen:02X} was on screen; its export differs from the game's own picture (sprites aside) in {differ} of {} pixels",
            SIZE * SIZE
        ),
        None => println!("check: scene {on_screen:02X} is past the last export"),
    }
    0
}

/// Each object sprite the rooms can show (6:A6FD, a table per kind of 4-byte records: object, x, y,
/// sprite, $FF after the last), on the picture of the room whose clickable area names it (a hotspot of
/// that kind with bit 7, and that object). Kind 2's records never show (docs/rooms.md).
fn export_objects(dir: &std::path::Path) {
    let prg = unsafe { std::slice::from_raw_parts(ffi::dv_prg(), PRG_SIZE) };
    let rom = |a: usize| prg[6 * 0x4000 + a - 0x8000];
    let mut txt = String::from("# sprite  kind object  room scene  x y (screen)  box on the 112 x 112 picture: x0 y0 x1 y1
");
    let mut done = std::collections::HashSet::new();
    for kind in [0u8, 1, 3, 4] {
        let mut p = rom(0xA6FD + kind as usize * 2) as usize | (rom(0xA6FE + kind as usize * 2) as usize) << 8;
        while rom(p) != 0xFF {
            let (object, x, y, sprite) = (rom(p), rom(p + 1), rom(p + 2), rom(p + 3));
            p += 4;
            let room = (0..78u8).find(|&r| hotspot_names(r, kind, object));
            if !done.insert(sprite) {
                continue;
            }
            let Some(room) = room else {
                txt += &format!("{sprite:02X}  {kind} {object:3}  no room names it
");
                continue;
            };
            let scene = crate::gamestate::room_scenes(room).first().copied().unwrap_or(0);
            let mut with = vec![0u8; SIZE * SIZE * 3];
            let mut without = vec![0u8; SIZE * SIZE * 3];
            let mut tiles = [0u8; 196];
            unsafe {
                dv_export_scene(scene as c_int, without.as_mut_ptr(), tiles.as_mut_ptr());
                dv_export_object(scene as c_int, x as c_int, y as c_int, sprite as c_int, with.as_mut_ptr());
            }
            let (mut x0, mut y0, mut x1, mut y1) = (SIZE, SIZE, 0, 0);
            for i in 0..SIZE * SIZE {
                if with[i * 3..i * 3 + 3] != without[i * 3..i * 3 + 3] {
                    let (px, py) = (i % SIZE, i / SIZE);
                    x0 = x0.min(px);
                    y0 = y0.min(py);
                    x1 = x1.max(px + 1);
                    y1 = y1.max(py + 1);
                }
            }
            write_png(&dir.join(format!("object_{sprite:02X}_x8.png")), &upscale(&with, 8), SIZE * 8, SIZE * 8);
            txt += &format!("{sprite:02X}  {kind} {object:3}  {room:02X} {scene:02X}  {x} {y}  {x0} {y0} {x1} {y1}
");
        }
    }
    std::fs::write(dir.join("objects.txt"), txt).unwrap();
    println!("exported {} object sprites", done.len());
}

/// Room `room` has a clickable area that shows object `object` of kind `kind` as a sprite.
fn hotspot_names(room: u8, kind: u8, object: u8) -> bool {
    let prg = unsafe { std::slice::from_raw_parts(ffi::dv_prg(), PRG_SIZE) };
    let rom = |a: usize| prg[2 * 0x4000 + a - 0x8000];
    let at = 0x9C00 + room as usize * 2;
    let mut p = rom(at) as usize | (rom(at + 1) as usize) << 8;
    while (0x8000..0xBFFA).contains(&p) && rom(p) != 0xFF {
        if rom(p + 4) == 0x80 | kind && rom(p + 5) == object {
            return true;
        }
        p += 6;
    }
    false
}
