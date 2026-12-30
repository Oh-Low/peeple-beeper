//! The hardware contract. Everything the pager needs from a machine is in [`Hal`].
//!
//! The rest of this crate talks to hardware only through this trait, so the same pager runs on
//! simulated hardware, the desktop bench, and each board.

use crate::canvas::Canvas;
use crate::sound::{Instrument, Sound};

pub const FRAME_MAX: usize = 128;
pub const STORAGE_BYTES: usize = 100 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knob {
    Clockwise,
    CounterClockwise,
    Press,
    Release,
}

/// Lowest pitch first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Note {
    F6,
    G6,
    A6,
    Bb6,
    B6,
    C7,
    D7,
    Eb7,
    E7,
    F7,
    Fs7,
    G7,
    Ab7,
    A7,
    Bb7,
    B7,
    C8,
    Cs8,
    D8,
    E8,
    Fs8,
}

impl Note {
    pub const COUNT: usize = 21;

    /// Concert pitch.
    pub fn hz(self) -> u16 {
        const HZ: [u16; Note::COUNT] = [
            1397, 1568, 1760, 1865, 1976, 2093, 2349, 2489, 2637, 2794, 2960, 3136, 3322, 3520,
            3729, 3951, 4186, 4435, 4699, 5274, 5920,
        ];
        HZ[self as usize]
    }
}

/// The pitch part way through a slide.
pub fn glide_hz(from: u16, to: u16, elapsed: u32, slide_ms: u16) -> u16 {
    if slide_ms == 0 || elapsed >= slide_ms as u32 {
        return to;
    }
    let span = to as i32 - from as i32;
    (from as i32 + span * elapsed as i32 / slide_ms as i32) as u16
}

/// Bytes going out over, or in from, the radio.
#[derive(Clone, Copy)]
pub struct Frame {
    bytes: [u8; FRAME_MAX],
    len: u8,
}

impl Frame {
    pub const EMPTY: Frame = Frame { bytes: [0; FRAME_MAX], len: 0 };

    /// Anything past [`FRAME_MAX`] is dropped.
    pub fn new(bytes: &[u8]) -> Frame {
        let mut f = Frame::EMPTY;
        f.push(bytes);
        f
    }

    pub fn push(&mut self, bytes: &[u8]) {
        let at = self.len as usize;
        let n = bytes.len().min(FRAME_MAX - at);
        self.bytes[at..at + n].copy_from_slice(&bytes[..n]);
        self.len += n as u8;
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }

    pub fn as_mut_bytes(&mut self) -> &mut [u8] {
        &mut self.bytes[..self.len as usize]
    }
}

#[derive(Clone, Copy)]
pub struct Received {
    pub frame: Frame,
    /// dBm.
    pub strength: i8,
    pub at: u32,
}

/// Signed arcminutes times 10,000. Positive is north and east.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fix {
    pub lat: i32,
    pub lon: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Heading {
    pub tilt_deg: i32,
    pub still: bool,
    /// The vibration motor is running, so the reading is not to be trusted.
    pub motor: bool,
    /// Clockwise from north. 0 means the top of the pager points north.
    pub degrees: i32,
}

/// Thousandths of a g. X points at the right edge of the screen, Y at the top edge, and Z out of
/// it. Right edge tipped down reads X negative. Bottom edge tipped down reads Y positive.
#[derive(Clone, Copy, Debug)]
pub struct Accel {
    pub x: i16,
    pub y: i16,
    pub z: i16,
    pub motor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

/// UTC, from GPS. A machine that does not know a part reports `None` for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WallClock {
    pub time: Option<(u8, u8)>,
    pub date: Option<Date>,
}

#[derive(Clone, Copy, Debug)]
pub struct Battery {
    pub percent: u8,
    /// On USB power, with the battery not yet full.
    pub charging: bool,
    /// Until full. 0 when not charging.
    pub minutes: u16,
}

/// Everything the pager needs from a machine.
///
/// A machine without a part keeps the default for it, which answers "nothing there".
pub trait Hal {
    /// The picture last shown. Change it, then call [`Hal::flush`].
    fn display(&mut self) -> &mut Canvas;
    fn flush(&mut self);

    fn knob(&mut self) -> Option<Knob>;
    /// Whether Back was pressed. Asking clears one press.
    fn back(&mut self) -> bool;

    fn random(&mut self, out: &mut [u8]);

    /// Very low power, for pairing.
    fn set_whisper(&mut self, on: bool);
    /// Keep the receiver on without rests, for pairing.
    fn set_continuous(&mut self, _on: bool) {}
    fn send(&mut self, bytes: &[u8]);
    fn receive(&mut self) -> Option<Received>;

    /// Copies the saved block into `out` and returns its length. 0 means there is none.
    fn load(&mut self, out: &mut [u8]) -> usize;
    fn save(&mut self, bytes: &[u8]) -> bool;

    /// Milliseconds since power on. Wraps after about 49 days.
    fn now(&self) -> u32;
    fn clock(&mut self) -> WallClock {
        WallClock::default()
    }
    fn battery(&mut self) -> Option<Battery> {
        None
    }

    /// 0 stops the motor.
    fn vibe(&mut self, _ms: u16) {}
    /// 0 stops the sound.
    fn tone(&mut self, note: Note, ms: u16) {
        self.play(Sound::new(Instrument::Beep, [note], ms));
    }
    /// In place of any other sound.
    fn play(&mut self, _sound: Sound) {}

    fn gps_fix(&mut self) -> Option<Fix> {
        None
    }
    fn gps_power(&mut self, _on: bool) {}
    fn heading(&mut self) -> Option<Heading> {
        None
    }
    fn accel(&mut self) -> Option<Accel> {
        None
    }
    fn backlight(&mut self, _on: bool) {}
    /// How bright it looks when it is on, up to 100. Takes effect the next time it is turned on,
    /// which can be while it is on.
    fn brightness(&mut self, _percent: u8) {}
    /// How much darker than usual the ink is, or lighter if it is below 0.
    fn contrast(&mut self, _steps: i8) {}
}

/// 0 up to but not including `n`.
pub(crate) fn roll(hal: &mut dyn Hal, n: u32) -> u32 {
    let mut b = [0; 2];
    hal.random(&mut b);
    u16::from_le_bytes(b) as u32 % n
}

/// `low` up to and including `high`.
pub(crate) fn between(hal: &mut dyn Hal, low: i32, high: i32) -> i32 {
    low + roll(hal, (high - low) as u32 + 1) as i32
}
