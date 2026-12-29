fn main() {
    println!("cargo:rerun-if-changed=memory.ld");
    println!("cargo:rerun-if-changed=../chip/link.ld");
    println!("cargo:rerun-if-changed=../chip/src/start.s");
    // On a computer this is only checked, and links like any other program.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("none") {
        let here = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        // Without this the linker adds its own notes to the front, below where the program starts.
        println!("cargo:rustc-link-arg-bins=--nmagic");
        println!("cargo:rustc-link-arg-bins=-L{here}/../chip");
        println!("cargo:rustc-link-arg-bins=-T{here}/memory.ld");
    }
}
