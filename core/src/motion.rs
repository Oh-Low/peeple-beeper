//! Counting steps, pointing an arrow with the compass, and telling which edge is up.

use crate::canvas::Edge;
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

/// Thousandths of a g along an edge before it can count as up. This is 30 degrees from flat.
const UP_MIN: i32 = 500;
/// How long the pager has to be held a new way before the screen turns.
const UP_MS: u32 = 300;

/// Which edge of the pager is up.
pub struct Upright {
    pub edge: Edge,
    /// Another edge that has been up, and since when.
    next: Option<(Edge, u32)>,
}

impl Upright {
    pub const fn new() -> Self {
        Upright { edge: Edge::Top, next: None }
    }

    pub fn read(&mut self, a: &Accel, now: u32) {
        if a.motor {
            return;
        }
        let edge = self.nearest(a);
        if edge == self.edge {
            self.next = None;
            return;
        }
        match self.next {
            Some((next, since)) if next == edge => {
                if elapsed(now, since) >= UP_MS {
                    self.edge = edge;
                    self.next = None;
                }
            }
            _ => self.next = Some((edge, now)),
        }
    }

    /// Lying flat, or near a corner, nothing changes.
    fn nearest(&self, a: &Accel) -> Edge {
        let (x, y) = (a.x as i32, a.y as i32);
        let clear = |this: i32, other: i32| this >= UP_MIN && this * 2 > other * 3;
        if clear(x.abs(), y.abs()) {
            if x < 0 { Edge::Left } else { Edge::Right }
        } else if clear(y.abs(), x.abs()) {
            Edge::Top
        } else {
            self.edge
        }
    }
}

/// The heading of the edge that is up. The compass gives that of the top edge.
pub fn heading_of(up: Edge, degrees: i32) -> i32 {
    match up {
        Edge::Top => degrees,
        Edge::Left => degrees - 90,
        Edge::Right => degrees + 90,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_turns_once_held_and_stays_when_laid_flat() {
        let mut up = Upright::new();
        let mut now = 0;
        let mut hold = |x, y, z, ms: u32| {
            for _ in 0..ms / 40 {
                now += 40;
                up.read(&Accel { x, y, z, motor: false }, now);
            }
            up.edge
        };
        // Right edge down, but only for a moment.
        assert_eq!(hold(-900, 0, 400, 200), Edge::Top);
        assert_eq!(hold(0, 900, 400, 200), Edge::Top);
        assert_eq!(hold(-900, 0, 400, 400), Edge::Left);
        assert_eq!(hold(0, 0, 1000, 2000), Edge::Left);
        // Halfway between the two.
        assert_eq!(hold(-600, 600, 500, 2000), Edge::Left);
        assert_eq!(hold(900, 0, 400, 400), Edge::Right);
        assert_eq!(hold(100, 800, 500, 400), Edge::Top);
    }
}
