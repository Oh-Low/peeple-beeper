//! The C pagers and these, fed the same things at the same times.
//!
//! Ringtones came after the C version. The last song open with a mascot is now kept, and plays for
//! a notice. So the song maker opens only if `music` is set, for a pager that is alone and keeps its
//! mascot, and the kept songs are taken off the end of the save.
//!
//! So did Starlina and Speed Lock. The knob does not go past either end of the first 12 Beeple or the
//! first 3 games, since the next one would differ.
//!
//! The main menu and the Peeple menu have a new look, so their pictures are not compared.
//! The Stats tab has real numbers now, so it is not compared either. Settings has rows for
//! brightness and contrast, so its picture is not compared, and the knob goes straight past them. The song maker
//! has a button for the instrument, and is treated the same way.
//!
//! The time at the top right of other pages has a new frame, so that corner is left out, or the
//! whole top while a page slides.
//!
//! The Beeple are smaller now, so on other pages with one, the half with the picture is left out, or
//! the whole page while it slides.

use beeper::canvas::Canvas;
use beeper::gps::Offset;
use beeper::hal::{Date, Knob, WallClock};
use beeper::mascots::COUNT;
use beeper::ui::Screen;
use sim::Field;
use std::ffi::{c_char, c_int, CString};

mod c {
    use super::*;
    extern "C" {
        pub fn c_start(n: c_int);
        pub fn c_introduce();
        pub fn c_place(i: c_int, east: c_int, north: c_int, sky: bool);
        pub fn c_hold(i: c_int, tilt: c_int, still: bool, heading: c_int);
        pub fn c_accel(i: c_int, set: bool, x: c_int, y: c_int, z: c_int);
        pub fn c_knob(i: c_int, event: c_int);
        pub fn c_back(i: c_int);
        pub fn c_key(i: c_int, key: *const c_char);
        pub fn c_tick(i: c_int, now: u32, h: c_int, m: c_int, y: c_int, mo: c_int, d: c_int);
        pub fn c_display(i: c_int) -> *const u8;
        pub fn c_saved(i: c_int, len: *mut usize) -> *const u8;
        pub fn c_load(i: c_int, bytes: *const u8, len: usize);
        pub fn c_fish(i: c_int, out: *mut c_int);
        pub fn c_outputs(i: c_int, out: *mut u32);
    }
}

/// The last version the C pagers can read.
const C_VERSION: u8 = 17;
/// Each has no name, so a length of 0, then three settings and the beats.
const RINGS_BYTES: usize = COUNT * (1 + 3 + 2 * 16);
/// After those, seven counts for all time and today, and friendship.
const STATS_BYTES: usize = COUNT * (2 * 7 * 4 + 2);
/// How many games the C version has, with Music.
const C_GAMES: usize = 3;
/// How many Beeple the C version has.
const C_COUNT: usize = 12;

/// A save as the C version would write it.
pub fn as_c(saved: &[u8]) -> Vec<u8> {
    let mut out = saved.to_vec();
    if out.get(4).is_some_and(|&version| version > C_VERSION) {
        // The number of songs comes after the steps and 8 bytes of when they were taken.
        let songs = out[steps_at(&out) + 1 + 2 * 4 * COUNT + 8] as usize;
        // After the stats are the brightness, the instrument of each song and
        // ring, and the contrast.
        out.truncate(out.len() - RINGS_BYTES - STATS_BYTES - 1 - songs - COUNT - 1);
        out[4] = C_VERSION;
        // The number of Beeple, then two sets of steps.
        let at = steps_at(&out);
        assert_eq!(out[at] as usize, COUNT);
        let steps = &out[at + 1..at + 1 + 2 * 4 * COUNT];
        let kept: Vec<u8> = steps.chunks(4 * COUNT).flat_map(|s| &s[..4 * C_COUNT]).copied().collect();
        assert!(steps.chunks(4 * COUNT).all(|s| s[4 * C_COUNT..].iter().all(|&b| b == 0)));
        out.splice(at..at + 1 + 2 * 4 * COUNT, kept);
    }
    out
}

/// Where the steps start in a save.
fn steps_at(saved: &[u8]) -> usize {
    let text = |at: usize| at + 1 + saved[at] as usize;
    let many = |at: usize| u16::from_le_bytes([saved[at], saved[at + 1]]);
    let mut at = text(5 + 8);
    let contacts = many(at);
    at = (0..contacts).fold(at + 2, |at, _| text(at + 8) + 16 + 4 + 1);
    let quick = saved[at];
    at = (0..quick).fold(at + 1, |at, _| text(at));
    let inbox = many(at);
    at = (0..inbox).fold(at + 2, |at, _| text(text(at)) + 1 + 4 + 2 + 2);
    let outbox = many(at);
    at = (0..outbox).fold(at + 2, |at, _| text(text(at + 8)) + 1 + 2 + 2 + 8 + 2 + 1);
    // The position, then six settings.
    at + 11 + 6
}

