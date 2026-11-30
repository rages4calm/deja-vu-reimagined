//! Shared by the remastered interface (src/ui.rs): a rectangle in the window's pixels, and where the
//! room's picture sits on the NES screen.

/// A rectangle in the window's pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

/// The room's picture on the NES screen: 14 x 14 tiles from column 2, row 4.
pub const PICTURE: (f32, f32, f32, f32) = (16.0, 32.0, 112.0, 112.0);
