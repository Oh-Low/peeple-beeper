//! The compass and tilt sensors, on two shared lines.

use crate::machine::Machine;
use crate::port::{Line, Port};
use beeper::hal::{Accel, Heading};
use beeper::util::isqrt;

/// Counts for the pull of the Earth.
pub(crate) const ONE_G: i32 = 16384;

/// A chip on the lines.
pub struct Chip {
    pub address: u8,
    /// A place in the chip, and what is always there.
    pub id: (u8, u8),
    /// Places and values that turn it on.
    pub setup: &'static [(u8, u8)],
    /// Where the readings start.
    pub readings: u8,
}

/// Which chips a board has, and how its compass is off.
pub struct Sensors {
    pub tilt: Chip,
    /// Turns the tilt chip's X, Y, and Z into the pager's, which `Accel` describes.
    pub tilt_signs: [i32; 3],
    pub compass: Chip,
    /// The heading is the angle from the second of these compass readings toward the first. The
    /// order depends on which way the chip faces: turning clockwise has to raise it.
    pub heading_axes: [usize; 2],
    /// Added to the compass's X and Y, to undo what the board's own metal does.
    pub offset: (i32, i32),
    /// Taken from the heading, for how the compass is turned on the board.
    pub turned: i32,
}

pub(crate) struct Motion {
    tilt_ok: bool,
    compass_ok: bool,
}

impl Motion {
    pub fn start<P: Port>(m: &mut Machine<P>) -> Motion {
        Motion {
            tilt_ok: start_chip(m, &P::SENSORS.tilt),
            compass_ok: start_chip(m, &P::SENSORS.compass),
        }
    }

    pub fn tilt<P: Port>(&self, m: &mut Machine<P>) -> Option<[i32; 3]> {
        if self.tilt_ok { readings(m, &P::SENSORS.tilt) } else { None }
    }

    pub fn compass<P: Port>(&self, m: &mut Machine<P>) -> Option<[i32; 3]> {
        if self.compass_ok { readings(m, &P::SENSORS.compass) } else { None }
    }

    pub fn accel<P: Port>(&self, m: &mut Machine<P>) -> Option<Accel> {
        let tilt = self.tilt(m)?;
        let [x, y, z] = [0, 1, 2]
            .map(|i| (tilt[i] * P::SENSORS.tilt_signs[i] * 1000 / ONE_G) as i16);
        Some(Accel { x, y, z, motor: m.motor_running() })
    }

    pub fn heading<P: Port>(&self, m: &mut Machine<P>) -> Option<Heading> {
        if !self.compass_ok {
            return None;
        }
        let [x, y, z] = self.tilt(m)?.map(i64::from);
        let [cx, cy, _] = self.compass(m)?;
        let (dx, dy) = P::SENSORS.offset;
        let [toward, from] = P::SENSORS.heading_axes.map(|i| [cx + dx, cy + dy][i]);
        // Moving adds to the pull of the Earth, or takes from it.
        let pull = x * x + y * y + z * z;
        let share = |percent: i64| (ONE_G as i64 * percent / 100).pow(2);
        Some(Heading {
            tilt_deg: angle(isqrt(x * x + y * y) as i32, z.abs() as i32),
            still: pull > share(85) && pull < share(115),
            motor: m.motor_running(),
            degrees: (angle(toward, from) - P::SENSORS.turned).rem_euclid(360),
        })
    }
}

/// Degrees from `x` toward `y`, -180 to 180. Within a few degrees, and with whole numbers only.
fn angle(y: i32, x: i32) -> i32 {
    let up = y.abs();
    let total = x.abs() + up;
    if total == 0 {
        return 0;
    }
    let angle = if x >= 0 { 45 - (x - up) * 45 / total } else { 135 - (x + up) * 45 / total };
    if y < 0 { -angle } else { angle }
}

fn start_chip<P: Port>(m: &mut Machine<P>, chip: &Chip) -> bool {
    id(m, chip) == Some(chip.id.1)
        && chip.setup.iter().all(|&(at, value)| write(m, chip.address, &[at, value]))
}

