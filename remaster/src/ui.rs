//! The remastered interface for a room's screen. On a desk (art/ui/ui_desk.png): the room's painting at
//! the top left, a sheet of paper under it holding the verbs as brass plaques (or, while the game talks,
//! its words typed out), and a notebook page on the right listing what the game's right-hand page lists.
//!
//! Nothing here decides anything. The words come from the game (src/gamestate.rs) and every plaque, row
//! and arrow stands for a rectangle of the NES screen: a click on it is sent to the game as a click in
//! the middle of that rectangle, so the game does exactly what it always did.
use crate::font::Font;
use crate::gamestate;
use crate::layout::Rect;

/// The art/ui pieces, in the order they're loaded (UI_FILES).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UiImg {
    Desk,
    Notepad,
    Ledger,
    Key,
    KeyHover,
    KeySelected,
    Exits,
    Arrow,
    Book,
    Continue,
    Cursor,
    CursorLook,
}

pub const UI_FILES: [(UiImg, &str); 12] = [
    (UiImg::Desk, "ui_desk.png"),
    (UiImg::Notepad, "ui_notepad.png"),
    (UiImg::Ledger, "ui_ledger.png"),
    (UiImg::Key, "ui_key.png"),
    (UiImg::KeyHover, "ui_key_hover.png"),
    (UiImg::KeySelected, "ui_key_selected.png"),
    (UiImg::Exits, "ui_exits.png"),
    (UiImg::Arrow, "ui_arrow.png"),
    (UiImg::Book, "ui_book.png"),
    (UiImg::Continue, "ui_continue.png"),
    (UiImg::Cursor, "ui_cursor.png"),
    (UiImg::CursorLook, "ui_cursor_look.png"),
];

/// What a rectangle on screen is drawn from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tex {
    Composed,        // the NES frame
    Sprites,         // what the game draws over the room's picture (112 x 112)
    ExitsInk,        // the exits map, inked (built each frame)
    Painting(u8),    // a scene's painting
    Layer(u8, usize), // a painted object layer
    Ui(UiImg),
    Atlas,           // letters
    White,           // flat color, by tint
}

#[derive(Clone, Copy, Debug)]
pub struct Quad {
    pub tex: Tex,
    pub dst: [f32; 4],
    pub src: [f32; 4],
    pub tint: [f32; 4],
}

const WHOLE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const INK: [f32; 4] = [0.13, 0.10, 0.08, 1.0]; // typewriter ink on the paper
const LABEL: [f32; 4] = [0.93, 0.86, 0.68, 1.0]; // cream lettering on the plaques
const RULE: [f32; 4] = [0.35, 0.45, 0.62, 0.45]; // the notebook's faint blue lines

/// The verbs, in the game's command order (6:8E2D): the plaques' words.
pub const VERBS: [&str; 11] = ["EXAMINE", "SPEAK", "HIT", "OPEN", "CLOSE", "TAKE", "LEAVE", "USE", "SELF", "SAVE", "MOVE"];

fn whole(tex: Tex, r: Rect) -> Quad {
    Quad { tex, dst: [r.x, r.y, r.w, r.h], src: WHOLE, tint: [1.0; 4] }
}

fn inset(r: Rect, fx: f32, fy: f32) -> Rect {
    Rect { x: r.x + r.w * fx, y: r.y + r.h * fy, w: r.w * (1.0 - 2.0 * fx), h: r.h * (1.0 - 2.0 * fy) }
}

/// `inner` at the aspect `w`:`h`, as large as fits, centered.
fn fit(inner: Rect, w: f32, h: f32) -> Rect {
    let k = (inner.w / w).min(inner.h / h);
    Rect { x: inner.x + (inner.w - w * k) / 2.0, y: inner.y + (inner.h - h * k) / 2.0, w: w * k, h: h * k }
}

