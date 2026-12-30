//! What each mascot has done, today and in all, and how close a friend it is. Steps are in
//! [`super::steps`].

use super::steps::Pace;
use crate::mascots;
use crate::util::elapsed;

/// These numbers are the order they are saved in.
#[derive(Clone, Copy)]
pub enum Stat {
    Beeps,
    OutsideMinutes,
    Tracked,
    /// Messages cleared, and how long they all took. Together they give the average.
    Cleared,
    ClearSeconds,
    Fish,
    Carrots,
}

pub const STATS: usize = 7;
pub type Counts = [[u32; STATS]; mascots::COUNT];

/// Friendship is kept in minutes, since it loses a point an hour.
const POINT: u16 = 60;
pub const BEST_FRIEND: u16 = 100 * POINT;
const MINUTE_MS: u32 = 60_000;
/// Points for each thing done together.
pub const FOR_BEEP: u16 = 5;
pub const FOR_GAME: u16 = 5;
pub const FOR_TRACK: u16 = 20;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Tallies {
    pub ever: Counts,
    pub today: Counts,
    pub friendship: [u16; mascots::COUNT],
}

impl Tallies {
    pub const ZERO: Tallies = Tallies {
        ever: [[0; STATS]; mascots::COUNT],
        today: [[0; STATS]; mascots::COUNT],
        friendship: [0; mascots::COUNT],
    };
}

pub struct Stats {
    pub live: Tallies,
    /// What is written to memory. It trails the live counts, as with steps.
    pub saved: Tallies,
    pace: Pace,
    faded_at: Option<u32>,
}

impl Stats {
    pub const fn new() -> Self {
        Stats { live: Tallies::ZERO, saved: Tallies::ZERO, pace: Pace::new(), faded_at: None }
    }

    pub fn load(&mut self, tallies: &Tallies) {
        self.live = *tallies;
        self.saved = *tallies;
    }

    pub fn add(&mut self, now: u32, mascot: usize, stat: Stat, n: u32) {
        for counts in [&mut self.live.ever, &mut self.live.today] {
            let count = &mut counts[mascot][stat as usize];
            *count = count.saturating_add(n);
        }
        self.pace.touch(now);
    }

    pub fn befriend(&mut self, now: u32, mascot: usize, points: u16) {
        let level = &mut self.live.friendship[mascot];
        *level = level.saturating_add(points * POINT).min(BEST_FRIEND);
        self.pace.touch(now);
    }

    pub fn tick(&mut self, now: u32, new_day: bool) {
        let minutes = elapsed(now, *self.faded_at.get_or_insert(now)) / MINUTE_MS;
        if minutes > 0 {
            self.faded_at = self.faded_at.map(|at| at.wrapping_add(minutes * MINUTE_MS));
            for level in &mut self.live.friendship {
                *level = level.saturating_sub(minutes.min(BEST_FRIEND as u32) as u16);
            }
        }
        if new_day {
            self.live.today = Tallies::ZERO.today;
            self.saved.today = Tallies::ZERO.today;
            // Fading alone is not worth a write, but there is one now anyway.
            self.saved.friendship = self.live.friendship;
        }
        if self.pace.due(now) {
            self.saved = self.live;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friendship_fills_up_and_fades() {
        const HOUR_MS: u32 = 60 * MINUTE_MS;
        let mut stats = Stats::new();
        stats.tick(0, false);
        (0..50).for_each(|_| stats.befriend(0, 2, FOR_GAME));
        assert_eq!(stats.live.friendship[2], BEST_FRIEND);
        for minute in 1..=600 {
            stats.tick(minute * MINUTE_MS, false);
        }
        assert_eq!(stats.live.friendship[2], 90 * POINT);
        // One long gap is the same as many short ones, and it stops at nothing.
        stats.tick(20 * HOUR_MS, false);
        assert_eq!(stats.live.friendship[2], 80 * POINT);
        stats.tick(200 * HOUR_MS, false);
        assert_eq!(stats.live.friendship[2], 0);
    }

    #[test]
    fn a_new_day_clears_only_today() {
        let mut stats = Stats::new();
        stats.add(0, 1, Stat::Fish, 3);
        stats.tick(40_000, false);
        stats.tick(41_000, true);
        for tallies in [&stats.live, &stats.saved] {
            assert_eq!(tallies.ever[1][Stat::Fish as usize], 3);
            assert_eq!(tallies.today, Tallies::ZERO.today);
        }
    }
}
