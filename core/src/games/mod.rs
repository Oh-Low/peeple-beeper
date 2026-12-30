//! The games on the Beeple page, and the song maker.

pub mod farming;
pub mod fishing;
pub mod music;
mod panel;
pub mod pond;
mod sign;
pub mod speed_lock;

/// Games move in steps of this long, however often the screen is drawn.
const STEP_MS: u32 = 20;
/// Sending on the radio can hold up a frame. The game does not then play all the lost time.
const STEPS_MAX: u32 = 5;
/// Positions are whole numbers of this fraction of a pixel.
const PX: i32 = 256;

/// Pixels a second to distance per step.
const fn per_step(px_per_s: i32) -> i32 {
    px_per_s * PX * STEP_MS as i32 / 1000
}

/// How many steps to play now. Moves `at` past the ones that have gone by.
fn steps_due(at: &mut u32, now: u32) -> u32 {
    let steps = crate::util::elapsed(now, *at) / STEP_MS;
    *at = at.wrapping_add(steps * STEP_MS);
    steps.min(STEPS_MAX)
}
