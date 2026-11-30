//! How the frame can be shown: the built-in filters (shaders/present.wgsl) and any RetroArch slang
//! presets (.slangp) in a `shaders` folder next to the program, run by librashader. dejavu.ini's
//! [Remaster] section names the one to start with (`Shader = crt`, or a preset's file name), and F2
//! walks through them all (Shift+F2 backwards).
use std::path::{Path, PathBuf};

use crate::gpu;

pub enum Kind {
    Builtin(u32),
    Preset(PathBuf),
}

pub struct Look {
    pub name: String,
    pub kind: Kind,
}

impl Look {
    pub fn matches(&self, wanted: &str) -> bool {
        let wanted = wanted.trim().to_ascii_lowercase();
        if self.name.to_ascii_lowercase() == wanted {
            return true;
        }
        match &self.kind {
            Kind::Preset(path) => {
                let file = path.file_name().map(|f| f.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                file == wanted || path.to_string_lossy().to_ascii_lowercase().ends_with(&wanted)
            }
            Kind::Builtin(_) => false,
        }
    }
}

fn program_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default()
}

/// The built-ins first, then every .slangp under shaders/ (any depth), by path.
pub fn list() -> Vec<Look> {
    let mut looks = vec![
        Look { name: "nearest".into(), kind: Kind::Builtin(gpu::BUILTIN_NEAREST) },
        Look { name: "sharp".into(), kind: Kind::Builtin(gpu::BUILTIN_SHARP) },
        Look { name: "crt".into(), kind: Kind::Builtin(gpu::BUILTIN_CRT) },
        Look { name: "lcd".into(), kind: Kind::Builtin(gpu::BUILTIN_LCD) },
    ];
    let root = program_dir().join("shaders");
    let mut presets = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("slangp")) {
                presets.push(path);
            }
        }
    }
    presets.sort();
    for path in presets {
        let name = path.strip_prefix(&root).unwrap_or(&path).with_extension("").to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/");
        looks.push(Look { name, kind: Kind::Preset(path) });
    }
    looks
}

/// The [Remaster] Shader setting, from the same settings file main.c reads: --config's, or else
/// dejavu.user.ini or dejavu.ini next to the program. "sharp" if none says.
pub fn wanted() -> String {
    setting("Shader").unwrap_or_else(|| "sharp".into())
}

/// A [Remaster] setting from the settings file, if it's there.
pub fn setting(key_wanted: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    let dir = program_dir();
    let path = args
        .iter()
        .position(|a| a == "--config")
        .and_then(|i| args.get(i + 1).map(PathBuf::from))
        .or_else(|| Some(dir.join("dejavu.user.ini")).filter(|p| p.exists()))
        .unwrap_or_else(|| dir.join("dejavu.ini"));
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut section = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.trim().to_ascii_lowercase();
        } else if let Some((key, value)) = line.split_once('=') {
            if section == "remaster" && key.trim().eq_ignore_ascii_case(key_wanted) {
                return Some(value.trim().to_string());
            }
        }
    }
    None
}