fn center(r: (i32, i32, i32, i32)) -> (i32, i32) {
    ((r.0 + r.1) / 2, (r.2 + r.3) / 2)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Layout {
    pub painting: Rect,
    pub square: Rect,
    pub notepad: Rect,
    pub paper: Rect, // the notepad's writing area
    pub plaques: [Rect; 11],
    pub book: Rect,
    pub exits: Rect,
    pub exits_inner: Rect,
    pub ledger: Rect,
    pub heading: Rect,
    pub rows: [Rect; 7],
    pub scale: f32, // window pixels per pixel of a 1080-line screen
}

pub fn compute(width: f32, height: f32, art: Option<(f32, f32, crate::art::Square)>) -> Layout {
    let s = height / 1080.0;
    let m = 18.0 * s;
    let ledger_h = height - 2.0 * m;
    let ledger_w = ledger_h * 600.0 / 1100.0;
    let ledger = Rect { x: width - m - ledger_w, y: m, w: ledger_w, h: ledger_h };
    let left_w = (ledger.x - 2.0 * m).max(1.0);

    let notepad_h = (height * 0.30).min(left_w / 3.81);
    let notepad_w = (notepad_h * 3.81).min(left_w);
    let notepad = Rect { x: m + (left_w - notepad_w) / 2.0, y: height - m - notepad_h, w: notepad_w, h: notepad_h };
    let paper = inset(notepad, 0.05, 0.13);

    let panel = Rect { x: m, y: m, w: left_w, h: (notepad.y - 2.0 * m).max(1.0) };
    let (painting, square) = match art {
        Some((pw, ph, sq)) => {
            let p = fit(panel, pw, ph);
            let k = p.w / pw;
            (p, Rect { x: p.x + sq.x * k, y: p.y + sq.y * k, w: sq.size * k, h: sq.size * k })
        }
        None => {
            let s = fit(panel, 1.0, 1.0);
            (s, s)
        }
    };

    // The verbs on the paper, laid out as the NES has them: two columns of four, then MOVE over the
    // exits map, then the notebook's arrows with SELF and SAVE under them.
    let gap_x = paper.w * 0.02;
    let gap_y = paper.h * 0.05;
    let col_w = (paper.w - 3.0 * gap_x) / 4.0;
    let row_h = (paper.h - 3.0 * gap_y) / 4.0;
    let cell = |col: usize, row: usize, rows: usize| Rect {
        x: paper.x + col as f32 * (col_w + gap_x),
        y: paper.y + row as f32 * (row_h + gap_y),
        w: col_w,
        h: row_h * rows as f32 + gap_y * (rows as f32 - 1.0),
    };
    let key = |r: Rect| fit(r, 420.0, 110.0);
    let mut plaques = [Rect::default(); 11];
    for (verb, (col, row)) in [(0, (0, 0)), (1, (0, 1)), (2, (0, 2)), (4, (0, 3)), (3, (1, 0)), (5, (1, 1)), (6, (1, 2)), (7, (1, 3)), (10, (2, 0)), (8, (3, 2)), (9, (3, 3))] {
        plaques[verb] = key(cell(col, row, 1));
    }
    let exits = fit(cell(2, 1, 3), 1.0, 1.0);
    let exits_inner = inset(exits, 0.19, 0.19);
    let book = fit(cell(3, 0, 2), 2.2, 1.0);

    let page = Rect { x: ledger.x + ledger.w * 0.10, y: ledger.y + ledger.h * 0.06, w: ledger.w * 0.66, h: ledger.h * 0.88 };
    let line = page.h / 8.0;
    let heading = Rect { x: page.x, y: page.y, w: page.w, h: line };
    let rows = std::array::from_fn(|i| Rect { x: page.x, y: page.y + line * (i as f32 + 1.0), w: page.w, h: line });

    Layout { painting, square, notepad, paper, plaques, book, exits, exits_inner, ledger, heading, rows, scale: s }
}

impl Layout {
    /// Where a click in the window lands on the NES screen, or None where nothing on the NES screen
    /// answers (the desk between the panels).
    pub fn to_nes(&self, x: f32, y: f32, text_open: bool) -> Option<(i32, i32)> {
        let cmds = gamestate::command_rects;
        if text_open && self.notepad.contains(x, y) {
            return Some(center((0x10, 0xEF, 0xA0, 0xE4))); // anywhere on the page: the game only wants a press
        }
        if !text_open {
            for (i, r) in self.plaques.iter().enumerate() {
                if r.contains(x, y) {
                    return Some(center(cmds()[i]));
                }
            }
            if self.book.contains(x, y) {
                return Some(center(cmds()[if x < self.book.x + self.book.w / 2.0 { 11 } else { 12 }]));
            }
            if self.exits.contains(x, y) {
                let r = cmds()[13];
                let fx = ((x - self.exits_inner.x) / self.exits_inner.w).clamp(0.0, 0.999);
                let fy = ((y - self.exits_inner.y) / self.exits_inner.h).clamp(0.0, 0.999);
                return Some((r.0 + (fx * (r.1 - r.0) as f32) as i32, r.2 + (fy * (r.3 - r.2) as f32) as i32));
            }
        }
        for (i, r) in self.rows.iter().enumerate() {
            if r.contains(x, y) {
                return Some(center(gamestate::entry_rects()[i]));
            }
        }
        if self.painting.contains(x, y) {
            let cx = x.clamp(self.square.x, self.square.x + self.square.w - 0.01);
            let cy = y.clamp(self.square.y, self.square.y + self.square.h - 0.01);
            return Some((
                16 + ((cx - self.square.x) / self.square.w * 112.0) as i32,
                32 + ((cy - self.square.y) / self.square.h * 112.0) as i32,
            ));
        }
        None
    }

    /// The other way: where a place on the NES screen shows in the window (for the game's own cursor
    /// when it's moved with the buttons).
    pub fn from_nes(&self, nx: i32, ny: i32) -> Option<(f32, f32)> {
        if (16..128).contains(&nx) && (32..144).contains(&ny) {
            return Some((
                self.square.x + (nx - 16) as f32 / 112.0 * self.square.w,
                self.square.y + (ny - 32) as f32 / 112.0 * self.square.h,
            ));
        }
        let inside = |r: (i32, i32, i32, i32)| (r.0..r.1).contains(&nx) && (r.2..r.3).contains(&ny);
        let cmds = gamestate::command_rects();
        for (i, r) in self.plaques.iter().enumerate() {
            if inside(cmds[i]) {
                return Some((r.x + r.w * 0.12, r.y + r.h * 0.5));
            }
        }
        if inside(cmds[11]) || inside(cmds[12]) {
            return Some((self.book.x + self.book.w * if inside(cmds[11]) { 0.25 } else { 0.75 }, self.book.y + self.book.h * 0.5));
        }
        if inside(cmds[13]) {
            return Some((self.exits.x + self.exits.w / 2.0, self.exits.y + self.exits.h / 2.0));
        }
        for (i, r) in gamestate::entry_rects().iter().enumerate() {
            if inside(*r) {
                return Some((self.rows[i].x + self.rows[i].w * 0.06, self.rows[i].y + self.rows[i].h * 0.5));
            }
        }
        None
    }
}

/// What the interface needs to know this frame, beyond the game's state.
pub struct Frame<'a> {
    pub layout: &'a Layout,
    pub font: &'a Font,
    pub scene: u8,
    pub painting: bool,
    pub layers: &'a [(u8, usize)],
    /// the painted objects on screen and where a click on each goes (`onto_object`)
    pub objects: &'a [Object],
    pub mouse: Option<(f32, f32)>, // the pointer, when the mouse is in play
    pub waiting: bool,             // the game shows its "more" marker
}

