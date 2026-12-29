//! How full the battery is, from its voltage.

use crate::machine::Machine;
use crate::port::Port;
use beeper::hal::Battery;
use beeper::util::elapsed;

const EVERY_MS: u32 = 1000;
const KEPT: usize = 30;
/// Below this there is no battery, only USB.
const PRESENT_MV: i32 = 3000;

/// Thousandths of a volt, and how full that is.
const CURVE: [(i32, i32); 13] = [
    (3400, 0),
    (3650, 5),
    (3730, 10),
    (3770, 20),
    (3790, 30),
    (3800, 40),
    (3820, 50),
    (3870, 60),
    (3920, 70),
    (4000, 80),
    (4110, 90),
    (4150, 95),
    (4200, 100),
];

pub(crate) struct Gauge {
    kept: [i32; KEPT],
    count: usize,
    at: Option<u32>,
    shown: Option<Battery>,
}

impl Gauge {
    pub const fn new() -> Self {
        Gauge { kept: [0; KEPT], count: 0, at: None, shown: None }
    }

    pub fn reading(&self) -> Option<Battery> {
        self.shown
    }

    pub fn tick<P: Port>(&mut self, m: &mut Machine<P>) {
        let now = m.now();
        if self.at.is_some_and(|at| elapsed(now, at) < EVERY_MS) {
            return;
        }
        self.at = Some(now);
        if let Some(mv) = m.port.cell_mv() {
            let usb = m.port.on_usb();
            self.note(mv, usb, P::MINUTES_TO_FULL);
        }
    }

    fn note(&mut self, mv: i32, usb: bool, minutes_to_full: u32) {
        // After half a minute it only goes down, or on USB only up. The voltage sags whenever the
        // radio or the motor runs, and that is not the battery emptying.
        let settled = self.count >= KEPT;
        self.kept[self.count % KEPT] = mv;
        // Keeps its place in the ring once it is full.
        self.count = if settled { KEPT + (self.count + 1) % KEPT } else { self.count + 1 };

        let mv = self.average();
        let usb = usb && mv >= PRESENT_MV;
        let mut percent = if mv >= PRESENT_MV { percent_at(mv) } else { 0 };
        if let (true, Some(shown)) = (settled, self.shown) {
            let shown = shown.percent as i32;
            percent = if usb { percent.max(shown) } else { percent.min(shown) };
        }
        let charging = usb && percent < 100;
        let minutes = ((100 - percent) as u32 * minutes_to_full / 100).max(1);
        self.shown = Some(Battery {
            percent: percent as u8,
            charging,
            minutes: if charging { minutes as u16 } else { 0 },
        });
    }

    /// Without the highest and lowest tenth.
    fn average(&self) -> i32 {
        let mut sorted = self.kept;
        let sorted = &mut sorted[..self.count.min(KEPT)];
        sorted.sort_unstable();
        let drop = sorted.len() / 10;
        let middle = &sorted[drop..sorted.len() - drop];
        middle.iter().sum::<i32>() / middle.len() as i32
    }
}

fn percent_at(mv: i32) -> i32 {
    let mut below = CURVE[0];
    for above in CURVE {
        if mv <= above.0 {
            let (span, rise) = (above.0 - below.0, above.1 - below.1);
            return below.1 + (mv - below.0).max(0) * rise / span.max(1);
        }
        below = above;
    }
    100
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_curve() {
        for (mv, percent) in [(3000, 0), (3400, 0), (3525, 2), (3820, 50), (4055, 85), (4300, 100)] {
            assert_eq!(percent_at(mv), percent, "{mv} mV");
        }
    }

    #[test]
    fn a_sag_does_not_come_back_up() {
        let mut gauge = Gauge::new();
        let mut feed = |mv, usb| {
            (0..40).for_each(|_| gauge.note(mv, usb, 360));
            let b = gauge.reading().unwrap();
            (b.percent, b.charging, b.minutes)
        };
        assert_eq!(feed(3870, false), (60, false, 0));
        assert_eq!(feed(3820, false), (50, false, 0));
        assert_eq!(feed(3870, false), (50, false, 0));
        assert_eq!(feed(3870, true), (60, true, 144));
        assert_eq!(feed(3820, true), (60, true, 144));
        assert_eq!(feed(4250, true), (100, false, 0));
    }
}
