//! One pager's hardware, in memory.

use beeper::canvas::{Canvas, Edge};
use beeper::hal::*;
use std::collections::VecDeque;

const KNOB_MAX: usize = 32;
const FRAMES_MAX: usize = 16;
const BACKS_MAX: u32 = 8;

/// What the buzzer is playing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sound {
    from_hz: u16,
    to_hz: u16,
    slide_ms: u16,
    at: u32,
    ms: u16,
}

impl Sound {
    /// 0 when silent.
    pub fn hz(&self, now: u32) -> u16 {
        let into = now.wrapping_sub(self.at);
        if into >= self.ms as u32 {
            return 0;
        }
        glide_hz(self.from_hz, self.to_hz, into, self.slide_ms)
    }
}

pub struct Machine {
    pub canvas: Canvas,
    knob: VecDeque<Knob>,
    backs: u32,
    heard: VecDeque<Received>,
    /// Sent since this was last emptied.
    pub sent: Vec<Frame>,
    pub saved: Vec<u8>,
    pub now: u32,
    pub clock: WallClock,
    pub battery: Option<Battery>,
    pub random_state: u32,
    pub whisper: bool,
    pub sound: Sound,
    vibe: Option<(u32, u16)>,
    /// Where it is, if it can see the sky.
    pub fix: Option<Fix>,
    pub gps_on: bool,
    pub lit: bool,
    pub brightness: u8,
    pub tilt_deg: i32,
    pub still: bool,
    pub heading_deg: i32,
    /// Takes the place of lying flat, or of walking.
    pub accel: Option<(i16, i16, i16)>,
    /// The edge that is up, or `None` when lying flat.
    pub up: Option<Edge>,
}

impl Machine {
    pub fn new(random_state: u32) -> Machine {
        Machine {
            canvas: Canvas::new(),
            knob: VecDeque::new(),
            backs: 0,
            heard: VecDeque::new(),
            sent: Vec::new(),
            saved: Vec::new(),
            now: 0,
            clock: WallClock { time: Some((0, 0)), date: None },
            battery: Some(Battery { percent: 87, charging: false, minutes: 0 }),
            random_state,
            whisper: false,
            sound: Sound::default(),
            vibe: None,
            fix: None,
            gps_on: true,
            lit: false,
            brightness: 0,
            tilt_deg: 0,
            still: true,
            heading_deg: 0,
            accel: None,
            up: None,
        }
    }

    pub fn push_knob(&mut self, event: Knob) {
        if self.knob.len() < KNOB_MAX {
            self.knob.push_back(event);
        }
    }

    pub fn push_back(&mut self) {
        self.backs = (self.backs + 1).min(BACKS_MAX);
    }

    /// A frame arrives. It is lost if too many are waiting.
    pub fn hear(&mut self, frame: Frame, strength: i8) {
        if self.heard.len() < FRAMES_MAX {
            self.heard.push_back(Received { frame, strength, at: self.now });
        }
    }

    pub fn motor_running(&self) -> bool {
        self.vibe.is_some_and(|(at, ms)| self.now.wrapping_sub(at) < ms as u32)
    }
}

impl Hal for Machine {
    fn display(&mut self) -> &mut Canvas {
        &mut self.canvas
    }

    fn flush(&mut self) {}

    fn knob(&mut self) -> Option<Knob> {
        self.knob.pop_front()
    }

    fn back(&mut self) -> bool {
        let any = self.backs > 0;
        self.backs -= any as u32;
        any
    }

    /// The same every time for the same start, so that a run can be repeated.
    fn random(&mut self, out: &mut [u8]) {
        for b in out {
            self.random_state =
                self.random_state.wrapping_mul(1664525).wrapping_add(1013904223);
            *b = (self.random_state >> 24) as u8;
        }
    }

    fn set_whisper(&mut self, on: bool) {
        self.whisper = on;
    }

    fn send(&mut self, bytes: &[u8]) {
        self.sent.push(Frame::new(bytes));
    }

    fn receive(&mut self) -> Option<Received> {
        self.heard.pop_front()
    }

    fn load(&mut self, out: &mut [u8]) -> usize {
        let n = self.saved.len().min(out.len());
        out[..n].copy_from_slice(&self.saved[..n]);
        n
    }

    fn save(&mut self, bytes: &[u8]) -> bool {
        self.saved = bytes.to_vec();
        true
    }

    fn now(&self) -> u32 {
        self.now
    }

    fn clock(&mut self) -> WallClock {
        self.clock
    }

    fn battery(&mut self) -> Option<Battery> {
        self.battery
    }

    fn vibe(&mut self, ms: u16) {
        self.vibe = Some((self.now, ms));
    }

    fn tone(&mut self, note: Note, ms: u16) {
        self.glide(note, note, 0, ms);
    }

    fn glide(&mut self, from: Note, to: Note, slide_ms: u16, ms: u16) {
        let slide_ms = slide_ms.min(ms);
        self.sound = Sound { from_hz: from.hz(), to_hz: to.hz(), slide_ms, at: self.now, ms };
    }

    fn gps_fix(&mut self) -> Option<Fix> {
        self.fix.filter(|_| self.gps_on)
    }

    fn gps_power(&mut self, on: bool) {
        self.gps_on = on;
    }

    fn heading(&mut self) -> Option<Heading> {
        Some(Heading {
            tilt_deg: self.tilt_deg,
            still: self.still,
            motor: self.motor_running(),
            degrees: self.heading_deg.rem_euclid(360),
        })
    }

    fn accel(&mut self) -> Option<Accel> {
        // Walking is two steps a second.
        let z = match self.now % 500 {
            _ if self.still => 1000,
            0..=119 => 1500,
            _ => 900,
        };
        let held = match self.up {
            None => (0, 0, z),
            Some(Edge::Top) => (0, z, 0),
            Some(Edge::Left) => (-z, 0, 0),
            Some(Edge::Right) => (z, 0, 0),
        };
        let (x, y, z) = self.accel.unwrap_or(held);
        Some(Accel { x, y, z, motor: self.motor_running() })
    }

    fn backlight(&mut self, on: bool) {
        self.lit = on;
    }

    fn brightness(&mut self, percent: u8) {
        self.brightness = percent;
    }
}
