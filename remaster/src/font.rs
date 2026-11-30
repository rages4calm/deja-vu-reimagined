//! The interface's lettering: Courier Prime (SIL Open Font License, fonts/OFL.txt), rasterized once into
//! an atlas at a large size, then drawn as one textured rectangle per letter, smoothly scaled. The game's
//! words are set in it wherever the remastered interface puts them.
use std::collections::HashMap;

pub const ATLAS_W: u32 = 1024;
const RASTER_PX: f32 = 96.0;

#[derive(Clone, Copy)]
struct Glyph {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    xmin: f32,
    ymin: f32,
    advance: f32,
}

pub struct Font {
    glyphs: HashMap<char, Glyph>,
    pub atlas: crate::art::Image,
    ascent: f32,
}

/// A letter to draw: where (window pixels) and from where in the atlas (0..1).
pub struct Placed {
    pub dst: [f32; 4],
    pub src: [f32; 4],
}

impl Font {
    pub fn load(bytes: &[u8]) -> Result<Font, String> {
        let font = fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).map_err(|e| e.to_string())?;
        let ascent = font.horizontal_line_metrics(RASTER_PX).map(|m| m.ascent).unwrap_or(RASTER_PX * 0.8);
        let mut glyphs = HashMap::new();
        let mut rasters = Vec::new();
        let (mut x, mut y, mut row_h) = (1u32, 1u32, 0u32);
        for c in (32u8..127).map(|b| b as char) {
            let (m, bitmap) = font.rasterize(c, RASTER_PX);
            let (w, h) = (m.width as u32, m.height as u32);
            if x + w + 2 > ATLAS_W {
                x = 1;
                y += row_h + 2;
                row_h = 0;
            }
            glyphs.insert(c, Glyph { x, y, w, h, xmin: m.xmin as f32, ymin: m.ymin as f32, advance: m.advance_width });
            rasters.push((x, y, w, h, bitmap));
            x += w + 2;
            row_h = row_h.max(h);
        }
        let height = (y + row_h + 2).next_power_of_two();
        let mut rgba = vec![0u8; (ATLAS_W * height * 4) as usize];
        for (gx, gy, w, h, bitmap) in rasters {
            for row in 0..h {
                for col in 0..w {
                    let a = bitmap[(row * w + col) as usize];
                    let i = (((gy + row) * ATLAS_W + gx + col) * 4) as usize;
                    rgba[i..i + 4].copy_from_slice(&[255, 255, 255, a]);
                }
            }
        }
        Ok(Font { glyphs, atlas: crate::art::Image { width: ATLAS_W, height, rgba }, ascent })
    }

    /// How wide `text` is at `size` pixels.
    pub fn width(&self, text: &str, size: f32) -> f32 {
        let k = size / RASTER_PX;
        text.chars().map(|c| self.glyphs.get(&c).map_or(RASTER_PX * 0.6, |g| g.advance) * k).sum()
    }

    /// The letters of `text` at `size` pixels, its top-left at (x, y).
    pub fn layout(&self, text: &str, x: f32, y: f32, size: f32) -> Vec<Placed> {
        let k = size / RASTER_PX;
        let baseline = y + self.ascent * k;
        let (aw, ah) = (self.atlas.width as f32, self.atlas.height as f32);
        let mut pen = x;
        let mut out = Vec::new();
        for c in text.chars() {
            let Some(g) = self.glyphs.get(&c) else {
                pen += RASTER_PX * 0.6 * k;
                continue;
            };
            if g.w > 0 && g.h > 0 {
                out.push(Placed {
                    dst: [pen + g.xmin * k, baseline - (g.ymin + g.h as f32) * k, g.w as f32 * k, g.h as f32 * k],
                    src: [g.x as f32 / aw, g.y as f32 / ah, g.w as f32 / aw, g.h as f32 / ah],
                });
            }
            pen += g.advance * k;
        }
        out
    }
}