pub(crate) fn id<P: Port>(m: &mut Machine<P>, chip: &Chip) -> Option<u8> {
    let mut id = [0];
    read(m, chip.address, chip.id.0, &mut id).then_some(id[0])
}

fn readings<P: Port>(m: &mut Machine<P>, chip: &Chip) -> Option<[i32; 3]> {
    let mut b = [0; 6];
    if !read(m, chip.address, chip.readings, &mut b) {
        return None;
    }
    Some([[b[0], b[1]], [b[2], b[3]], [b[4], b[5]]].map(|n| i16::from_le_bytes(n) as i32))
}

/// Whether anything answers there, for the wire test.
pub(crate) fn answers<P: Port>(m: &mut Machine<P>, address: u8) -> bool {
    write(m, address, &[])
}

fn write<P: Port>(m: &mut Machine<P>, address: u8, bytes: &[u8]) -> bool {
    begin(m);
    let ok = put(m, address << 1) && bytes.iter().all(|&byte| put(m, byte));
    end(m);
    ok
}

fn read<P: Port>(m: &mut Machine<P>, address: u8, at: u8, out: &mut [u8]) -> bool {
    begin(m);
    let mut ok = put(m, address << 1) && put(m, at);
    if ok {
        begin(m);
        ok = put(m, address << 1 | 1);
    }
    if ok {
        let last = out.len() - 1;
        ok = out.iter_mut().enumerate().all(|(i, byte)| {
            let got = take(m, i < last);
            *byte = got.unwrap_or(0);
            got.is_some()
        });
    }
    end(m);
    ok
}

/// A quarter of a clock, more or less: about 60 kHz.
const PAUSE_US: u32 = 5;

/// A chip that needs time holds the clock low. This gives it a millisecond.
fn clock_high<P: Port>(m: &mut Machine<P>) -> bool {
    m.port.let_go(Line::Clock);
    let mut watch = m.watch();
    while !m.port.line(Line::Clock) {
        if m.has_passed(&mut watch, 1000) {
            return false;
        }
    }
    true
}

fn begin<P: Port>(m: &mut Machine<P>) {
    m.port.let_go(Line::Data);
    m.pause_us(PAUSE_US);
    clock_high(m);
    m.pause_us(PAUSE_US);
    m.port.pull_low(Line::Data);
    m.pause_us(PAUSE_US);
    m.port.pull_low(Line::Clock);
}

fn end<P: Port>(m: &mut Machine<P>) {
    m.port.pull_low(Line::Data);
    m.pause_us(PAUSE_US);
    clock_high(m);
    m.pause_us(PAUSE_US);
    m.port.let_go(Line::Data);
    m.pause_us(PAUSE_US);
}

/// One clock. Returns what the data line read.
fn bit<P: Port>(m: &mut Machine<P>, high: bool) -> Option<bool> {
    if high {
        m.port.let_go(Line::Data);
    } else {
        m.port.pull_low(Line::Data);
    }
    m.pause_us(PAUSE_US);
    if !clock_high(m) {
        return None;
    }
    let got = m.port.line(Line::Data);
    m.pause_us(PAUSE_US);
    m.port.pull_low(Line::Clock);
    Some(got)
}

/// Returns whether the chip took it.
fn put<P: Port>(m: &mut Machine<P>, byte: u8) -> bool {
    (0..8).rev().all(|n| bit(m, byte >> n & 1 != 0).is_some()) && bit(m, true) == Some(false)
}

fn take<P: Port>(m: &mut Machine<P>, more: bool) -> Option<u8> {
    let mut byte = 0;
    for _ in 0..8 {
        byte = byte << 1 | bit(m, true)? as u8;
    }
    bit(m, !more)?;
    Some(byte)
}

#[cfg(test)]
mod tests {
    use super::angle;

    #[test]
    fn angles() {
        for (y, x, degrees) in [(0, 9, 0), (9, 9, 45), (9, 0, 90), (0, -9, 180), (-9, 0, -90)] {
            assert_eq!(angle(y, x), degrees);
        }
    }
}
