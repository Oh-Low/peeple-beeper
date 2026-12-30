//! Checks the wiring without the pager. Everything is on one screen, the GPS has a second, and the
//! compass and tilt sensors are calibrated on a third. The knob sets the contrast, pressing it turns
//! the page, and Back starts and stops pings. The third page has its own use for both buttons.

use crate::calibrate::Calibration;
use crate::lcd::{self, Lcd};
use crate::machine::Machine;
use crate::motion::{self, Motion};
use crate::port::{In, Out, Port};
use crate::radio::{self, Radio};
use beeper::canvas::Canvas;
use beeper::hal::Knob;
use beeper::util::elapsed;
use core::fmt::{self, Write};

const REDRAW_MS: u32 = 200;
const PING_MS: u32 = 1000;
const PING: [u8; 4] = [0x50, 0x42, 0x01, 0x00];
/// What the radio holds after a reset.
const SYNC_WORD: u16 = 0x1424;

/// A row of text. What does not fit is dropped.
#[derive(Default)]
struct Row {
    bytes: Buffer,
    len: usize,
}

struct Buffer([u8; 40]);

impl Default for Buffer {
    fn default() -> Self {
        Buffer([0; 40])
    }
}

impl Write for Row {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for &b in s.as_bytes() {
            if let Some(slot) = self.bytes.0.get_mut(self.len) {
                *slot = b;
                self.len += 1;
            }
        }
        Ok(())
    }
}

pub(crate) struct Page {
    canvas: Canvas,
    y: i32,
}

