//! Pagers in a desktop window, on a field where distance matters.
//!
//! `bench --picture FILE [KEYS]` presses some keys on the first pager, writes one picture of the
//! window, and quits. `d` and `u` turn the knob, `p` presses it, `b` is Back, and `t` turns the pager.

mod draw;
mod sdl;

use beeper::canvas::Edge;
use beeper::gps::Offset;
use beeper::hal::{Date, Knob, WallClock};
use draw::{Layout, Spot};
use sdl::{Event, Key, Window};
use sim::{Field, UNITS_MAX};
use std::path::PathBuf;

const FRAME_MS: u32 = 16;
/// Feet apart, so the first can hear the second but not the third.
const APART: i32 = 75;
const LOUDNESS: i32 = 5000;

struct Bench {
    window: Window,
    field: Field,
    focus: usize,
    scroll: i32,
    /// `None` keeps nothing.
    folder: Option<PathBuf>,
    /// What is in each unit's file.
    on_disk: Vec<Vec<u8>>,
    /// Where each buzzer is in its wave, out of the sample rate.
    phases: Vec<u32>,
    /// A press began on a screen: how far it was dragged since the last click of the knob, and
    /// whether it moved at all.
    drag: Option<(i32, bool)>,
    /// What is being done to the pager in front, and since when.
    stunt: Option<(Stunt, u32)>,
}

/// For Speed Lock.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stunt {
    /// Upside down and back.
    Flip,
    Shake,
    /// Two raps on the table it lies on.
    Knock,
}

impl Stunt {
    const MS: u32 = 900;

    /// Pressing the key again, or holding it, does not start the same move over. The raps come late
    /// in theirs, so they would never be reached.
    fn start(self, doing: Option<(Stunt, u32)>, now: u32) -> (Stunt, u32) {
        doing
            .filter(|&(stunt, since)| stunt == self && now.wrapping_sub(since) < Self::MS)
            .unwrap_or((self, now))
    }

    fn accel(self, elapsed: u32) -> (i16, i16, i16) {
        match self {
            Stunt::Flip => (0, 0, -1000),
            Stunt::Shake if elapsed % 160 < 80 => (1600, 0, 1000),
            Stunt::Knock if matches!(elapsed, 400..=440 | 650..=690) => (0, 0, 1200),
            Stunt::Shake | Stunt::Knock => (0, 0, 1000),
        }
    }
}

impl Bench {
    fn save_path(&self, id: u32) -> Option<PathBuf> {
        Some(self.folder.as_ref()?.join(format!("pager-{id}.bin")))
    }

    fn add(&mut self) {
        let n = self.field.units.len();
        if n >= UNITS_MAX {
            return;
        }
        let east = self.field.units.iter().map(|u| u.place.east).max().map_or(0, |e| e + APART);
        let name = ((b'A' + n as u8) as char).to_string();
        let mut saved = Vec::new();
        let folder = self.folder.clone();
        self.field.add_stranger(&name, Offset { north: 0, east }, |id| {
            let path = folder.map(|f| f.join(format!("pager-{id}.bin")));
            saved = path.and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
            saved.clone()
        });
        self.on_disk.push(saved);
        self.phases.push(0);
        // A pager reads what it saved on its first tick.
        self.field.tick(n, sdl::ticks(), clock());
        self.field.introduce_all();
    }

    fn remove(&mut self) {
        if self.field.units.len() > 1 {
            self.field.remove_last();
            self.on_disk.pop();
            self.phases.pop();
            self.focus = self.focus.min(self.field.units.len() - 1);
        }
    }

    fn layout(&self) -> Layout {
        Layout::new(self.window.size().0, self.scroll, self.field.units.iter().any(draw::is_on_side))
    }

    fn scroll_to(&mut self, y: i32) {
        let max = draw::scroll_max(&self.layout(), self.field.units.len(), self.window.size().1);
        self.scroll = y.clamp(0, max);
    }

    fn fit_window(&mut self) {
        self.window.set_height(self.layout().height(self.field.units.len()));
        self.scroll_to(self.scroll);
    }

    fn knob(&mut self, event: Knob) {
        self.field.units[self.focus].machine.push_knob(event);
    }

    fn press(&mut self) {
        self.knob(Knob::Press);
        self.knob(Knob::Release);
    }

    fn turn(&mut self, down: bool) {
        self.knob(if down { Knob::Clockwise } else { Knob::CounterClockwise });
    }

    /// The pager in front goes from upright onto one side, then the other.
    fn turn_over(&mut self) {
        let up = &mut self.field.units[self.focus].machine.up;
        *up = Some(match up {
            None | Some(Edge::Top) => Edge::Left,
            Some(Edge::Left) => Edge::Right,
            Some(Edge::Right) => Edge::Top,
        });
    }

    fn move_unit(&mut self, i: usize, east: i32, north: i32) {
        let step = if self.window.shift_held() { 25 } else { 5 };
        let place = &mut self.field.units[i].place;
        place.east = (place.east + east * step).clamp(-9999, 9999);
        place.north = (place.north + north * step).clamp(-9999, 9999);
    }

