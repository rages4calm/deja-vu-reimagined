//! Remastered paintings, one per scene picture, from an `art/hd` folder: `scene_NN.png` (NN the scene
//! number in hex, as the reference exports name them), and optional layers over it such as
//! `scene_00_coat.png`, which are drawn only while the object they show is on screen.
//!
//! Each painting covers the original 112 x 112 picture somewhere inside it: `fit.txt` in the same folder
//! says where, a line per painting, `scene_02.png  x y size` (the square's left, top and side, in the
//! painting's own pixels). With no line, the square is the painting's middle, as tall as the painting,
//! which is where art/reference/guide_NN.png put it. The game's clickable areas are measured on that
//! square, so clicks map through it and land where they always did, whatever the painting's size.
//!
//! Doors are layers too. Where the game shows a different picture of the same room when a door is open
//! (or a drawer, a light), `scene_BB_door_SS.png` paints what picture SS changes in painting BB: the room
//! is painted once and each door goes on top, so every state of the room matches. Object layers can
//! name their sprite the same way, `scene_4A_obj_20.png`, in place of a line in layers.txt. Neither
//! needs listing; the name says when they show (platform.rs, `painted_room`).
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Where the original picture sits in a painting, in the painting's pixels.
#[derive(Clone, Copy, Debug)]
pub struct Square {
    pub x: f32,
    pub y: f32,
    pub size: f32,
}

pub struct Painting {
    pub image: Image,
    pub square: Square,
}

pub fn decode_png(path: &Path) -> Result<Image, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or("too big")?];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width, info.height);
    let pixels = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => pixels.to_vec(),
        png::ColorType::Rgb => pixels.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => pixels.chunks(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Grayscale => pixels.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err("indexed PNG after expansion".into()),
    };
    Ok(Image { width: w, height: h, rgba })
}

/// The folder: [Remaster] Art in the settings if it says, else `art/hd` next to the program, else the
/// repository's `art/hd` when running from remaster/target/release (for working on the art).
pub fn folder(setting: Option<String>) -> Option<PathBuf> {
    if let Some(path) = setting.filter(|s| !s.trim().is_empty()) {
        return Some(PathBuf::from(path.trim()));
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let beside = dir.join("art").join("hd");
    if beside.is_dir() {
        return Some(beside);
    }
    let repo = dir.join("../../../art/hd");
    repo.is_dir().then_some(repo)
}

fn read_fits(dir: &Path) -> HashMap<String, Square> {
    let mut fits = HashMap::new();
    let Ok(text) = std::fs::read_to_string(dir.join("fit.txt")) else { return fits };
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let parts: Vec<&str> = line.split_whitespace().collect();
        if let [name, x, y, size] = parts[..] {
            if let (Ok(x), Ok(y), Ok(size)) = (x.parse(), y.parse(), size.parse()) {
                fits.insert(name.to_ascii_lowercase(), Square { x, y, size });
            }
        }
    }
    fits
}

/// layers.txt: which of the game's object sprites each layer paints, a line per layer,
/// `scene_00_coat.png  41` (the sprite number in hex, as object_sprite_list ($C5) holds it). A layer is
/// drawn while the game is drawing that sprite, and the game's own sprite is left out under it.
fn read_layer_sprites(dir: &Path) -> HashMap<String, u8> {
    let mut sprites = HashMap::new();
    let Ok(text) = std::fs::read_to_string(dir.join("layers.txt")) else { return sprites };
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if let [name, sprite] = line.split_whitespace().collect::<Vec<_>>()[..] {
            if let Ok(sprite) = u8::from_str_radix(sprite.trim_start_matches("0x").trim_start_matches('$'), 16) {
                sprites.insert(name.to_ascii_lowercase(), sprite);
            }
        }
    }
    sprites
}

/// When a layer is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shows {
    /// while the game draws this object sprite (the coat), which the layer stands in for
    Sprite(u8),
    /// while the room is in the state the game would show with this other picture (a door open)
    Door(u8),
}

/// A painted layer and when it shows.
pub struct Layer {
    pub shows: Shows,
    pub painting: Painting,
}

/// Every painting in the folder, by scene number. Layers (scene_NN_name.png) come back separately;
/// one that layers.txt doesn't give a sprite is left out, as there would be no telling when to show it.
pub fn load(dir: &Path) -> (HashMap<u8, Painting>, HashMap<u8, Vec<Layer>>) {
    let fits = read_fits(dir);
    let layer_sprites = read_layer_sprites(dir);
    let mut scenes = HashMap::new();
    let mut layers: HashMap<u8, Vec<Layer>> = HashMap::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return (scenes, layers) };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name.starts_with("fit_") {
            continue;
        }
        let Some(stem) = name.strip_prefix("scene_").and_then(|n| n.strip_suffix(".png")) else { continue };
        let (number, layer) = match stem.split_once('_') {
            Some((n, l)) => (n, Some(l.to_string())),
            None => (stem, None),
        };
        let Ok(scene) = u8::from_str_radix(number, 16) else { continue };
        match decode_png(&entry.path()) {
            Ok(image) => {
                let square = fits.get(&name).copied().unwrap_or(Square {
                    x: (image.width as f32 - image.height as f32) / 2.0,
                    y: 0.0,
                    size: image.height as f32,
                });
                let painting = Painting { image, square };
                match layer {
                    None => {
                        scenes.insert(scene, painting);
                    }
                    Some(layer) => {
                        let hex = |prefix: &str| layer.strip_prefix(prefix).and_then(|d| u8::from_str_radix(d, 16).ok());
                        let shows = match (hex("door_"), hex("obj_"), layer_sprites.get(&name)) {
                            (Some(door), _, _) => Some(Shows::Door(door)),
                            (None, Some(sprite), _) | (None, None, Some(&sprite)) => Some(Shows::Sprite(sprite)),
                            (None, None, None) => None,
                        };
                        match shows {
                            Some(shows) => layers.entry(scene).or_default().push(Layer { shows, painting }),
                            None => eprintln!("dejavu: art/hd/{name} has no line in layers.txt, so it isn't shown"),
                        }
                    }
                }
            }
            Err(e) => eprintln!("dejavu: art/hd/{name}: {e}"),
        }
    }
    if !scenes.is_empty() {
        println!("dejavu: {} remastered paintings from {}", scenes.len(), dir.display());
    }
    (scenes, layers)
}
