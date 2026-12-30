//! The time and date where the owner is, and how long the backlight stays on.

use super::chrome::Time;
use crate::gps::month_days;
use crate::hal::{Date, Hal, WallClock};
use crate::util::elapsed;

fn valid_date(d: &Date) -> bool {
    d.year != 0 && (1..=12).contains(&d.month) && (1..=31).contains(&d.day)
}

/// `zone` is in hours from GMT. There is no date without a time, since the zone can change it.
pub fn local(hal: &mut dyn Hal, zone: i8) -> WallClock {
    let clock = hal.clock();
    let Some((hour, minute)) = clock.time.filter(|&(h, m)| h < 24 && m < 60) else {
        return WallClock::default();
    };
    let hour = hour as i32 + zone as i32;
    let date = clock.date.filter(valid_date).map(|d| match hour {
        ..=-1 => day_before(d),
        24.. => day_after(d),
        _ => d,
    });
    WallClock { time: Some((hour.rem_euclid(24) as u8, minute)), date }
}

fn day_after(d: Date) -> Date {
    if (d.day as i32) < month_days(d.year as i32, d.month as i32) {
        Date { day: d.day + 1, ..d }
    } else if d.month < 12 {
        Date { month: d.month + 1, day: 1, ..d }
    } else {
        Date { year: d.year + 1, month: 1, day: 1 }
    }
}

fn day_before(d: Date) -> Date {
    let (year, month) = match d {
        Date { day: 2.., .. } => return Date { day: d.day - 1, ..d },
        Date { month: 2.., .. } => (d.year, d.month - 1),
        _ => (d.year - 1, 12),
    };
    Date { year, month, day: month_days(year as i32, month as i32) as u8 }
}

/// When something happened, for the owner to read.
#[derive(Clone, Copy)]
pub struct Stamp {
    pub time: Time,
    pub month_day: Option<(u8, u8)>,
}

impl Stamp {
    pub const UNKNOWN: Stamp = Stamp { time: None, month_day: None };

    pub fn now(hal: &mut dyn Hal, zone: i8) -> Stamp {
        let clock = local(hal, zone);
        Stamp { time: clock.time, month_day: clock.date.map(|d| (d.month, d.day)) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum LightMode {
    Off,
    HalfMinute,
    Minute,
    FiveMinutes,
    On,
}

impl LightMode {
    const ALL: [LightMode; 5] = [
        LightMode::Off,
        LightMode::HalfMinute,
        LightMode::Minute,
        LightMode::FiveMinutes,
        LightMode::On,
    ];

    /// Anything unknown is always on.
    pub fn from_saved(n: u8) -> LightMode {
        *Self::ALL.get(n as usize).unwrap_or(&LightMode::On)
    }

    pub fn turned(self, dir: i32) -> LightMode {
        Self::ALL[(self as i32 + dir).rem_euclid(5) as usize]
    }

    pub fn label(self) -> &'static str {
        ["off", "30s", "1m", "5m", "on"][self as usize]
    }

    /// How long it stays on after a touch.
    fn window_ms(self) -> Option<u32> {
        match self {
            LightMode::HalfMinute => Some(30_000),
            LightMode::Minute => Some(60_000),
            LightMode::FiveMinutes => Some(300_000),
            LightMode::Off | LightMode::On => None,
        }
    }
}

/// In percent.
const BRIGHT_AT_FIRST: u8 = 50;
/// The screen can still be read at both ends, and it has no more steps above the last.
const CONTRASTS: core::ops::RangeInclusive<i8> = -20..=11;

pub struct Light {
    pub mode: LightMode,
    /// In percent, as it looks. Never 0, since `mode` has an off.
    pub bright: u8,
    /// In steps from the usual.
    pub contrast: i8,
    /// Lit until some time after this.
    lit: Option<u32>,
}

impl Light {
    pub const fn new() -> Self {
        Light { mode: LightMode::On, bright: BRIGHT_AT_FIRST, contrast: 0, lit: None }
    }

    /// Stops at both ends.
    pub fn turn_bright(&mut self, dir: i32) {
        self.bright = (self.bright as i32 + dir).clamp(1, 100) as u8;
    }

    /// Anything out of range is as it was at first.
    pub fn load_bright(&mut self, saved: Option<u8>) {
        self.bright = saved.filter(|n| (1..=100).contains(n)).unwrap_or(BRIGHT_AT_FIRST);
    }

    pub fn turn_contrast(&mut self, dir: i32) {
        let turned = self.contrast as i32 + dir;
        self.contrast = turned.clamp(*CONTRASTS.start() as i32, *CONTRASTS.end() as i32) as i8;
    }

    pub fn load_contrast(&mut self, saved: i8) {
        self.contrast = if CONTRASTS.contains(&saved) { saved } else { 0 };
    }

    /// The pager was touched, or something arrived.
    pub fn wake(&mut self, hal: &mut dyn Hal) {
        self.lit = self.mode.window_ms().map(|_| hal.now());
        hal.contrast(self.contrast);
        hal.brightness(self.bright);
        hal.backlight(self.mode != LightMode::Off);
    }

    /// Keeps it lit without a touch.
    pub fn hold(&mut self, now: u32) {
        self.lit = self.lit.map(|_| now);
    }

    pub fn tick(&mut self, hal: &mut dyn Hal) {
        let over = |since| elapsed(hal.now(), since) >= self.mode.window_ms().unwrap_or(0);
        if self.lit.is_some_and(over) {
            self.lit = None;
            hal.backlight(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_turn_over() {
        let date = |year, month, day| Date { year, month, day };
        for (a, b) in [
            (date(2026, 12, 31), date(2027, 1, 1)),
            (date(2028, 2, 28), date(2028, 2, 29)),
            (date(2027, 2, 28), date(2027, 3, 1)),
            (date(2027, 6, 14), date(2027, 6, 15)),
        ] {
            assert_eq!(day_after(a), b);
            assert_eq!(day_before(b), a);
        }
    }
}
