//! The pager.
#![cfg_attr(target_os = "none", no_std, no_main)]

use beeper::Beeper;
use board::Board;
use chip::Slot;
use rp2350::Chip;

#[cfg(target_os = "none")]
rp2350::program!(run);

#[cfg(not(target_os = "none"))]
fn main() {
    let _ = run as fn(Chip) -> !;
    println!("This runs on the board. Build it with: make rp2350");
}

/// Too large for the stack.
static BEEPER: Slot<Beeper> = Slot::new(Beeper::new());

fn run(chip: Chip) -> ! {
    // SAFETY: this runs once, and nothing else uses it.
    let beeper = unsafe { BEEPER.get() };
    let mut board = Board::start(chip);
    loop {
        board.step(beeper);
        rp2350::restart_if_asked();
        // Nothing changes until the next thousandth of a second.
        chip::rest();
    }
}