impl Page {
    pub fn row(&mut self, text: fmt::Arguments) {
        let mut row = Row::default();
        let _ = row.write_fmt(text);
        self.canvas.small(3, self.y, &row.bytes.0[..row.len]);
        self.y += 10;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum View {
    Parts,
    Gps,
    Calibrate,
}

#[derive(Default)]
struct Radios {
    sync: Option<u16>,
    sent: u32,
    went_out: u32,
    heard: u32,
    strength: Option<i8>,
}

struct Contrast {
    ratio: u8,
    fine: u8,
}

impl Contrast {
    /// The fine setting carries into the coarse one, which has 8 steps.
    fn nudge(&mut self, up: bool) {
        match (up, self.fine, self.ratio) {
            (true, 0x3F, 0x27) | (false, 0, 0x20) => {}
            (true, 0x3F, _) => (self.ratio, self.fine) = (self.ratio + 1, 0),
            (false, 0, _) => (self.ratio, self.fine) = (self.ratio - 1, 0x3F),
            (true, ..) => self.fine += 1,
            (false, ..) => self.fine -= 1,
        }
    }
}

/// Never returns.
pub fn wire_test<P: Port>(port: P) -> ! {
    let mut test = WireTest::start(port);
    loop {
        test.step();
    }
}

pub(crate) struct WireTest<P> {
    pub m: Machine<P>,
    radio: Radio,
    motion: Motion,
    radios: Radios,
    contrast: Contrast,
    pub view: View,
    pub calibration: Calibration,
    pinging: bool,
    pinged_at: u32,
    drawn_at: u32,
}

impl<P: Port> WireTest<P> {
    pub fn start(port: P) -> Self {
        let mut m = Machine::new(port);
        // The glass and the radio share pins. Both have to be let go before either is used.
        m.port.set(Out::LcdSelect, true);
        m.port.set(Out::RadioSelect, true);
        Lcd::start(&mut m);
        let mut radio = Radio::start(&mut m);
        let mut radios = Radios { sync: radio::sync_word(&mut m), ..Radios::default() };
        if radios.sync != Some(SYNC_WORD) {
            // It may only have been slow to wake.
            radio = Radio::start(&mut m);
            radios.sync = radio::sync_word(&mut m);
        }
        let motion = Motion::start(&mut m);
        let now = m.now();
        WireTest {
            m,
            radio,
            motion,
            radios,
            contrast: Contrast { ratio: lcd::RATIO, fine: lcd::CONTRAST },
            view: View::Parts,
            calibration: Calibration::default(),
            pinging: false,
            pinged_at: now,
            drawn_at: now.wrapping_sub(REDRAW_MS),
        }
    }

    pub fn step(&mut self) {
        self.m.service();
        while let Some(event) = self.m.port.inputs().knob() {
            match event {
                Knob::Clockwise | Knob::CounterClockwise => {
                    self.contrast.nudge(event == Knob::Clockwise);
                    Lcd::set_contrast(&mut self.m, self.contrast.ratio, self.contrast.fine);
                }
                Knob::Press => self.press(),
                Knob::Release => {}
            }
        }
        if self.m.port.inputs().back() {
            if self.view != View::Calibrate {
                self.pinging = !self.pinging;
            } else if self.calibration.back() {
                self.view = View::Parts;
            }
        }
        if self.view == View::Calibrate {
            self.calibration.tick(&mut self.m, &self.motion);
        }

        if let Some(got) = self.radio.receive(&mut self.m) {
            if got.frame.as_bytes().starts_with(&PING[..2]) {
                self.radios.heard += 1;
                self.radios.strength = Some(got.strength);
            }
        }
        let now = self.m.now();
        if self.pinging && elapsed(now, self.pinged_at) >= PING_MS {
            self.pinged_at = now;
            let mut ping = PING;
            ping[3] = self.radios.sent as u8;
            // At the power pairing uses, so it is safe with no antenna.
            let went_out = self.radio.send(&mut self.m, &ping, true);
            self.radios.sent += 1;
            self.radios.went_out += went_out as u32;
        }
        if elapsed(now, self.drawn_at) >= REDRAW_MS {
            self.drawn_at = now;
            let mut page = Page { canvas: Canvas::new(), y: 3 };
            page.canvas.frame(0, 0, 128, 64);
            match self.view {
                View::Parts => self.draw_parts(&mut page),
                View::Gps => self.draw_gps(&mut page),
                View::Calibrate => self.calibration.draw(&mut page),
            }
            Lcd::show(&mut self.m, &page.canvas);
        }
    }

    fn press(&mut self) {
        match self.view {
            View::Parts => self.view = View::Gps,
            View::Gps => {
                self.view = View::Calibrate;
                // Sending takes enough current to pull on the compass.
                self.pinging = false;
            }
            View::Calibrate => {
                if self.calibration.press(self.m.now()) {
                    self.view = View::Parts;
                }
            }
        }
    }

    fn draw_parts(&mut self, page: &mut Page) {
        let m = &mut self.m;
        let mv = m.port.cell_mv().unwrap_or(0);
        let power = if m.port.on_usb() { "USB" } else { "BAT" };
        page.row(format_args!("{} {}.{:02}V {power}", P::NAME, mv / 1000, mv % 1000 / 10));

        // 0 is closed.
        let [a, b, s, k] =
            [In::KnobA, In::KnobB, In::KnobPress, In::Back].map(|pin| m.port.get(pin) as u8);
        page.row(format_args!("A:{a} B:{b} S:{s} K:{k}"));

        let (tilt, compass) = (self.motion.tilt(m), self.motion.compass(m));
        for (name, chip, got) in
            [("ACC", &P::SENSORS.tilt, tilt), ("MAG", &P::SENSORS.compass, compass)]
        {
            match (motion::id(m, chip), got) {
                (Some(id), Some([x, y, z])) => page.row(format_args!("{name} {id:02X} {x} {y} {z}")),
                (Some(id), None) => page.row(format_args!("{name} {id:02X} NO")),
                (None, _) => {
                    // Whatever does answer may be the part, at another address.
                    let mut found = Row::default();
                    for address in (0x08..0x78).filter(|&address| motion::answers(m, address)) {
                        let _ = write!(found, " {address:02X}");
                    }
                    let found = core::str::from_utf8(&found.bytes.0[..found.len]).unwrap_or("");
                    page.row(format_args!("{name} --{found}"));
                }
            }
        }

        let r = &self.radios;
        match r.sync {
            Some(SYNC_WORD) => page.row(format_args!(
                "RF OK T{} D{} R{} C{}",
                r.sent, r.went_out, r.heard, self.radio.damaged
            )),
            Some(other) => page.row(format_args!("RF {other:04X} NO")),
            None => page.row(format_args!("RF -- B{}", m.port.get(In::RadioBusy) as u8)),
        }

        let line = m.port.get(In::GpsData) as u8;
        page.row(format_args!("GPS {} ${} R{line}", m.gps.bytes, m.gps.sentences));
    }

    fn draw_gps(&mut self, page: &mut Page) {
        let heading = self.motion.heading(&mut self.m);
        let gps = &self.m.gps;
        match gps.fix {
            Some(fix) => {
                page.row(format_args!("FIX"));
                page.row(format_args!("{} {}", fix.lat, fix.lon));
            }
            None => page.row(format_args!("FIX -")),
        }
        match gps.clock.time {
            Some((hour, minute)) => page.row(format_args!("UTC {hour:02}:{minute:02}")),
            None => page.row(format_args!("UTC ----")),
        }
        if let Some(heading) = heading {
            page.row(format_args!("HDG {}", heading.degrees));
        }
        if let Some(dbm) = self.radios.strength {
            page.row(format_args!("RF {dbm}"));
        }
        page.row(format_args!("EV{:02X} R{}", self.contrast.fine, self.contrast.ratio & 7));
    }
}