fn text(out: &mut Vec<Quad>, font: &Font, s: &str, x: f32, y: f32, size: f32, tint: [f32; 4]) {
    for p in font.layout(s, x, y, size) {
        out.push(Quad { tex: Tex::Atlas, dst: p.dst, src: p.src, tint });
    }
}

/// Every rectangle to draw this frame, back to front.
pub fn draw(f: &Frame, window: (f32, f32)) -> Vec<Quad> {
    let l = f.layout;
    let mut q = Vec::new();
    q.push(whole(Tex::Ui(UiImg::Desk), Rect { x: 0.0, y: 0.0, w: window.0, h: window.1 }));

    // The room.
    if f.painting {
        q.push(whole(Tex::Painting(f.scene), l.painting));
        for &(scene, i) in f.layers {
            q.push(whole(Tex::Layer(scene, i), l.painting));
        }
    } else {
        q.push(Quad {
            tex: Tex::Composed,
            dst: [l.square.x, l.square.y, l.square.w, l.square.h],
            src: [16.0 / crate::gpu::MAX_FRAME_W as f32, 32.0 / 240.0, 112.0 / crate::gpu::MAX_FRAME_W as f32, 112.0 / 240.0],
            tint: [1.0; 4],
        });
    }
    q.push(whole(Tex::Sprites, l.square));

    // The paper: the game's words while it talks, else the verbs.
    q.push(whole(Tex::Ui(UiImg::Notepad), l.notepad));
    let open = gamestate::text_window_open();
    if open {
        let lines = gamestate::text_lines();
        let line_h = l.paper.h / 4.0;
        let size = (line_h * 0.62).min(l.paper.w / 16.0);
        let width = f.font.width(&"M".repeat(26), size);
        let x = l.paper.x + (l.paper.w - width) / 2.0;
        for (i, line) in lines.iter().enumerate() {
            text(&mut q, f.font, line, x, l.paper.y + line_h * i as f32 + (line_h - size) / 2.0, size, INK);
        }
        if f.waiting {
            let side = line_h * 0.7;
            q.push(whole(Tex::Ui(UiImg::Continue), Rect { x: l.paper.x + l.paper.w - side, y: l.paper.y + l.paper.h - side, w: side, h: side }));
        }
    } else {
        let mouse_over = |r: &Rect| f.mouse.is_some_and(|(x, y)| r.contains(x, y));
        let chosen = gamestate::command() as usize;
        let on = (gamestate::cursor_area() == 1).then(|| gamestate::command_cursor() as usize);
        for (i, r) in l.plaques.iter().enumerate() {
            let img = if chosen == i {
                UiImg::KeySelected
            } else if mouse_over(r) || on == Some(i) {
                UiImg::KeyHover
            } else {
                UiImg::Key
            };
            q.push(whole(Tex::Ui(img), *r));
            let size = r.h * 0.42;
            let w = f.font.width(VERBS[i], size);
            text(&mut q, f.font, VERBS[i], r.x + (r.w - w) / 2.0, r.y + (r.h - size) / 2.0 - size * 0.05, size, LABEL);
        }
        q.push(whole(Tex::Ui(UiImg::Exits), l.exits));
        q.push(whole(Tex::ExitsInk, l.exits_inner));
        // The notebook, with an arrow to either side: back a page, on a page.
        let b = l.book;
        let arrow = b.h * 0.5;
        q.push(whole(Tex::Ui(UiImg::Book), fit(Rect { x: b.x + arrow, y: b.y, w: b.w - 2.0 * arrow, h: b.h }, 200.0, 160.0)));
        let ay = b.y + (b.h - arrow) / 2.0;
        q.push(Quad { tex: Tex::Ui(UiImg::Arrow), dst: [b.x, ay, arrow, arrow], src: [1.0, 0.0, -1.0, 1.0], tint: [1.0; 4] });
        q.push(whole(Tex::Ui(UiImg::Arrow), Rect { x: b.x + b.w - arrow, y: ay, w: arrow, h: arrow }));
    }

    // The notebook page: the heading and seven entries, as the game lists them.
    q.push(whole(Tex::Ui(UiImg::Ledger), l.ledger));
    let (heading, entries) = gamestate::ledger();
    let hs = l.heading.h * 0.55;
    text(&mut q, f.font, &heading, l.heading.x, l.heading.y + (l.heading.h - hs) / 2.0, hs, INK);
    for (i, r) in l.rows.iter().enumerate() {
        q.push(Quad { tex: Tex::White, dst: [r.x, r.y + r.h - 2.0 * l.scale, r.w, 2.0 * l.scale], src: WHOLE, tint: RULE });
        let size = r.h * 0.45;
        text(&mut q, f.font, &entries[i], r.x + r.w * 0.04, r.y + r.h - size * 1.35, size, INK);
    }

    // The pointer: where the mouse is, or where the game's own cursor is; a magnifier over something
    // in the room that answers a click.
    let at = f.mouse.or_else(|| {
        let (cx, cy) = gamestate::cursor();
        l.from_nes(cx, cy)
    });
    if let Some((x, y)) = at {
        let mut look = false;
        if l.painting.contains(x, y) {
            if let Some(nes) = l.to_nes(x, y, open) {
                let (nx, ny) = onto_object(f.objects, nes);
                look = (l.square.contains(x, y) || (nx, ny) != nes)
                    && gamestate::hotspots(gamestate::room()).iter().any(|h| (h.0..h.1).contains(&nx) && (h.2..h.3).contains(&ny));
            }
        }
        let side = 56.0 * l.scale;
        let (img, ox, oy) = if look { (UiImg::CursorLook, side * 0.27, side * 0.27) } else { (UiImg::Cursor, 0.0, 0.0) };
        q.push(whole(Tex::Ui(img), Rect { x: x - ox, y: y - oy, w: side, h: side }));
    }
    q
}

