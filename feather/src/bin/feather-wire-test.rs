//! Checks the wiring, without the pager.
#![cfg_attr(target_os = "none", no_std, no_main)]

use feather::Chip;

#[cfg(target_os = "none")]
feather::program!(run);

#[cfg(not(target_os = "none"))]
fn main() {
    let _ = run as fn(Chip) -> !;
    println!("This runs on the board. Build it with: make feather-wire-test");
}

fn run(chip: Chip) -> ! {
    board::wire_test(chip)
}
