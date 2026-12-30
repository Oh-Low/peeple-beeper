//! The wire test's third page. It walks through six steps, then lists what the sensors read, to work
//! out how each one sits on the board and what the board's own metal does to the compass.

use crate::machine::Machine;
use crate::motion::{Motion, ONE_G};
use crate::port::Port;
use crate::wire_test::Page;
use beeper::util::elapsed;

type Reading = [i32; 3];

/// Pressing the knob shakes the pager, so it waits this long before it looks.
const SETTLE_MS: u32 = 1000;
const LOOK_MS: u32 = 30;
const LOOKS: i32 = 32;
/// The tilt readings of one step may differ by this much, about a tenth of a g.
const SHAKE: i32 = ONE_G / 10;

const STEPS: [[&str; 2]; 6] = [
    ["LAY IT FLAT", "SCREEN UP"],
    ["STAND IT UP", "ON ITS BOTTOM EDGE"],
    ["STAND IT UP", "ON ITS RIGHT EDGE"],
    ["KEEP IT FLAT AND TURN IT", "SLOWLY, TWO FULL CIRCLES"],
    ["LAY IT FLAT", "TOP EDGE TO NORTH"],
    ["LAY IT FLAT", "TOP EDGE TO EAST"],
];
const CIRCLES: usize = 3;
const DONE: usize = STEPS.len();

/// The looks of one step so far.
struct Taking {
    since: u32,
    looks: i32,
    tilt: Reading,
    compass: Reading,
    low: Reading,
    high: Reading,
}

#[derive(Default)]
pub(crate) struct Calibration {
    pub step: usize,
    taking: Option<Taking>,
    looked_at: u32,
    trouble: Option<&'static str>,
    /// What each step read. The one for the circles is not used.
    pub tilts: [Reading; DONE],
    pub compasses: [Reading; DONE],
    /// The least and the most of the compass's X and Y, over the circles.
    pub circles: Option<[(i32, i32); 2]>,
}

impl Calibration {
    /// Returns whether to turn the page.
    pub fn press(&mut self, now: u32) -> bool {
        self.trouble = None;
        match self.step {
            DONE => return true,
            CIRCLES if self.circles.is_none() => self.trouble = Some("NOTHING YET"),
            CIRCLES => self.step += 1,
            _ if self.taking.is_none() => {
                self.taking = Some(Taking {
                    since: now,
                    looks: 0,
                    tilt: [0; 3],
                    compass: [0; 3],
                    low: [i32::MAX; 3],
                    high: [i32::MIN; 3],
                });
            }
            _ => {}
        }
        false
    }

    /// One step back. Returns whether to leave the page.
    pub fn back(&mut self) -> bool {
        self.trouble = None;
        if self.taking.take().is_some() {
            return false;
        }
        let leave = self.step == 0;
        self.step = self.step.saturating_sub(1);
        if self.step == CIRCLES {
            self.circles = None;
        }
        leave
    }

    pub fn tick<P: Port>(&mut self, m: &mut Machine<P>, motion: &Motion) {
        let now = m.now();
        if elapsed(now, self.looked_at) < LOOK_MS {
            return;
        }
        if self.step == CIRCLES {
            self.looked_at = now;
            self.follow_circles(motion.tilt(m), motion.compass(m));
        } else if self
            .taking
            .as_ref()
            .is_some_and(|t| elapsed(now, t.since) >= SETTLE_MS)
        {
            self.looked_at = now;
            self.look(motion.tilt(m), motion.compass(m));
        }
    }

    fn follow_circles(&mut self, tilt: Option<Reading>, compass: Option<Reading>) {
        self.trouble = match (tilt, compass) {
            (Some(tilt), Some([x, y, _])) => {
                if is_near(tilt, self.tilts[0]) {
                    let had = self.circles.unwrap_or([(x, x), (y, y)]);
                    let wider = |(low, high): (i32, i32), n: i32| (low.min(n), high.max(n));
                    self.circles = Some([wider(had[0], x), wider(had[1], y)]);
                    None
                } else {
                    Some("NOT FLAT")
                }
            }
            _ => Some("NO ANSWER"),
        };
    }

    fn look(&mut self, tilt: Option<Reading>, compass: Option<Reading>) {
        let Some(t) = &mut self.taking else { return };
        let (Some(tilt), Some(compass)) = (tilt, compass) else {
            self.taking = None;
            self.trouble = Some("NO ANSWER");
            return;
        };
        for i in 0..3 {
            t.tilt[i] += tilt[i];
            t.compass[i] += compass[i];
            t.low[i] = t.low[i].min(tilt[i]);
            t.high[i] = t.high[i].max(tilt[i]);
        }
        t.looks += 1;
        if (0..3).any(|i| t.high[i] - t.low[i] > SHAKE) {
            self.taking = None;
            self.trouble = Some("IT MOVED. TRY AGAIN");
        } else if t.looks == LOOKS {
            self.tilts[self.step] = t.tilt.map(|n| n / LOOKS);
            self.compasses[self.step] = t.compass.map(|n| n / LOOKS);
            self.taking = None;
            self.step += 1;
        }
    }

    pub fn draw(&self, page: &mut Page) {
        if self.step == DONE {
            return self.draw_results(page);
        }
        page.row(format_args!("CALIBRATE {}/{DONE}", self.step + 1));
        for line in STEPS[self.step] {
            page.row(format_args!("{line}"));
        }
        match (self.trouble, &self.circles) {
            (Some(trouble), _) => page.row(format_args!("{trouble}")),
            (None, _) if self.taking.is_some() => page.row(format_args!("HOLD STILL...")),
            // Both stop growing once it has been all the way around.
            (None, Some([x, y])) if self.step == CIRCLES => {
                page.row(format_args!("X {}  Y {}", x.1 - x.0, y.1 - y.0));
            }
            _ => page.row(format_args!("")),
        }
        page.row(format_args!(""));
        let press = if self.step == CIRCLES { "DONE" } else { "READ" };
        page.row(format_args!("KNOB: {press}  BACK: UNDO"));
    }

    fn draw_results(&self, page: &mut Page) {
        for (name, step) in [("FLAT", 0), ("BOTTOM", 1), ("RIGHT", 2)] {
            let [x, y, z] = self.tilts[step].map(|n| n * 1000 / ONE_G);
            page.row(format_args!("{name} {x} {y} {z}"));
        }
        if let Some([x, y]) = self.circles {
            page.row(format_args!("TURN {} {} {} {}", x.0, x.1, y.0, y.1));
        }
        for (name, step) in [("NORTH", 4), ("EAST", 5)] {
            let [x, y, z] = self.compasses[step];
            page.row(format_args!("{name} {x} {y} {z}"));
        }
    }
}

/// Whether two tilts are within about 15 degrees of each other.
fn is_near(a: Reading, b: Reading) -> bool {
    let times = |a: Reading, b: Reading| {
        (0..3)
            .map(|i| (a[i] / 16 * (b[i] / 16)) as i64)
            .sum::<i64>()
    };
    let both = times(a, b);
    // The square of the cosine of 15 degrees is 0.933.
    both > 0 && both * both / 933 >= times(a, a) * times(b, b) / 1000
}
