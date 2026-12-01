//! DV_CONTROL=DIR: the game driven by commands from a file, for playing it from a script or a tool
//! (remaster/tools/play.py), as fast as the machine goes, a step at a time. Never for play by hand.
//!
//! DIR/in.txt holds a batch: a first line `#ID`, then a command a line. When ID changes the batch runs;
//! then DIR/out.txt says what the game shows (the room, the text, the notebook page, the room's
//! clickable areas) and ends `#ID done`. Between batches the game stands still.
//!
//!   wait N       N frames, nothing pressed
//!   settle       until the game waits for you: the text has finished (or shows "more"), or there's none
//!   a / b / start  press that button (held until the game reads it, then let go)
//!   click X Y    the pointer to X, Y on the NES screen and a left click, as the mouse does
//!   cmd NAME     click a command: EXAM OPEN CLOSE SPEAK TAKE LEAVE HIT USE SELF SAVE MOVE
//!   hot I        click the middle of the room's clickable area I (as listed in out.txt)
//!   row I        click entry I (0-6) of the notebook page;  page back / page on  turn it
//!   exit X Y     click the exits map at X, Y (0-15 across and down, as on the map)
//!   shot NAME    save the window to DIR/NAME.png
//!   nes NAME     save the game's own 256 x 240 frame to DIR/NAME.png (what the NES shows)
//!   warp RR      go to room RR (hex) as a script would (src/game.c), for tests
//!   quit         end the run as closing the window does (a recording is finished properly)
//!   layout       switch between the remastered layout and the classic screen (F3)
//!   look N       the Nth look: 0 nearest, 1 sharp, 2 crt, 3 lcd, then any presets (F2)
//!   poke A V     set RAM byte A to V (both hex), as a test sets up a state
use std::fmt::Write as _;

use crate::gamestate as gs;

/// Asked of the window by `layout` and `look N` (platform.rs applies them, as F3 and F2 would).
pub static TOGGLE_LAYOUT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static QUIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static SET_LOOK: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

enum Step {
    Wait(u32),
    Settle(u32),
    Press(u8, u32, bool), // buttons (platform order), frames so far, let go yet
    Click(i32, i32, u32),
    Shot(String),
    Nes(String),
}

struct Control {
    dir: String,
    id: String,
    steps: std::collections::VecDeque<Step>,
    frame: u64,
    shot_due: Option<String>,
}

thread_local! {
    static CONTROL: std::cell::RefCell<Option<Control>> = std::cell::RefCell::new(
        std::env::var("DV_CONTROL").ok().filter(|d| !d.is_empty()).map(|dir| {
            let _ = std::fs::create_dir_all(&dir);
            println!("dejavu: taking commands from {dir}/in.txt");
            Control { dir, id: String::new(), steps: Default::default(), frame: 0, shot_due: None }
        })
    );
}

const COMMANDS: [&str; 11] = ["EXAM", "SPEAK", "HIT", "OPEN", "CLOSE", "TAKE", "LEAVE", "USE", "SELF", "SAVE", "MOVE"];

fn center(r: (i32, i32, i32, i32)) -> (i32, i32) {
    ((r.0 + r.1) / 2, (r.2 + r.3) / 2)
}