/// The C code keeps its pagers in one place, so only one of these can exist at a time.
pub struct Pair {
    pub field: Field,
    pub now: u32,
    pub clock: WallClock,
    /// Until when each pager's screen may show the C version's numbers that are not a time.
    garbled: Vec<u32>,
    /// Whether the knob was turned since the last tick, and until when that can be sliding.
    turned: Vec<bool>,
    sliding: Vec<u32>,
    /// The last way the knob was turned.
    way: Vec<Knob>,
    /// Until when a menu with the new look may be on the screen, or sliding off it.
    restyled: Vec<u32>,
    /// Until when a page with the time on it may be sliding.
    top_slides: Vec<u32>,
    /// Whether a press may open the song maker.
    pub music: bool,
    /// What was done, to print when the two differ.
    pub log: Vec<String>,
}

impl Pair {
    pub fn new(places: &[Offset], saved: &[Vec<u8>]) -> Pair {
        unsafe { c::c_start(places.len() as c_int) };
        let mut field = Field::default();
        for (i, &place) in places.iter().enumerate() {
            let blob = saved.get(i).cloned().unwrap_or_default();
            unsafe { c::c_load(i as c_int, blob.as_ptr(), blob.len()) };
            field.add_stranger(&((b'A' + i as u8) as char).to_string(), place, |_| blob);
        }
        let clock = WallClock { time: Some((0, 0)), date: None };
        let n = places.len();
        let mut pair = Pair {
            field,
            now: 0,
            clock,
            garbled: vec![0; n],
            turned: vec![false; n],
            sliding: vec![0; n],
            way: vec![Knob::Clockwise; n],
            restyled: vec![0; n],
            top_slides: vec![0; n],
            music: false,
            log: Vec::new(),
        };
        (0..places.len()).for_each(|i| pair.place(i, places[i], true));
        pair
    }

    pub fn introduce(&mut self) {
        self.field.introduce_all();
        unsafe { c::c_introduce() };
    }

    pub fn place(&mut self, i: usize, place: Offset, sky: bool) {
        self.log.push(format!("{i} place {} {} {sky}", place.east, place.north));
        self.field.units[i].place = place;
        self.field.units[i].sky = sky;
        unsafe { c::c_place(i as c_int, place.east, place.north, sky) };
    }

    pub fn hold(&mut self, i: usize, tilt: i32, still: bool, heading: i32) {
        self.log.push(format!("{i} hold {tilt} {still} {heading}"));
        let m = &mut self.field.units[i].machine;
        (m.tilt_deg, m.still, m.heading_deg) = (tilt, still, heading);
        unsafe { c::c_hold(i as c_int, tilt, still, heading) };
    }

    pub fn accel(&mut self, i: usize, accel: Option<(i16, i16, i16)>) {
        self.field.units[i].machine.accel = accel;
        let (x, y, z) = accel.unwrap_or_default();
        unsafe { c::c_accel(i as c_int, accel.is_some(), x as c_int, y as c_int, z as c_int) };
    }

    /// Whether the Games tab is on Music, so that a press might open it.
    pub fn is_on_music(&self, i: usize) -> bool {
        const ICON: (i32, i32) = (23, 34);
        let canvas = &self.field.units[i].machine.canvas;
        let mut icon = Canvas::new();
        icon.rows(ICON.0, ICON.1, &beeper::sketches::MUSIC);
        let same = |x, y| canvas.get(x, y) == icon.get(x, y);
        let dark = !same(ICON.0, ICON.1);
        (ICON.1..ICON.1 + 19).all(|y| (ICON.0..ICON.0 + 20).all(|x| same(x, y) != dark))
    }

