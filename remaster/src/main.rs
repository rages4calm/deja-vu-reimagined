//! Deja Vu, the same C game as ../src, in a window drawn by wgpu (src/gpu.rs) instead of SDL2.
//! main.c does everything it always did — the ROM, the settings, the saves, the frame loop — and
//! src/platform.rs answers its src/platform.h.
mod art;
mod audio;
mod control;
mod export;
mod ffi;
mod font;
mod gamestate;
mod gpu;
mod keys;
mod layout;
mod looks;
mod platform;
mod tour;
mod ui;

use std::ffi::CString;
use std::os::raw::c_char;

fn main() {
    let raw: Vec<String> = std::env::args().collect();
    if raw.iter().any(|a| a == "--export-scenes") {
        std::process::exit(export::run(&raw));
    }
    let args: Vec<CString> = std::env::args_os()
        .map(|a| CString::new(a.to_string_lossy().into_owned()).unwrap_or_default())
        .collect();
    let mut argv: Vec<*mut c_char> = args.iter().map(|a| a.as_ptr() as *mut c_char).collect();
    argv.push(std::ptr::null_mut());
    let status = unsafe { ffi::dv_main((argv.len() - 1) as i32, argv.as_mut_ptr()) };
    std::process::exit(status);
}
