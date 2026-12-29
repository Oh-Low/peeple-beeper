//! Distance and direction between two positions, and reading what a GPS sends.

use crate::hal::{Date, Fix, WallClock};
use crate::util::isqrt;

// Feet to ten-thousandths of an arcminute, at the size a degree has on the equator.
const PER_FT: i64 = 1_828_800_000;
const LAT_DIV: i64 = 1_105_742_725;
const LON_DIV: i64 = 1_113_194_908;

fn div_round(n: i64, d: i64) -> i32 {
    ((n.abs() + d / 2) / d * n.signum()) as i32
}

/// Feet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offset {
    pub north: i32,
    pub east: i32,
}

impl Offset {
    pub fn distance(self) -> i32 {
        let (n, e) = (self.north as i64, self.east as i64);
        isqrt(n * n + e * e)
    }

    /// 0 is north, then clockwise in eighths. `None` when there is no distance.
    pub fn octant(self) -> Option<i32> {
        let (n, e) = (self.north.unsigned_abs() as u64, self.east.unsigned_abs() as u64);
        // 0.4142 is the tangent of 22.5 degrees.
        let mostly = |a: u64, b: u64| b * 10_000 < a * 4_142;
        Some(match (self.north >= 0, self.east >= 0) {
            _ if n == 0 && e == 0 => return None,
            (north, _) if mostly(n, e) => 4 * !north as i32,
            (_, east) if mostly(e, n) => 2 + 4 * !east as i32,
            (true, true) => 1,
            (false, true) => 3,
            (false, false) => 5,
            (true, false) => 7,
        })
    }
}

pub fn offset(from: Fix, to: Fix) -> Offset {
    Offset {
        north: div_round((to.lat - from.lat) as i64 * LAT_DIV, PER_FT),
        east: div_round((to.lon - from.lon) as i64 * LON_DIV, PER_FT),
    }
}

/// The position this far from zero, for the bench and tests.
pub fn fix_at(at: Offset) -> Fix {
    Fix {
        lat: div_round(at.north as i64 * PER_FT, LAT_DIV),
        lon: div_round(at.east as i64 * PER_FT, LON_DIV),
    }
}

pub fn month_days(year: i32, month: i32) -> i32 {
    match month {
        2 if year % 4 == 0 && year % 100 != 0 || year % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

const LINE_MAX: usize = 95;

/// Collects bytes from a GPS into lines and reads the RMC sentences.
pub struct Nmea {
    line: [u8; LINE_MAX],
    len: usize,
    too_long: bool,
}

impl Nmea {
    pub const fn new() -> Self {
        Nmea { line: [0; LINE_MAX], len: 0, too_long: false }
    }

    /// `Some` when this byte finished an RMC sentence. Inside is the position, if it had one.
    /// `clock` changes only when the sentence has a valid time or date.
    pub fn push(&mut self, byte: u8, clock: &mut WallClock) -> Option<Option<Fix>> {
        match byte {
            b'\r' => None,
            b'\n' => {
                let line = &self.line[..self.len];
                let whole = !self.too_long;
                self.len = 0;
                self.too_long = false;
                if whole { read_rmc(line, clock) } else { None }
            }
            _ => {
                if self.len < LINE_MAX && !self.too_long {
                    self.line[self.len] = byte;
                    self.len += 1;
                } else {
                    self.too_long = true;
                }
                None
            }
        }
    }
}

/// See [`Nmea::push`] for the result.
pub fn read_rmc(line: &[u8], clock: &mut WallClock) -> Option<Option<Fix>> {
    let line = line.strip_prefix(b"$").unwrap_or(line);
    if line.get(2..5) != Some(b"RMC") {
        return None;
    }
    let mut halves = line.splitn(2, |&b| b == b'*');
    let data = halves.next()?;
    if let Some(sum) = halves.next() {
        let hex = |b: u8| (b as char).to_digit(16);
        let want = hex(*sum.first()?)? << 4 | hex(*sum.get(1)?)?;
        if data.iter().fold(0, |x, b| x ^ b) as u32 != want {
            return None;
        }
    }
    let field = |i: usize| data.split(|&b| b == b',').nth(i);
    if field(2)?.first() != Some(&b'A') {
        return Some(None);
    }
    if let Some([hour, minute]) = field(1).and_then(pairs) {
        if hour < 24 && minute < 60 {
            clock.time = Some((hour, minute));
        }
    }
    if let Some([day, month, year]) = field(9).and_then(pairs) {
        let year = 2000 + year as u16;
        let days = month_days(year as i32, month as i32);
        if (1..=12).contains(&month) && day >= 1 && day as i32 <= days {
            clock.date = Some(Date { year, month, day });
        }
    }
    let coordinate = |at: usize, plus: u8, minus: u8| {
        let value = arcminutes(field(at)?)?;
        match *field(at + 1)?.first()? {
            c if c == plus => Some(value),
            c if c == minus => Some(-value),
            _ => None,
        }
    };
    Some(coordinate(3, b'N', b'S').zip(coordinate(5, b'E', b'W')).map(|(lat, lon)| Fix { lat, lon }))
}

/// Two-digit numbers from the start of a field.
fn pairs<const N: usize>(s: &[u8]) -> Option<[u8; N]> {
    let mut out = [0; N];
    for (o, d) in out.iter_mut().zip(s.get(..N * 2)?.chunks(2)) {
        if !d.iter().all(u8::is_ascii_digit) {
            return None;
        }
        *o = (d[0] - b'0') * 10 + d[1] - b'0';
    }
    Some(out)
}

/// Degrees and minutes run together, as in `4807.0380`, to arcminutes times 10,000.
fn arcminutes(s: &[u8]) -> Option<i32> {
    let digits = |s: &[u8]| s.iter().take_while(|b| b.is_ascii_digit()).count();
    let whole = digits(s);
    if whole == 0 || whole > 6 {
        return None;
    }
    let number = |s: &[u8]| s.iter().fold(0, |n, b| n * 10 + (b - b'0') as i32);
    let ip = number(&s[..whole]);
    let part = s.get(whole + 1..).filter(|_| s[whole] == b'.').unwrap_or_default();
    let part = &part[..digits(part).min(4)];
    let fraction = number(part) * 10_i32.pow(4 - part.len() as u32);
    Some((ip / 100 * 60 + ip % 100) * 10_000 + fraction)
}