    pub fn knob(&mut self, i: usize, event: Knob) {
        let on_beeple = self.screen(i) == Screen::Beeple;
        let ui = &self.field.units[i].beeper.ui;
        match event {
            Knob::Clockwise if ui.is_picking_beeple() && ui.mascot + 1 == C_COUNT => return,
            Knob::CounterClockwise if ui.is_picking_beeple() && ui.mascot == 0 => return,
            Knob::Clockwise if ui.picking_game() == Some(C_GAMES - 1) => return,
            Knob::CounterClockwise if ui.picking_game() == Some(0) => return,
            _ => {}
        }
        let moving = self.turned[i] || self.now < self.sliding[i];
        match event {
            // It could be on its way to Music.
            Knob::Press if !self.music && on_beeple && (moving || self.is_on_music(i)) => return,
            Knob::Clockwise | Knob::CounterClockwise => {
                self.turned[i] = true;
                self.way[i] = event;
            }
            _ => {}
        }
        self.log.push(format!("{i} {event:?}"));
        self.field.units[i].machine.push_knob(event);
        let event = match event {
            Knob::Clockwise => 1,
            Knob::CounterClockwise => 2,
            Knob::Press => 3,
            Knob::Release => 4,
        };
        unsafe { c::c_knob(i as c_int, event) };
    }

    pub fn back(&mut self, i: usize) {
        self.log.push(format!("{i} back"));
        self.field.units[i].machine.push_back();
        unsafe { c::c_back(i as c_int) };
    }

    /// `None` deletes.
    pub fn key(&mut self, i: usize, key: Option<char>) {
        self.log.push(format!("{i} key {key:?}"));
        let beeper = &mut self.field.units[i].beeper;
        let name = match key {
            Some(c) => {
                beeper.ui.insert(c as u8);
                c.to_string()
            }
            None => {
                beeper.ui.delete();
                "Backspace".into()
            }
        };
        let name = CString::new(name).unwrap();
        unsafe { c::c_key(i as c_int, name.as_ptr()) };
    }

    /// The phase, which way the fish is from the crosshair, and its weight in tenths of a pound.
    pub fn fish(&self, i: usize) -> [i32; 4] {
        let mut out = [0; 4];
        unsafe { c::c_fish(i as c_int, out.as_mut_ptr()) };
        out
    }

    pub fn screen(&self, i: usize) -> Screen {
        self.field.units[i].beeper.ui.screen()
    }

    fn is_restyled(&self, i: usize) -> bool {
        matches!(self.screen(i), Screen::Menu | Screen::Peeple | Screen::Settings)
            || self.field.units[i].beeper.ui.is_on_stats()
            || self.field.units[i].beeper.ui.is_fishing()
            || self.field.units[i].beeper.ui.is_in_music()
    }

    /// Whether the right half has a picture of a Beeple.
    fn has_mascot(&self, i: usize) -> bool {
        use Screen::*;
        match self.screen(i) {
            Beeple => !self.field.units[i].beeper.ui.is_in_game(),
            Sending | Sent | NotFound | Alert => true,
            _ => false,
        }
    }

    fn has_time(&self, i: usize) -> bool {
        use Screen::*;
        match self.screen(i) {
            Beeple => !self.field.units[i].beeper.ui.is_in_game(),
            Inbox | Read | Outbox | ReadSent | PickContact | PickMessage | WriteMessage
            | Tracks | NameSong | PickSong | EditName => true,
            _ => false,
        }
    }

    pub fn tick(&mut self, ms: u32) {
        self.now = self.now.wrapping_add(ms);
        let (h, m) = self.clock.time.unwrap_or((255, 255));
        let d = self.clock.date.unwrap_or(Date { year: 0, month: 0, day: 0 });
        for i in 0..self.field.units.len() {
            let screen = self.screen(i);
            // One slide can start from what the last one left on the screen.
            let left = self.now.wrapping_sub(ms) < self.restyled[i];
            let before = self.is_restyled(i);
            let top_left = self.now.wrapping_sub(ms) < self.top_slides[i];
            let had_time = self.has_time(i);
            let had_mascot = self.has_mascot(i);
            // Its fish are the ones in the C version.
            self.field.units[i].beeper.ui.fishing.temper = &beeper::games::pond::WILD;
            let was_fishing = self.field.units[i].beeper.ui.is_fishing();
            self.field.tick(i, self.now, self.clock);
            let on_new = |ui: &beeper::ui::Ui| ui.is_on_new_setting() || ui.is_on_instrument();
            while on_new(&self.field.units[i].beeper.ui) {
                self.field.units[i].machine.push_knob(self.way[i]);
                self.field.tick(i, self.now, self.clock);
            }
            // The C version has no opening page for Fishing, so go straight past it.
            if self.field.units[i].beeper.ui.is_on_fishing_title() {
                let machine = &mut self.field.units[i].machine;
                if was_fishing { machine.push_back() } else { machine.push_knob(Knob::Press) }
                self.field.tick(i, self.now, self.clock);
            }
            if before || self.is_restyled(i) || left && self.screen(i) != screen {
                self.restyled[i] = self.now + 250;
            }
            let changed = self.screen(i) != screen || self.has_time(i) != had_time;
            if changed && (had_mascot || self.has_mascot(i)) {
                self.restyled[i] = self.now + 250;
            }
            if changed && (had_time || self.has_time(i) || top_left) {
                self.top_slides[i] = self.now + 250;
            }
            if std::mem::take(&mut self.turned[i]) {
                self.sliding[i] = self.now + 200;
            }
            if std::env::var("TRACE").is_ok() {
                self.log.push(format!("    {i} at {}: {:?}", self.now, self.screen(i)));
            }
            unsafe {
                c::c_tick(
                    i as c_int, self.now, h as c_int, m as c_int, d.year as c_int, d.month as c_int,
                    d.day as c_int,
                )
            };
            if self.clock.time.is_none() && self.screen(i) == Screen::Located {
                // It can still be sliding away after this.
                self.garbled[i] = self.now + 500;
            }
        }
    }