/// A painted object on screen: where its paint is, on the 112 x 112 picture, and the point on the NES
/// screen (the middle of the object's own clickable area) that a click on that paint is sent to.
#[derive(Clone, Copy, Debug)]
pub struct Object {
    pub paint: (i32, i32, i32, i32),
    pub target: (i32, i32),
}

/// A painting puts an object roughly where the game has it, but the game's clickable area for it can be
/// as small as 8 x 8 NES pixels (a jar, a glass). A click on the painted object goes to the object's own
/// area, so what you see is what you click. `objects` is topmost first; other clicks are left alone.
pub fn onto_object(objects: &[Object], (x, y): (i32, i32)) -> (i32, i32) {
    let (px, py) = (x - crate::layout::PICTURE.0 as i32, y - crate::layout::PICTURE.1 as i32);
    objects
        .iter()
        .find(|o| (o.paint.0..o.paint.2).contains(&px) && (o.paint.1..o.paint.3).contains(&py))
        .map_or((x, y), |o| o.target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_on_painted_paint_goes_to_its_object() {
        // a jar painted at 70..90 x 60..80 of the picture, whose game area is around (108, 132)
        let jar = [Object { paint: (70, 60, 90, 80), target: (108, 132) }];
        assert_eq!(onto_object(&jar, (16 + 75, 32 + 65)), (108, 132));
        assert_eq!(onto_object(&jar, (16 + 10, 32 + 10)), (26, 42));
    }
    use crate::art::Square;

    #[test]
    fn panels_fit_the_window_without_overlapping() {
        let l = compute(1920.0, 1080.0, Some((1536.0, 1024.0, Square { x: 262.0, y: 8.0, size: 1016.0 })));
        // the painting is above the paper and left of the notebook page
        assert!(l.painting.y + l.painting.h <= l.notepad.y + 0.5);
        assert!(l.painting.x + l.painting.w <= l.ledger.x + 0.5);
        assert!(l.notepad.x + l.notepad.w <= l.ledger.x + 0.5);
        // everything is on screen
        for r in [l.painting, l.notepad, l.ledger] {
            assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= 1920.5 && r.y + r.h <= 1080.5, "{r:?}");
        }
        // no two plaques overlap, and none overlaps the exits map or the notebook arrows
        let mut all: Vec<Rect> = l.plaques.to_vec();
        all.push(l.exits);
        all.push(l.book);
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                assert!(apart, "{a:?} {b:?}");
            }
        }
        // the square's corners are the picture's corners
        let sq = l.square;
        assert_eq!(l.to_nes(sq.x + 0.1, sq.y + 0.1, false), Some((16, 32)));
        assert_eq!(l.to_nes(sq.x + sq.w - 0.1, sq.y + sq.h - 0.1, false), Some((127, 143)));
        // between the panels, nothing answers
        assert_eq!(l.to_nes(l.ledger.x - 2.0, 2.0, false), None);
    }
}
