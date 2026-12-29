//! Counting steps, and pointing an arrow with the compass.

use crate::gps::Offset;
use crate::hal::{Accel, Heading};
use crate::util::elapsed;

/// Thousandths of a g. A step is a rise to this.
const STEP_HIGH: i64 = 1200;
/// It has to fall below this before the next.
const STEP_LOW: i64 = 1050;
const STEP_GAP_MS: u32 = 300;

pub struct StepCounter {
    ready: bool,
    last: Option<u32>,
}

impl StepCounter {
    pub const fn new() -> Self {
        StepCounter { ready: true, last: None }
    }

    /// True when this reading is a new step.
    pub fn step(&mut self, a: &Accel, now: u32) -> bool {
        let square = |v: i16| v as i64 * v as i64;
        let force = square(a.x) + square(a.y) + square(a.z);
        if a.motor {
            self.ready = false;
            return false;
        }
        if !self.ready {
            self.ready = force < STEP_LOW * STEP_LOW;
            return false;
        }
        if force < STEP_HIGH * STEP_HIGH {
            return false;
        }
        self.ready = false;
        if self.last.is_some_and(|at| elapsed(now, at) < STEP_GAP_MS) {
            return false;
        }
        self.last = Some(now);
        true
    }
}

/// The compass is wrong past this tilt.
const TILT_MAX_DEG: i32 = 20;
const SETTLE_MS: u32 = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pose {
    /// Not level, not still, or both.
    Moving { hold_flat: bool, hold_still: bool },
    /// Level and still, but not for long enough yet.
    Settling,
    /// Eighths of a turn clockwise from the top of the screen. `None` if there is no distance.
    Ready(Option<i32>),
}

/// The eighth of a turn nearest to a heading. 0 is north.
pub fn heading_octant(degrees: i32) -> i32 {
    (degrees.rem_euclid(360) + 22) / 45 % 8
}

/// `held_since` carries the wait from one call to the next.
pub fn pose(h: &Heading, to: Offset, now: u32, held_since: &mut Option<u32>) -> Pose {
    let hold_flat = h.tilt_deg > TILT_MAX_DEG;
    let hold_still = !h.still || h.motor;
    if hold_flat || hold_still {
        *held_since = None;
        return Pose::Moving { hold_flat, hold_still };
    }
    let since = *held_since.get_or_insert(now);
    if elapsed(now, since) < SETTLE_MS {
        return Pose::Settling;
    }
    Pose::Ready(to.octant().map(|o| (o - heading_octant(h.degrees)).rem_euclid(8)))
}