    /// Panics with both screens if anything a person or a machine could tell apart differs.
    pub fn check(&self) {
        for (i, unit) in self.field.units.iter().enumerate() {
            let m = &unit.machine;
            let theirs = unsafe { std::slice::from_raw_parts(c::c_display(i as c_int), 1024) };
            let rows = if self.now < self.garbled[i] { 128 * 6 } else { 1024 };
            // The time and its frame are in the top 11 rows.
            let from = match () {
                _ if self.now < self.top_slides[i] => 0,
                _ if self.has_time(i) => 102,
                _ => 128,
            };
            let picture = self.has_mascot(i);
            let same = |(at, (a, b)): (usize, (&u8, &u8))| {
                let skip = match at / 128 {
                    _ if picture && at % 128 >= 64 => 0xff,
                    0 if at % 128 >= from => 0xff,
                    1 if at % 128 >= from => 0x07,
                    _ => 0,
                };
                (a ^ b) & !skip == 0
            };
            let pictures = m.canvas.0[..rows].iter().zip(&theirs[..rows]);
            if self.now >= self.restyled[i] && !pictures.enumerate().all(same) {
                self.fail(i, &format!("screens\nRust:\n{}\nC:\n{}", show(&m.canvas.0), show(theirs)));
            }
            let mut len = 0;
            let saved = unsafe { std::slice::from_raw_parts(c::c_saved(i as c_int, &mut len), len) };
            let ours = as_c(&m.saved);
            if ours != saved {
                let at = ours.iter().zip(saved).position(|(a, b)| a != b);
                self.fail(i, &format!(
                    "saves of {} and {len} bytes, at {at:?}\nRust: {}\nC:    {}",
                    ours.len(),
                    ours.escape_ascii(),
                    saved.escape_ascii()
                ));
            }
            let mut c_out = [0; 8];
            unsafe { c::c_outputs(i as c_int, c_out.as_mut_ptr()) };
            let ours = [
                m.random_state,
                m.whisper as u32,
                m.gps_on as u32,
                m.lit as u32,
                m.motor_running() as u32,
            ];
            if ours != c_out[..5] {
                self.fail(i, &format!("random, whisper, gps, light, motor: {ours:?} {c_out:?}"));
            }
            if (m.sound.hz(self.now) == 0) != (c_out[6] == 0) {
                self.fail(i, &format!("sound: {:?} {c_out:?}", m.sound));
            }
        }
    }

    /// Only that they have the same id, which is new when a save could not be read.
    pub fn check_who(&self) {
        for (i, unit) in self.field.units.iter().enumerate() {
            let mut len = 0;
            let saved = unsafe { std::slice::from_raw_parts(c::c_saved(i as c_int, &mut len), 13) };
            if unit.machine.saved[5..13] != saved[5..] {
                self.fail(i, "whether the save was read");
            }
        }
    }

    fn fail(&self, i: usize, what: &str) -> ! {
        let from = self.log.len().saturating_sub(40);
        panic!(
            "pager {i} at {} ms, on {:?}, after {:#?}\ndiffers in {what}",
            self.now,
            self.screen(i),
            &self.log[from..]
        );
    }
}

fn show(bits: &[u8]) -> String {
    let lit = |x: usize, y: usize| bits[y / 8 * 128 + x] >> (y % 8) & 1 != 0;
    let mut out = String::new();
    for y in (0..64).step_by(2) {
        for x in 0..128 {
            out.push([' ', '▀', '▄', '█'][lit(x, y) as usize + 2 * lit(x, y + 1) as usize]);
        }
        out.push('\n');
    }
    out
}
