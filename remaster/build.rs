// Builds the game's C (../src) into this program. The list of files is read from the dv_core library
// in ../CMakeLists.txt, so the two builds can't drift apart; main.c comes too, with its main renamed
// dv_main, and platform_sdl.c stays out: src/platform.rs is this program's platform.
use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let cmake = std::fs::read_to_string(root.join("CMakeLists.txt")).expect("../CMakeLists.txt");
    let start = cmake.find("add_library(dv_core STATIC").expect("dv_core in CMakeLists.txt");
    let block = &cmake[start..start + cmake[start..].find(')').unwrap()];
    let sources: Vec<&str> = block.split_whitespace().filter(|w| w.ends_with(".c")).collect();
    assert!(sources.len() > 20, "dv_core's sources weren't found in CMakeLists.txt");

    // main.c first: on a GNU linker, a library only answers what the ones before it asked for.
    let mut app = cc::Build::new();
    app.include(root.join("src")).warnings(false).define("main", "dv_main");
    setup(&mut app);
    app.file(root.join("src/main.c"));
    app.file(root.join("remaster/c/scene_export.c"));
    println!("cargo:rerun-if-changed={}", root.join("remaster/c/scene_export.c").display());
    app.compile("dv_app");

    let mut core = cc::Build::new();
    core.include(root.join("src")).warnings(false);
    setup(&mut core);
    for source in &sources {
        core.file(root.join(source));
        println!("cargo:rerun-if-changed={}", root.join(source).display());
    }
    core.compile("dv_core");

    println!("cargo:rerun-if-changed={}", root.join("src/main.c").display());
    println!("cargo:rerun-if-changed={}", root.join("CMakeLists.txt").display());
    for header in std::fs::read_dir(root.join("src")).unwrap().flatten() {
        if header.path().extension().is_some_and(|e| e == "h") {
            println!("cargo:rerun-if-changed={}", header.path().display());
        }
    }
    if !cfg!(windows) {
        println!("cargo:rustc-link-lib=m");
    }
}

// The game's C uses GNU attributes and asm (src/coro.c's context switch), which MSVC's cl doesn't
// take, so on Windows it's built with clang, as the CMake build is, aimed at the MSVC target this
// program links with. clang finds the MSVC and Windows SDK headers through INCLUDE, which is set here
// from the Visual Studio that cc finds for cl.
fn setup(build: &mut cc::Build) {
    let target = std::env::var("TARGET").unwrap();
    if target.contains("windows-msvc") && std::env::var_os("CC").is_none() {
        if let Some(cl) = cc::windows_registry::find_tool(&target, "cl.exe") {
            for (key, value) in cl.get_envs() {
                if key == "INCLUDE" || key == "LIB" {
                    unsafe { std::env::set_var(key, value) };
                }
            }
        }
        build.compiler("clang");
    }
    build.flag("-std=c11");
}
