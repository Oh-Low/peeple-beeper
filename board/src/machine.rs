//! The port, and the things that must keep going while anything else waits.

use crate::port::{In, Out, Port};
use beeper::gps::Nmea;
use beeper::hal::{glide_hz, Fix, Note, WallClock};
use beeper::util::elapsed;

struct Sound {
    from_hz: u16,
    to_hz: u16,
    slide_ms: u16,
    at: u32,
    ms: u16,
}

pub(crate) struct Gps {
    on: bool,
    nmea: Nmea,
    pub fix: Option<Fix>,
    pub clock: WallClock,
    /// For the wire test.
    pub bytes: u32,
    pub sentences: u32,
}

pub struct Machine<P> {
    pub(crate) port: P,
    pub(crate) gps: Gps,
    sound: Option<Sound>,
    playing: Option<u16>,
    vibe: Option<(u32, u16)>,
}

/// Measures short times.
pub(crate) struct Watch {
    last: u32,
    ticks: u32,
}

impl<P: Port> Machine<P> {
    pub fn new(port: P) -> Self {
        let gps = Gps {
            on: true,
            nmea: Nmea::new(),
            fix: None,
            clock: WallClock { time: None, date: None },
            bytes: 0,
            sentences: 0,
        };
        Machine { port, gps, sound: None, playing: None, vibe: None }
    }

    pub fn now(&self) -> u32 {
        self.port.now()
    }

    /// Call this often. Every wait below does.
    pub fn service(&mut self) {
        while let Some(byte) = self.port.gps_byte() {
            self.gps.bytes = self.gps.bytes.saturating_add(1);
            self.gps.sentences = self.gps.sentences.saturating_add((byte == b'$') as u32);
            if let Some(fix) = self.gps.nmea.push(byte, &mut self.gps.clock) {
                self.gps.fix = fix.filter(|_| self.gps.on);
            }
        }

        let now = self.now();
        let hz = self.sound.as_ref().and_then(|s| {
            let into = elapsed(now, s.at);
            (into < s.ms as u32).then(|| glide_hz(s.from_hz, s.to_hz, into, s.slide_ms))
        });
        if hz.is_none() {
            self.sound = None;
        }
        if hz != self.playing {
            self.playing = hz;
            self.port.buzz(hz);
        }
        if self.vibe.is_some_and(|(at, ms)| elapsed(now, at) >= ms as u32) {
            self.vibe = None;
            self.port.set(Out::Motor, false);
        }
    }

    pub fn glide(&mut self, from: Note, to: Note, slide_ms: u16, ms: u16) {
        let slide_ms = slide_ms.min(ms);
        let at = self.now();
        self.sound = Some(Sound { from_hz: from.hz(), to_hz: to.hz(), slide_ms, at, ms });
        self.service();
    }

    pub fn vibe(&mut self, ms: u16) {
        self.port.set(Out::Motor, ms > 0);
        self.vibe = (ms > 0).then_some((self.now(), ms));
    }

    pub fn motor_running(&self) -> bool {
        self.vibe.is_some()
    }

    pub fn gps_power(&mut self, on: bool) {
        // A position from before it was off is too old.
        if on != self.gps.on {
            self.gps.fix = None;
        }
        self.gps.on = on;
        self.port.gps_power(on);
    }

    pub(crate) fn watch(&self) -> Watch {
        Watch { last: self.port.ticks(), ticks: 0 }
    }

    pub(crate) fn has_passed(&self, watch: &mut Watch, us: u32) -> bool {
        self.has_counted(watch, us * P::TICKS_PER_US)
    }

    fn has_counted(&self, watch: &mut Watch, ticks: u32) -> bool {
        let now = self.port.ticks();
        watch.ticks += P::ticks_between(watch.last, now);
        watch.last = now;
        watch.ticks >= ticks
    }

    /// Too short to do anything else in.
    pub(crate) fn pause_us(&self, us: u32) {
        let mut watch = self.watch();
        while !self.has_passed(&mut watch, us) {}
    }

    pub(crate) fn wait_ms(&mut self, ms: u32) {
        let mut watch = self.watch();
        while !self.has_passed(&mut watch, ms * 1000) {
            self.service();
        }
    }

    /// The glass and the radio share these pins, and each has its own select.
    pub(crate) fn spi(&mut self, mut out: u8) -> u8 {
        let mut got = 0;
        for _ in 0..8 {
            self.port.set(Out::SpiOut, out & 0x80 != 0);
            out <<= 1;
            self.spi_half();
            self.port.set(Out::SpiClock, true);
            got = got << 1 | self.port.get(In::SpiIn) as u8;
            self.spi_half();
            self.port.set(Out::SpiClock, false);
        }
        got
    }

    fn spi_half(&self) {
        if P::SPI_HALF_TICKS > 0 {
            let mut watch = self.watch();
            while !self.has_counted(&mut watch, P::SPI_HALF_TICKS) {}
        }
    }
}
