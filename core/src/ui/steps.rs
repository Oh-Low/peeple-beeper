//! Steps walked with each mascot, today and in all.

use super::clock::local;
use crate::hal::{Accel, Hal};
use crate::mascots;
use crate::motion::StepCounter;
use crate::util::elapsed;

const SAMPLE_MS: u32 = 40;
/// Saving wears the memory. New steps wait until the pager has been still for this long, and two
/// saves are at least `SAVE_GAP_MS` apart. A walk with no pause is saved that often too.
const QUIET_MS: u32 = 30_000;
const SAVE_GAP_MS: u32 = 15 * 60 * 1000;

/// Says when new counts should be saved.
pub struct Pace {
    saved_at: Option<u32>,
    last: u32,
    /// Since when there has been something to save.
    since: Option<u32>,
}

impl Pace {
    pub const fn new() -> Self {
        Pace { saved_at: None, last: 0, since: None }
    }

    /// Something was counted.
    pub fn touch(&mut self, now: u32) {
        self.last = now;
        self.since.get_or_insert(now);
    }

    /// True once each time there should be a save.
    pub fn due(&mut self, now: u32) -> bool {
        let Some(since) = self.since else { return false };
        let quiet = elapsed(now, self.last) >= QUIET_MS;
        let long = elapsed(now, since) >= SAVE_GAP_MS;
        let rested = self.saved_at.is_none_or(|at| elapsed(now, at) >= SAVE_GAP_MS);
        let due = rested && (quiet || long);
        if due {
            self.saved_at = Some(now);
            self.since = None;
        }
        due
    }
}

/// Which day the count for today belongs to. Year 0 means the date has never been known, and then
/// a day ends when the time of day goes backwards.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Day {
    pub known: bool,
    pub minute: u16,
    pub zone: i8,
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Tally {
    pub ever: [u32; mascots::COUNT],
    pub today: [u32; mascots::COUNT],
    pub day: Day,
}

impl Tally {
    const ZERO: Tally = Tally {
        ever: [0; mascots::COUNT],
        today: [0; mascots::COUNT],
        day: Day { known: false, minute: 0, zone: 0, year: 0, month: 0, day: 0 },
    };
}

pub struct Steps {
    pub live: Tally,
    /// What is written to memory. It trails the live count.
    pub saved: Tally,
    pace: Pace,
    /// A new day began during this step.
    pub new_day: bool,
    sampled: Option<u32>,
    counter: StepCounter,
}

impl Steps {
    pub const fn new() -> Self {
        Steps {
            live: Tally::ZERO,
            saved: Tally::ZERO,
            pace: Pace::new(),
            new_day: false,
            sampled: None,
            counter: StepCounter::new(),
        }
    }

    pub fn load(&mut self, tally: Tally) {
        self.live = tally;
        self.saved = tally;
    }

    /// Returns the reading, when it takes one.
    pub fn tick(&mut self, hal: &mut dyn Hal, zone: i8, mascot: usize) -> Option<Accel> {
        let mut accel = None;
        let now = hal.now();
        self.new_day = self.turn_day(hal, zone);
        if self.sampled.is_none_or(|at| elapsed(now, at) >= SAMPLE_MS) {
            self.sampled = Some(now);
            accel = hal.accel();
            if accel.is_some_and(|a| self.counter.step(&a, now)) {
                for count in [&mut self.live.ever[mascot], &mut self.live.today[mascot]] {
                    *count = count.saturating_add(1);
                }
                self.pace.touch(now);
            }
        }
        if self.pace.due(now) {
            self.saved = self.live;
        }
        accel
    }

    /// Returns whether a new day began.
    fn turn_day(&mut self, hal: &mut dyn Hal, zone: i8) -> bool {
        let clock = local(hal, zone);
        let Some((hour, minute)) = clock.time else { return false };
        let minute = hour as u16 * 60 + minute as u16;
        let before = self.live.day;
        let mut day = Day { known: true, minute, zone, ..before };
        if let Some(d) = clock.date {
            (day.year, day.month, day.day) = (d.year, d.month, d.day);
        }
        self.live.day = day;

        let date = |d: &Day| (d.year, d.month, d.day);
        let over = if before.year != 0 {
            date(&day) != date(&before)
        } else {
            clock.date.is_none() && before.known && before.zone == zone && minute < before.minute
        };
        if over {
            self.live.today = Tally::ZERO.today;
            self.saved.today = Tally::ZERO.today;
        }
        if over || clock.date.is_some() && date(&day) != date(&self.saved.day) {
            self.saved.day = day;
        }
        over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_is_saved_once_the_walk_pauses() {
        let mut pace = Pace::new();
        pace.touch(1000);
        pace.touch(5000);
        assert!(!pace.due(20_000));
        assert!(pace.due(35_000));
        assert!(!pace.due(36_000));
        // The next one waits, however still it is.
        pace.touch(40_000);
        assert!(!pace.due(100_000));
        assert!(pace.due(35_000 + SAVE_GAP_MS));
    }
}
