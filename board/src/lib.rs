//! What both boards share. A board is a [`Port`], which knows the chip and its pins, under a
//! [`Board`], which drives the parts wired to them and is the [`Hal`] that the pager talks to.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod battery;
mod calibrate;
mod inputs;
mod lcd;
mod machine;
mod motion;
mod port;
mod radio;
mod store;
mod wire_test;

#[cfg(test)]
mod fake;
#[cfg(test)]
mod tests;

pub use inputs::{InputQueue, Inputs, Ring, Switches};
pub use motion::{Chip, Sensors};
pub use port::{In, Line, Out, Port};
pub use wire_test::wire_test;

use battery::Gauge;
use beeper::canvas::Canvas;
use beeper::hal::{Accel, Battery, Fix, Hal, Heading, Knob, Received, WallClock};
use beeper::sound::Sound;
pub use beeper::sound::Wave;
use beeper::util::elapsed;
use beeper::Beeper;
use lcd::Lcd;
use machine::Machine;
use motion::Motion;
use radio::Radio;

/// 24 pictures a second. The glass needs time to settle, so faster changes look muddy.
const FRAME_MS: u32 = 42;

pub struct Board<P> {
    m: Machine<P>,
    canvas: Canvas,
    /// The canvas has something the glass does not.
    dirty: bool,
    shown_at: u32,
    contrast: i8,
    radio: Radio,
    motion: Motion,
    gauge: Gauge,
    whisper: bool,
}

impl<P: Port> Board<P> {
    /// Starts every part. One that does not answer is left alone, and the rest still work.
    pub fn start(port: P) -> Self {
        let mut m = Machine::new(port);
        Lcd::start(&mut m);
        let motion = Motion::start(&mut m);
        let radio = Radio::start(&mut m);
        Board {
            m,
            canvas: Canvas::new(),
            dirty: false,
            shown_at: 0,
            contrast: 0,
            radio,
            motion,
            gauge: Gauge::new(),
            whisper: false,
        }
    }

    /// One turn of the main loop.
    pub fn step(&mut self, beeper: &mut Beeper) {
        self.m.service();
        self.gauge.tick(&mut self.m);
        self.show();
        beeper.tick(self);
    }

    /// Sends the canvas to the glass, if it changed and the last one has been up long enough.
    fn show(&mut self) {
        let now = self.m.now();
        if self.dirty && elapsed(now, self.shown_at) >= FRAME_MS {
            self.dirty = false;
            self.shown_at = now;
            Lcd::show(&mut self.m, &self.canvas);
        }
    }
}

impl<P: Port> Hal for Board<P> {
    fn display(&mut self) -> &mut Canvas {
        &mut self.canvas
    }

    fn flush(&mut self) {
        self.dirty = true;
        self.show();
    }

    fn knob(&mut self) -> Option<Knob> {
        self.m.port.inputs().knob()
    }

    fn back(&mut self) -> bool {
        self.m.port.inputs().back()
    }

    fn random(&mut self, out: &mut [u8]) {
        self.m.port.random(out);
    }

    fn set_whisper(&mut self, on: bool) {
        self.whisper = on;
    }

    fn send(&mut self, bytes: &[u8]) {
        self.radio.send(&mut self.m, bytes, self.whisper);
    }

    fn receive(&mut self) -> Option<Received> {
        self.radio.receive(&mut self.m)
    }

    fn load(&mut self, out: &mut [u8]) -> usize {
        store::load(&self.m, out)
    }

    fn save(&mut self, bytes: &[u8]) -> bool {
        store::save(&mut self.m, bytes)
    }

    fn now(&self) -> u32 {
        self.m.now()
    }

    fn clock(&mut self) -> WallClock {
        self.m.gps.clock
    }

    fn battery(&mut self) -> Option<Battery> {
        self.gauge.reading()
    }

    fn vibe(&mut self, ms: u16) {
        self.m.vibe(ms);
    }

    fn play(&mut self, sound: Sound) {
        self.m.play(sound);
    }

    fn gps_fix(&mut self) -> Option<Fix> {
        self.m.gps.fix
    }

    fn gps_power(&mut self, on: bool) {
        self.m.gps_power(on);
    }

    fn heading(&mut self) -> Option<Heading> {
        self.motion.heading(&mut self.m)
    }

    fn accel(&mut self) -> Option<Accel> {
        self.motion.accel(&mut self.m)
    }

    fn backlight(&mut self, on: bool) {
        self.m.port.backlight(on);
    }

    fn contrast(&mut self, steps: i8) {
        if steps != self.contrast {
            self.contrast = steps;
            Lcd::shift_contrast(&mut self.m, steps);
        }
    }

    fn brightness(&mut self, percent: u8) {
        self.m.port.brightness(percent);
    }
}