    fn click(&mut self) {
        let n = self.field.units.len();
        self.drag = None;
        let Some(spot) = self.layout().spot(self.window.mouse(), n) else { return };
        match spot {
            Spot::Add => {
                self.add();
                self.fit_window();
                self.scroll_to(i32::MAX);
                return;
            }
            Spot::Remove => {
                self.remove();
                self.fit_window();
                return;
            }
            Spot::Panel(_) => return,
            Spot::Screen(i)
            | Spot::Move(i, ..)
            | Spot::Tip(i)
            | Spot::Shake(i)
            | Spot::Sky(i)
            | Spot::Sample(i)
            | Spot::Turn(i)
            | Spot::Face(i, _) => self.focus = i,
        }
        let turn = if self.window.shift_held() { 45 } else { 15 };
        let unit = &mut self.field.units[self.focus];
        match spot {
            Spot::Screen(_) => self.drag = Some((0, false)),
            Spot::Move(i, east, north) => self.move_unit(i, east, north),
            Spot::Tip(_) => unit.machine.tilt_deg = if unit.machine.tilt_deg > 20 { 0 } else { 25 },
            Spot::Shake(_) => unit.machine.still = !unit.machine.still,
            Spot::Sky(_) => unit.sky = !unit.sky,
            Spot::Sample(_) => unit.beeper.link.locate.listen_soon(sdl::ticks()),
            Spot::Turn(_) => {
                self.turn_over();
                self.fit_window();
            }
            Spot::Face(_, way) => {
                let degrees = &mut unit.machine.heading_deg;
                *degrees = (*degrees + way * turn).rem_euclid(360);
            }
            Spot::Add | Spot::Remove | Spot::Panel(_) => {}
        }
    }

    fn wheel(&mut self, up: i32) {
        match self.layout().spot(self.window.mouse(), self.field.units.len()) {
            Some(Spot::Screen(i)) => {
                self.focus = i;
                self.turn(up < 0);
            }
            None | Some(Spot::Add | Spot::Remove) => self.scroll_to(self.scroll - up * 48),
            Some(
                Spot::Panel(i)
                | Spot::Move(i, ..)
                | Spot::Tip(i)
                | Spot::Shake(i)
                | Spot::Sky(i)
                | Spot::Sample(i)
                | Spot::Turn(i)
                | Spot::Face(i, _),
            ) => {
                self.focus = i;
                self.move_unit(i, 0, up.signum());
            }
        }
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Quit => {}
            Event::MouseDown => self.click(),
            Event::MouseUp => {
                if let Some((_, false)) = self.drag.take() {
                    self.press();
                }
            }
            Event::Drag(down) => {
                let Some((so_far, moved)) = self.drag else { return };
                let so_far = so_far + down;
                (0..so_far.abs() / 8).for_each(|_| self.turn(down > 0));
                self.drag = Some((so_far % 8, moved || down != 0));
            }
            Event::Wheel(up) => self.wheel(up),
            Event::Key(Key::Up) => self.turn(false),
            Event::Key(Key::Down) => self.turn(true),
            Event::Key(Key::PageUp) => self.scroll_to(self.scroll - self.layout().row_h()),
            Event::Key(Key::PageDown) => self.scroll_to(self.scroll + self.layout().row_h()),
            Event::Key(Key::Escape) => self.field.units[self.focus].machine.push_back(),
            Event::Key(Key::Enter) => self.press(),
            Event::Key(Key::Backspace) => self.field.units[self.focus].beeper.ui.delete(),
            // Space is a press, and j and k turn the knob, so those cannot be typed.
            Event::Key(Key::Space) => self.press(),
            Event::Letter(b' ') => {}
            Event::Letter(b'j') => self.turn(true),
            Event::Letter(b'k') => self.turn(false),
            Event::Letter(b'f') if self.is_cracking() => self.start_stunt(Stunt::Flip),
            Event::Letter(b's') if self.is_cracking() => self.start_stunt(Stunt::Shake),
            Event::Letter(b't') if self.is_cracking() => self.start_stunt(Stunt::Knock),
            Event::Letter(letter) => self.field.units[self.focus].beeper.ui.insert(letter),
        }
    }

    fn start_stunt(&mut self, stunt: Stunt) {
        self.stunt = Some(stunt.start(self.stunt, sdl::ticks()));
    }

    /// Whether the pager in front has a lock to crack.
    fn is_cracking(&self) -> bool {
        self.field.units[self.focus].beeper.ui.lock.is_locked()
    }

    fn tick(&mut self, now: u32) {
        let clock = clock();
        self.stunt = self.stunt.filter(|&(_, since)| now.wrapping_sub(since) < Stunt::MS);
        let cracking = self.is_cracking();
        let (right, down) = self.window.arrows_held();
        for i in 0..self.field.units.len() {
            let unit = &mut self.field.units[i];
            // The arrow keys tip the pager in front while it fights a fish.
            unit.machine.accel = unit.beeper.ui.is_tilt_steered().then(|| {
                const TIP: i32 = 250;
                let held = (i == self.focus) as i32 * TIP;
                ((-right * held) as i16, (down * held) as i16, 1000)
            });
            if i == self.focus && cracking {
                const TURN: i32 = 4;
                let degrees = &mut unit.machine.heading_deg;
                *degrees = (*degrees + right * TURN).rem_euclid(360);
                let stunt = self.stunt.map(|(stunt, since)| stunt.accel(now.wrapping_sub(since)));
                unit.machine.accel = stunt;
            }
            self.field.tick(i, now, clock);
            self.save(i);
        }
        self.play(now);
    }

    fn save(&mut self, i: usize) {
        let unit = &self.field.units[i];
        if unit.machine.saved == self.on_disk[i] {
            return;
        }
        let Some(path) = self.save_path(unit.id) else { return };
        if let Err(e) = std::fs::write(&path, &unit.machine.saved) {
            eprintln!("{}: {e}", path.display());
        }
        self.on_disk[i].clone_from(&unit.machine.saved);
    }

    /// Keeps a little more than one frame of sound waiting.
    fn play(&mut self, now: u32) {
        let Some(waiting) = self.window.audio_waiting() else { return };
        let rate = self.window.audio_rate;
        let wanted = (rate / 1000 * FRAME_MS * 5 / 2) as usize;
        let mut samples = vec![0i32; wanted.saturating_sub(waiting)];
        for (unit, phase) in self.field.units.iter().zip(&mut self.phases) {
            for (i, sample) in (0..).zip(&mut samples) {
                let Some(wave) = unit.machine.sound.wave(now + i * 1000 / rate) else {
                    *phase = 0;
                    continue;
                };
                *phase = (*phase + wave.hz as u32) % rate;
                // Around 0 whatever the width is, so that a fade does not thump.
                let (high, width) = (*phase * 1000 < rate * wave.width as u32, wave.width as i32);
                *sample += LOUDNESS * (if high { 1000 - width } else { -width }) / 500;
            }
        }
        let samples: Vec<_> = samples.iter().map(|&s| s.clamp(-32767, 32767) as i16).collect();
        self.window.play(&samples);
    }

    fn draw(&mut self) {
        self.scroll_to(self.scroll);
        draw::draw(&self.window, &self.layout(), &self.field, self.focus);
    }
}

