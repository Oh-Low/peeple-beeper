//! Finds SDL2: `SDL_PREFIX` if set, then an installed one, then a copy in `build/sdl-prefix`.

use std::path::{Path, PathBuf};
use std::process::Command;

fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// SDL uses these. An installed copy that is a shared library brings them itself.
fn link_static(prefix: &Path) {
    println!("cargo:rustc-link-search=native={}", prefix.join("lib").display());
    println!("cargo:rustc-link-lib=static=SDL2");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    println!("cargo:rustc-link-lib=objc");
    for name in [
        "CoreAudio", "AudioToolbox", "CoreHaptics", "GameController", "ForceFeedback", "CoreVideo",
        "Cocoa", "Carbon", "IOKit", "QuartzCore", "Metal",
    ] {
        println!("cargo:rustc-link-lib=framework={name}");
    }
}

fn main() {
    println!("cargo:rerun-if-env-changed=SDL_PREFIX");
    println!("cargo:rerun-if-changed=build.rs");
    let copy = std::env::var_os("SDL_PREFIX").map(PathBuf::from);
    let installed = || {
        output("pkg-config", &["--libs", "sdl2"]).or_else(|| output("sdl2-config", &["--libs"]))
    };
    if let Some(prefix) = copy {
        return link_static(&prefix);
    }
    if let Some(flags) = installed() {
        for flag in flags.split_whitespace() {
            if let Some(dir) = flag.strip_prefix("-L") {
                println!("cargo:rustc-link-search=native={dir}");
            } else if let Some(name) = flag.strip_prefix("-l") {
                println!("cargo:rustc-link-lib={name}");
            }
        }
        return;
    }
    let prefix = std::fs::canonicalize("..").unwrap().join("build/sdl-prefix");
    if prefix.join("lib/libSDL2.a").exists() {
        return link_static(&prefix);
    }
    panic!("SDL2 was not found. Install it (on a Mac: brew install sdl2), or set SDL_PREFIX.");
}