fn parse(line: &str, steps: &mut std::collections::VecDeque<Step>, errors: &mut String) {
    let f: Vec<&str> = line.split_whitespace().collect();
    let n = |i: usize| f.get(i).and_then(|v| v.parse::<i32>().ok());
    let click = |steps: &mut std::collections::VecDeque<Step>, (x, y): (i32, i32)| {
        steps.push_back(Step::Click(x, y, 0));
        steps.push_back(Step::Settle(0));
    };
    match (f.first().map(|s| s.to_ascii_lowercase()).as_deref(), f.len()) {
        (Some("wait"), 2) => steps.push_back(Step::Wait(n(1).unwrap_or(1) as u32)),
        (Some("settle"), _) => steps.push_back(Step::Settle(0)),
        (Some("a"), _) => steps.push_back(Step::Press(0x01, 0, false)),
        (Some("b"), _) => steps.push_back(Step::Press(0x02, 0, false)),
        (Some("start"), _) => steps.push_back(Step::Press(0x08, 0, false)),
        (Some("click"), 3) => click(steps, (n(1).unwrap_or(0), n(2).unwrap_or(0))),
        (Some("cmd"), 2) => match COMMANDS.iter().position(|c| c.eq_ignore_ascii_case(f[1].trim_end_matches('.'))) {
            Some(i) => click(steps, center(gs::command_rects()[i])),
            None => {
                let _ = writeln!(errors, "no command {}", f[1]);
            }
        },
        (Some("hot"), 2) => {
            let spots = gs::hotspots(gs::room());
            match n(1).and_then(|i| spots.get(i as usize).copied()) {
                Some(h) => click(steps, center(h)),
                None => {
                    let _ = writeln!(errors, "no hotspot {}", f[1]);
                }
            }
        }
        (Some("row"), 2) => match n(1).filter(|i| (0..7).contains(i)) {
            Some(i) => click(steps, center(gs::entry_rects()[i as usize])),
            None => {
                let _ = writeln!(errors, "no row {}", f[1]);
            }
        },
        (Some("page"), 2) => click(steps, center(gs::command_rects()[if f[1] == "back" { 11 } else { 12 }])),
        (Some("exit"), 3) => {
            let r = gs::command_rects()[13];
            let (x, y) = (n(1).unwrap_or(8).clamp(0, 15), n(2).unwrap_or(8).clamp(0, 15));
            click(steps, (r.0 + (r.1 - r.0) * (2 * x + 1) / 32, r.2 + (r.3 - r.2) * (2 * y + 1) / 32));
        }
        (Some("shot"), 2) => steps.push_back(Step::Shot(f[1].to_string())),
        (Some("warp"), 2) => match u8::from_str_radix(f[1], 16) {
            Ok(r) if r < 78 => {
                unsafe { crate::ffi::g_warp_room = r as i32 };
                steps.push_back(Step::Wait(4));
                steps.push_back(Step::Settle(0));
            }
            _ => {
                let _ = writeln!(errors, "no room {}", f[1]);
            }
        },
        (Some("quit"), _) => QUIT.store(true, std::sync::atomic::Ordering::Relaxed),
        (Some("layout"), _) => TOGGLE_LAYOUT.store(true, std::sync::atomic::Ordering::Relaxed),
        (Some("look"), 2) => SET_LOOK.store(n(1).unwrap_or(0), std::sync::atomic::Ordering::Relaxed),
        (Some("nes"), 2) => steps.push_back(Step::Nes(f[1].to_string())),
        (Some("poke"), 3) => match (usize::from_str_radix(f[1], 16), u8::from_str_radix(f[2], 16)) {
            (Ok(a), Ok(v)) if a < 0x800 => unsafe { (crate::ffi::dv_ram() as *mut u8).add(a).write(v) },
            _ => {
                let _ = writeln!(errors, "can't poke {} {}", f[1], f[2]);
            }
        },
        _ => {
            let _ = writeln!(errors, "can't read: {line}");
        }
    }
}

fn report(c: &Control, errors: &str) -> String {
    let mut out = String::new();
    let ram = unsafe { std::slice::from_raw_parts(crate::ffi::dv_ram(), 0x800) };
    let in_room = unsafe { crate::ffi::g_room_on_screen } != 0;
    let _ = writeln!(out, "frame {}  room {:02X}  scene {:02X}  {}", c.frame, gs::room(), unsafe { *crate::ffi::g_ram_scene() }, if in_room { "room screen" } else { "not a room screen" });
    let _ = writeln!(out, "command {}  cursor {:?} area {}", COMMANDS.get(gs::command() as usize).unwrap_or(&"?"), gs::cursor(), gs::cursor_area());
    if in_room && gs::text_window_open() {
        let _ = writeln!(out, "text{}:", if crate::platform::more_marker() { " (more)" } else { "" });
        for l in gs::text_lines() {
            let _ = writeln!(out, "  | {l}");
        }
    }
    let (heading, rows) = gs::ledger();
    let _ = writeln!(out, "page: {heading}");
    for (i, r) in rows.iter().enumerate().filter(|(_, r)| !r.is_empty()) {
        let _ = writeln!(out, "  row {i}: {r}");
    }
    let objs: Vec<String> = ram[0xC5..0xC5 + 40].chunks(3).take_while(|e| e[0] != 0xFF).map(|e| format!("{:02X}@{},{}", e[2], e[0], e[1])).collect();
    if !objs.is_empty() {
        let _ = writeln!(out, "objects drawn: {}", objs.join(" "));
    }
    for (i, h) in gs::hotspots(gs::room()).iter().enumerate() {
        let _ = writeln!(out, "  hot {i}: x {}-{} y {}-{}", h.0, h.1, h.2, h.3);
    }
    let flags: String = ram[0x420..0x4F0].iter().map(|b| format!("{b:02X}")).collect();
    let _ = writeln!(out, "flags {flags}");
    let window: String = ram[0x628..0x628 + 208].iter().map(|b| format!("{b:02X}")).collect();
    let _ = writeln!(out, "window {window}");
    out += errors;
    let _ = writeln!(out, "#{} done", c.id);
    out
}

