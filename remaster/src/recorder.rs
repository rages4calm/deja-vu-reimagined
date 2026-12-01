//! DV_RECORD=FILE.mp4: every frame the window draws, sent to ffmpeg (on the PATH) as it's drawn, for
//! footage of a scripted run (with DV_FAST=1, DV_SIZE=1920x1080 and DV_CONTROL). The game's sound is
//! written alongside with --audio-wav, frame for frame, and joined to the video afterwards. The NES's
//! frame rate, 60.0988 a second, is the video's, so the two stay in step. Never for play.
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

static RECORDER: Mutex<Option<(Child, u32, u32)>> = Mutex::new(None);

const W: u32 = 1920;
const H: u32 = 1080;

/// The frame at exactly W x H (the window's size can change while it's hidden), bilinear.
fn fit(shot: &crate::gpu::Shot) -> std::borrow::Cow<'_, [u8]> {
    if (shot.width, shot.height) == (W, H) {
        return std::borrow::Cow::Borrowed(&shot.rgb);
    }
    let (sw, sh) = (shot.width as usize, shot.height as usize);
    let mut out = vec![0u8; (W * H * 3) as usize];
    let xs: Vec<(usize, usize, f32)> = (0..W as usize)
        .map(|x| {
            let f = ((x as f32 + 0.5) * sw as f32 / W as f32 - 0.5).max(0.0);
            let i = (f as usize).min(sw - 1);
            (i, (i + 1).min(sw - 1), f - i as f32)
        })
        .collect();
    for y in 0..H as usize {
        let f = ((y as f32 + 0.5) * sh as f32 / H as f32 - 0.5).max(0.0);
        let (j0, t) = ((f as usize).min(sh - 1), f - (f as usize).min(sh - 1) as f32);
        let j1 = (j0 + 1).min(sh - 1);
        let (r0, r1) = (&shot.rgb[j0 * sw * 3..], &shot.rgb[j1 * sw * 3..]);
        let row = &mut out[y * W as usize * 3..];
        for (x, &(i0, i1, u)) in xs.iter().enumerate() {
            for c in 0..3 {
                let top = r0[i0 * 3 + c] as f32 * (1.0 - u) + r0[i1 * 3 + c] as f32 * u;
                let bot = r1[i0 * 3 + c] as f32 * (1.0 - u) + r1[i1 * 3 + c] as f32 * u;
                row[x * 3 + c] = (top * (1.0 - t) + bot * t + 0.5) as u8;
            }
        }
    }
    std::borrow::Cow::Owned(out)
}

pub fn active() -> bool {
    std::env::var_os("DV_RECORD").is_some()
}

pub fn frame(shot: &crate::gpu::Shot) {
    let Ok(mut r) = RECORDER.lock() else { return };
    if r.is_none() {
        let out = std::env::var("DV_RECORD").unwrap_or_default();
        let size = format!("{W}x{H}");
        let child = Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &size, "-framerate", "60.0988", "-i", "-"])
            .args(["-c:v", "libx264", "-preset", "medium", "-crf", "12", "-pix_fmt", "yuv420p", &out])
            .stdin(Stdio::piped())
            .spawn();
        match child {
            Ok(c) => *r = Some((c, W, H)),
            Err(e) => {
                eprintln!("dejavu: can't start ffmpeg to record: {e}");
                return;
            }
        }
    }
    if let Some((child, _, _)) = r.as_mut() {
        if let Some(stdin) = child.stdin.as_mut() {
            let _ = stdin.write_all(&fit(shot));
        }
    }
}

/// Closes the video so ffmpeg finishes the file.
pub fn finish() {
    if let Ok(mut r) = RECORDER.lock() {
        if let Some((mut child, _, _)) = r.take() {
            drop(child.stdin.take());
            let _ = child.wait();
        }
    }
}
