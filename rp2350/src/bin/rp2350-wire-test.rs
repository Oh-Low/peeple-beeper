//! Checks the wiring, without the pager.
#![cfg_attr(target_os = "none", no_std, no_main)]

use rp2350::Chip;

#[cfg(target_os = "none")]
rp2350::program!(run);

#[cfg(not(target_os = "none"))]
fn main() {
    let _ = run as fn(Chip) -> !;
    println!("This runs on the board. Build it with: make rp2350-wire-test");
}

/// The buzz says that the clocks run, so a blank screen after it is the screen's own fault.
fn run(mut chip: Chip) -> ! {
    rp2350::restart_any_time();
    chip.buzz_motor(150);
    board::wire_test(chip)
}