/// Called once a frame before it's drawn: the buttons, and a file to save the frame to, or None when
/// not driven by commands. Waits here, the game standing still, until there's something to do.
pub fn frame(text_open: bool, waiting: bool) -> Option<(u8, Option<String>)> {
    CONTROL.with(|c| {
        let mut c = c.borrow_mut();
        let c = c.as_mut()?;
        c.frame += 1;
        let ram = unsafe { std::slice::from_raw_parts(crate::ffi::dv_ram(), 0x800) };
        loop {
            if let Some(shot) = c.shot_due.take() {
                return Some((0, Some(shot)));
            }
            match c.steps.front_mut() {
                None => {
                    // the batch is done (or none yet): say so, and wait for the next
                    let path = format!("{}/in.txt", c.dir);
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    let mut lines = text.lines();
                    let id = lines.next().unwrap_or("").trim_start_matches('#').trim().to_string();
                    if QUIT.load(std::sync::atomic::Ordering::Relaxed) {
                        return Some((0, None)); // the window closes after this frame
                    }
                    if id.is_empty() || id == c.id {
                        std::thread::sleep(std::time::Duration::from_millis(15));
                        continue;
                    }
                    c.id = id;
                    let mut errors = String::new();
                    for line in lines.filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with("//")) {
                        parse(line, &mut c.steps, &mut errors);
                    }
                    c.steps.push_back(Step::Shot(String::new())); // the report, when everything's run
                    if !errors.is_empty() {
                        let _ = std::fs::write(format!("{}/errors.txt", c.dir), &errors);
                    }
                }
                Some(Step::Wait(n)) => {
                    if *n == 0 {
                        c.steps.pop_front();
                        continue;
                    }
                    *n -= 1;
                    return Some((0, None));
                }
                Some(Step::Settle(n)) => {
                    *n += 1;
                    // text waiting for a press is ready at once; with none showing, give a room's own text time to
                    // start (it begins after the picture is drawn)
                    let idle = (waiting && *n > 12) || (!text_open && *n > 50);
                    if idle || *n > 3000 {
                        c.steps.pop_front();
                        continue;
                    }
                    return Some((0, None));
                }
                Some(Step::Press(b, n, let_go)) => {
                    *n += 1;
                    let held = ram[0xF7].reverse_bits() & *b == *b;
                    if !*let_go {
                        if held || *n > 60 {
                            *let_go = true;
                        }
                        return Some((*b, None));
                    }
                    if !held || *n > 120 {
                        c.steps.pop_front();
                        continue;
                    }
                    return Some((0, None));
                }
                Some(Step::Click(x, y, n)) => {
                    *n += 1;
                    unsafe { crate::ffi::pointer_move(*x, *y) };
                    match *n {
                        1 => return Some((0, None)),
                        2 => unsafe { crate::ffi::pointer_button(0, 1) },
                        _ => {}
                    }
                    let held = ram[0xF7] & 0x80 != 0;
                    if *n < 60 && !held && *n < 200 {
                        return Some((0, None));
                    }
                    unsafe { crate::ffi::pointer_button(0, 0) };
                    c.steps.pop_front();
                    c.steps.push_front(Step::Wait(2));
                    continue;
                }
                Some(Step::Nes(name)) => {
                    let path = format!("{}/{name}.png", c.dir);
                    c.steps.pop_front();
                    let (w, h) = (256usize, 240usize);
                    let idx = unsafe { std::slice::from_raw_parts(crate::ffi::dv_picture_indexed(), w * h) };
                    let pal = unsafe { std::slice::from_raw_parts(crate::ffi::dv_palette_rgb(), crate::ffi::PPU_COLORS) };
                    let rgb: Vec<u8> = idx.iter().flat_map(|&i| {
                        let c = pal[i as usize % pal.len()];
                        [(c >> 16) as u8, (c >> 8) as u8, c as u8]
                    }).collect();
                    if let Ok(p) = std::ffi::CString::new(path) {
                        unsafe { crate::ffi::png_write_rgb(p.as_ptr(), rgb.as_ptr(), w as i32, h as i32, (w * 3) as i32) };
                    }
                    continue;
                }
                Some(Step::Shot(name)) => {
                    let name = name.clone();
                    c.steps.pop_front();
                    if name.is_empty() {
                        let errors = std::fs::read_to_string(format!("{}/errors.txt", c.dir)).unwrap_or_default();
                        let _ = std::fs::remove_file(format!("{}/errors.txt", c.dir));
                        let _ = std::fs::write(format!("{}/out.txt", c.dir), report(c, &errors));
                        continue;
                    }
                    c.shot_due = Some(format!("{}/{name}.png", c.dir));
                }
            }
        }
    })
}
