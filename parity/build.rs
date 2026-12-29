//! Builds the last C version, taken from this repository's own history.

use std::path::{Path, PathBuf};
use std::process::Command;

const C_VERSION: &str = "4b3aea4";

fn run(command: &mut Command) {
    let status = command.status().unwrap_or_else(|e| panic!("{command:?}: {e}"));
    assert!(status.success(), "{command:?} failed");
}

fn sources(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    files.retain(|p| p.extension().is_some_and(|e| e == "c"));
    files.sort();
    files
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/driver.c");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let c = out.join("c");
    std::fs::create_dir_all(&c).unwrap();
    let tar = out.join("c.tar");
    run(Command::new("git").current_dir("..").args(["archive", "-o"]).arg(&tar).args([
        C_VERSION,
        "firmware",
        "hal",
        "bench",
    ]));
    run(Command::new("tar").arg("-xf").arg(&tar).arg("-C").arg(&c));

    let mut files = sources(&c.join("firmware/src"));
    files.extend(sources(&c.join("firmware/art")));
    files.extend(["hal/ram/emu_hal.c", "bench/mesh.c", "bench/seed.c"].map(|f| c.join(f)));
    files.push("src/driver.c".into());
    let objects: Vec<_> = files
        .iter()
        .map(|file| {
            let object = out.join(file.file_name().unwrap()).with_extension("o");
            let mut cc = Command::new("cc");
            cc.args(["-std=c11", "-O2", "-c"]).arg(file).arg("-o").arg(&object);
            for dir in ["firmware/include", "hal", "hal/ram", "bench"] {
                cc.arg("-I").arg(c.join(dir));
            }
            run(&mut cc);
            object
        })
        .collect();
    let library = out.join("libbeeperc.a");
    let _ = std::fs::remove_file(&library);
    run(Command::new("ar").arg("rcs").arg(&library).args(&objects));
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=beeperc");
}