fn clock() -> WallClock {
    let [year, month, day, hour, minute] = sdl::local_time();
    WallClock {
        time: Some((hour as u8, minute as u8)),
        date: Some(Date { year: year as u16, month: month as u8, day: day as u8 }),
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let picture = match args.next().as_deref() {
        None => None,
        Some("--picture") => {
            let file = args.next().ok_or("--picture needs a file name")?;
            Some((file, args.next().unwrap_or_default()))
        }
        Some(other) => return Err(format!("unknown option {other}")),
    };

    let (w, h) = draw::START_SIZE;
    let window = Window::open("Peeple Beeper", w, h, draw::SMALLEST)?;
    // Apart from the C version's saves, since it cannot read these.
    let folder = match picture {
        Some(_) => None,
        None => sdl::save_folder("Peeple", "Beeper Rust").map(PathBuf::from),
    };
    let mut bench = Bench {
        window,
        field: Field::default(),
        focus: 0,
        scroll: 0,
        folder,
        on_disk: Vec::new(),
        phases: Vec::new(),
        drag: None,
        stunt: None,
    };
    (0..3).for_each(|_| bench.add());

    if let Some((file, keys)) = picture {
        let mut now = sdl::ticks();
        for key in keys.chars().chain([' ']) {
            match key {
                'd' => bench.turn(true),
                'u' => bench.turn(false),
                'p' => bench.press(),
                'b' => bench.field.units[0].machine.push_back(),
                't' => bench.turn_over(),
                _ => {}
            }
            for _ in 0..20 {
                now += FRAME_MS;
                bench.tick(now);
            }
        }
        bench.fit_window();
        bench.draw();
        return std::fs::write(&file, bench.window.picture()).map_err(|e| format!("{file}: {e}"));
    }

    let mut next = sdl::ticks();
    loop {
        while let Some(event) = bench.window.poll() {
            if event == Event::Quit {
                return Ok(());
            }
            bench.handle(event);
        }
        let early = next.wrapping_sub(sdl::ticks()) as i32;
        if early > 0 {
            sdl::sleep(early as u32);
        }
        let now = sdl::ticks();
        next = now.wrapping_add(FRAME_MS);
        bench.tick(now);
        bench.draw();
        bench.window.show();
    }
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Stunt;

    #[test]
    fn a_held_key_still_raps_twice() {
        let (mut doing, mut raps, mut was_up) = (None, 0, false);
        for now in (0..Stunt::MS).step_by(16) {
            let (stunt, since) = Stunt::Knock.start(doing, now);
            doing = Some((stunt, since));
            let up = stunt.accel(now - since).2 > 1000;
            raps += (up && !was_up) as u32;
            was_up = up;
        }
        assert_eq!(raps, 2);
        // It can be done again, and another move takes over at once.
        assert!(Stunt::Knock.start(doing, Stunt::MS) == (Stunt::Knock, Stunt::MS));
        assert!(Stunt::Flip.start(doing, 100) == (Stunt::Flip, 100));
    }
}
