//! DV_TOUR=DIR: a record of a run, for checking the remastered game against a whole recorded playthrough
//! (`--movie`, with DV_FAST=1 to go as fast as the machine can). It saves a picture of the window a
//! moment after every change of room or scene, and one when each page of the game's text has finished
//! typing, and writes DIR/tour.txt: every change and every page, by frame. Never for play.
use std::fmt::Write as _;

struct Tour {
    dir: String,
    frame: u64,
    place: Option<(u8, u8, bool)>,
    due: Vec<(u64, String)>,
    text: String,
    text_since: u64,
    logged: String,
    log: String,
}

thread_local! {
    static TOUR: std::cell::RefCell<Option<Tour>> = std::cell::RefCell::new(
        std::env::var("DV_TOUR").ok().filter(|d| !d.is_empty()).map(|dir| {
            let _ = std::fs::create_dir_all(&dir);
            Tour { dir, frame: 0, place: None, due: Vec::new(), text: String::new(), text_since: 0, logged: String::new(), log: String::new() }
        })
    );
}

/// Called once a frame, before it's drawn: the file to save this frame's picture to, if one is due.
pub fn frame() -> Option<String> {
    TOUR.with(|t| {
        let mut t = t.borrow_mut();
        let t = t.as_mut()?;
        t.frame += 1;
        let f = t.frame;
        let room_screen = unsafe { crate::ffi::g_room_on_screen } != 0;
        let (room, scene) = (crate::gamestate::room(), unsafe { *crate::ffi::g_ram_scene() });
        let place = (room, scene, room_screen);
        if t.place != Some(place) {
            t.place = Some(place);
            let _ = writeln!(t.log, "{f:6}  room {room:02X} scene {scene:02X}{}", if room_screen { "" } else { "  (not a room's screen)" });
            t.due.push((f + 40, "place".into()));
        }
        if room_screen && crate::gamestate::text_window_open() {
            let lines = crate::gamestate::text_lines().join(" / ");
            if lines != t.text {
                t.text = lines;
                t.text_since = f;
            } else if f - t.text_since == 30 && t.text != t.logged && !t.text.replace(" / ", "").trim().is_empty() {
                t.logged = t.text.clone();
                let _ = writeln!(t.log, "{f:6}    \"{}\"", t.text);
                t.due.push((f, "text".into()));
            }
        }
        if f % 600 == 0 {
            let _ = std::fs::write(format!("{}/tour.txt", t.dir), &t.log);
        }
        let i = t.due.iter().position(|d| d.0 <= f)?;
        let (_, kind) = t.due.remove(i);
        Some(format!("{}/f{f:06}_r{room:02X}_s{scene:02X}_{kind}.png", t.dir))
    })
}

/// At the end of the run: the log, complete.
pub fn finish() {
    TOUR.with(|t| {
        if let Some(t) = t.borrow().as_ref() {
            let _ = std::fs::write(format!("{}/tour.txt", t.dir), &t.log);
        }
    });
}
