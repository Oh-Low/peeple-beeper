//! A song maker: 16 beats across and 9 notes up, played round and round.

use crate::canvas::{width, Canvas, Font};
use crate::hal::{Hal, Note};
use crate::sound::{Instrument, Sound};
use crate::ui::chrome;
use crate::util::{elapsed, reached, text, Name};

pub const COLUMNS: usize = 16;
const ROWS: usize = 9;
pub const SONGS_MAX: usize = 16;
const BPM_MIN: u8 = 80;
const BPM_MAX: u8 = 140;
const BPM_STEP: u8 = 10;
/// Silence at the end of a beat, so a repeated note starts again.
const REST_MS: u16 = 40;
/// How long a note sounds when it is placed.
const PLACE_MS: u16 = 120;
/// Long enough to tell what the instrument does.
const PLACE_LONG_MS: u16 = 300;
const SHORT_SLIDE_MS: u16 = 70;

/// The top row first.
#[rustfmt::skip]
static KEYS: [(&str, [Note; ROWS]); 8] = {
    use Note::*;
    [
        ("Cm",    [D8, C8, Bb7, Ab7, G7, F7, Eb7, D7, C7]),
        ("C",     [D8, C8, B7, A7, G7, F7, E7, D7, C7]),
        ("Am",    [B7, A7, G7, F7, E7, D7, C7, B6, A6]),
        ("G",     [A7, G7, Fs7, E7, D7, C7, B6, A6, G6]),
        ("D",     [E8, D8, Cs8, B7, A7, G7, Fs7, E7, D7]),
        ("Em",    [Fs8, E8, D8, C8, B7, A7, G7, Fs7, E7]),
        ("F",     [G7, F7, E7, D7, C7, Bb6, A6, G6, F6]),
        ("F Lyd", [G7, F7, E7, D7, C7, B6, A6, G6, F6]),
    ]
};

static SLIDES: [&str; 3] = ["Off", "Short", "Long"];

/// What is saved of a song.
#[derive(Clone, Copy)]
pub struct Song {
    pub name: Name,
    pub bpm: u8,
    pub key: u8,
    pub slide: u8,
    pub instrument: Instrument,
    /// One for each beat. Bit 0 is the top row.
    pub beats: [u16; COLUMNS],
}

impl Song {
    pub const EMPTY: Song = Song {
        name: Name::EMPTY,
        bpm: BPM_MIN,
        key: 0,
        slide: 0,
        instrument: Instrument::Beep,
        beats: [0; COLUMNS],
    };

    /// Puts anything out of range back to its first setting.
    fn checked(mut self) -> Song {
        if !(BPM_MIN..=BPM_MAX).contains(&self.bpm) || !(self.bpm - BPM_MIN).is_multiple_of(BPM_STEP) {
            self.bpm = BPM_MIN;
        }
        if self.key as usize >= KEYS.len() {
            self.key = 0;
        }
        if self.slide as usize >= SLIDES.len() {
            self.slide = 0;
        }
        self
    }
}

/// Saved songs, oldest first.
pub struct Songs {
    rows: [Song; SONGS_MAX],
    len: usize,
}

impl Songs {
    pub const fn new() -> Self {
        Songs { rows: [Song::EMPTY; SONGS_MAX], len: 0 }
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// Adds at the end. The oldest goes if there is no room.
    pub fn push(&mut self, song: Song) {
        if self.len == SONGS_MAX {
            self.rows.rotate_left(1);
        } else {
            self.len += 1;
        }
        self.rows[self.len - 1] = song;
    }

    /// Replaces a song with the same name.
    pub fn save(&mut self, song: Song) {
        match self.rows[..self.len].iter_mut().find(|s| s.name == song.name) {
            Some(row) => *row = song,
            None => self.push(song),
        }
    }
}

impl core::ops::DerefMut for Songs {
    fn deref_mut(&mut self) -> &mut [Song] {
        &mut self.rows[..self.len]
    }
}

impl core::ops::Deref for Songs {
    type Target = [Song];
    fn deref(&self) -> &[Song] {
        &self.rows[..self.len]
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Play,
    Edit,
    Slide,
    Tempo,
    Key,
    Instrument,
    Save,
    Load,
}

static PICKS: [Pick; 8] = {
    use Pick::*;
    [Play, Edit, Slide, Tempo, Key, Instrument, Save, Load]
};

/// Plays the beats of a song.
struct Player {
    song: Song,
    /// The note sounding now, for the next one to slide from.
    voice: Option<Note>,
    col: usize,
    /// The first beat has played since `at` was last set by hand.
    started: bool,
    /// When the next beat is.
    at: u32,
}

impl Player {
    const fn new(song: Song, col: usize, at: u32) -> Self {
        Player { song, voice: None, col, started: false, at }
    }

    /// Plays the current beat again, from now.
    fn restart(&mut self, now: u32) {
        self.voice = None;
        self.started = false;
        self.at = now;
    }

    fn beat_ms(&self) -> u32 {
        60_000 / self.song.bpm as u32
    }

    fn note(&self, row: usize) -> Note {
        KEYS[self.song.key as usize].1[row]
    }

    /// How many beats to move on by, when the next one is due.
    fn due(&mut self, now: u32) -> Option<usize> {
        if !reached(now, self.at) {
            return None;
        }
        let beat = self.beat_ms();
        let late = elapsed(now, self.at);
        // The first deadline plays this beat. A later one moves on to the next.
        let beats = late / beat + self.started as u32;
        self.started = true;
        self.at = now.wrapping_sub(late % beat).wrapping_add(beat);
        Some(beats as usize)
    }

    fn play_beat(&mut self, hal: &mut dyn Hal) {
        // The buzzer plays one note at a time, so the highest wins.
        match self.rows(self.col).next() {
            Some(row) => self.sound(hal, row, self.beat_ms() as u16),
            None => self.quiet(hal),
        }
    }

    /// The rows of a beat that have a note, the highest first.
    fn rows(&self, col: usize) -> impl DoubleEndedIterator<Item = usize> {
        let beat = self.song.beats[col];
        (0..ROWS).filter(move |row| beat & (1 << row) != 0)
    }

    /// The note of a row, as the instrument plays it in that beat.
    fn strike(&self, col: usize, row: usize, ms: u16) -> Sound {
        let instrument = self.song.instrument;
        match instrument {
            // From the lowest up.
            Instrument::Chords => {
                Sound::new(instrument, self.rows(col).rev().map(|row| self.note(row)), ms)
            }
            Instrument::Trill => {
                let next = if row == 0 { 1 } else { row - 1 };
                Sound::new(instrument, [self.note(row), self.note(next)], ms)
            }
            _ => Sound::new(instrument, [self.note(row)], ms),
        }
    }

    fn sound(&mut self, hal: &mut dyn Hal, row: usize, ms: u16) {
        let note = self.note(row);
        let slide = match self.song.slide {
            1 => SHORT_SLIDE_MS,
            2 => ms / 2,
            _ => 0,
        };
        let sound = self.strike(self.col, row, if slide > 0 { ms } else { ms - REST_MS });
        // Several notes at once have nothing to slide from.
        let slides = slide > 0 && self.song.instrument != Instrument::Chords;
        hal.play(match self.voice.filter(|&from| slides && from != note) {
            Some(from) => sound.sliding(from, slide),
            None => sound,
        });
        self.voice = Some(note);
    }

    fn quiet(&mut self, hal: &mut dyn Hal) {
        self.voice = None;
        silence(hal);
    }
}

/// Plays a song once, for a notice.
pub struct Ring {
    player: Player,
    /// The last beat with a note.
    last: usize,
    playing: bool,
}

impl Ring {
    pub const fn new() -> Self {
        Ring { player: Player::new(Song::EMPTY, 0, 0), last: 0, playing: false }
    }

    /// Starts from the first note. Returns false for a song with none.
    pub fn start(&mut self, song: &Song, now: u32) -> bool {
        let has_note = |beat: &u16| beat & ((1 << ROWS) - 1) != 0;
        let first = song.beats.iter().position(has_note);
        self.playing = first.is_some();
        self.last = song.beats.iter().rposition(has_note).unwrap_or(0);
        self.player = Player::new(song.checked(), first.unwrap_or(0), now);
        self.playing
    }

    /// Leaves the buzzer alone if it was not ringing.
    pub fn stop(&mut self, hal: &mut dyn Hal) {
        if core::mem::take(&mut self.playing) {
            silence(hal);
        }
    }

    pub fn tick(&mut self, hal: &mut dyn Hal) {
        if !self.playing {
            return;
        }
        let Some(beats) = self.player.due(hal.now()) else { return };
        self.player.col += beats;
        if self.player.col > self.last {
            self.stop(hal);
        } else {
            self.player.play_beat(hal);
        }
    }
}

pub struct Music {
    pub open: bool,
    paused: bool,
    /// The knob is on the buttons and not on the grid.
    picking: bool,
    pick: usize,
    row: usize,
    col: usize,
    player: Player,
}

impl Music {
    pub const fn new() -> Self {
        Music {
            open: false,
            paused: false,
            picking: false,
            pick: 0,
            row: 0,
            col: 0,
            player: Player::new(Song::EMPTY, 0, 0),
        }
    }

    fn start(&mut self, now: u32) {
        let player = Player::new(self.player.song, 0, now);
        *self = Music { open: true, pick: self.pick, player, ..Self::new() };
    }

    pub fn play(&mut self, song: &Song, now: u32) {
        self.player.song = song.checked();
        self.start(now);
    }

    pub fn song(&self, name: Name) -> Song {
        Song { name, ..self.player.song }
    }

    pub fn stop(&mut self, hal: &mut dyn Hal) {
        self.open = false;
        silence(hal);
    }

    pub fn quiet(&mut self, hal: &mut dyn Hal) {
        self.player.quiet(hal);
    }

    /// Back from another screen. The grid is where it was.
    pub fn resume(&mut self, now: u32) {
        self.open = true;
        self.player.restart(now);
    }

    /// The button the knob is on.
    pub fn picked(&self) -> Option<Pick> {
        self.picking.then(|| PICKS[self.pick])
    }

    /// Up and down one column, then on to the next.
    pub fn turn(&mut self, dir: i32) {
        let step = |at: usize, n: usize| (at as i32 + dir).rem_euclid(n as i32) as usize;
        if self.picking {
            self.pick = step(self.pick, PICKS.len());
        } else {
            let at = step(self.col * ROWS + self.row, COLUMNS * ROWS);
            (self.col, self.row) = (at / ROWS, at % ROWS);
        }
    }

    pub fn back(&mut self, hal: &mut dyn Hal) {
        if self.picking {
            self.stop(hal);
        } else if self.col == 0 {
            self.picking = true;
            self.pick = 0;
        } else {
            self.col -= 1;
        }
    }

    pub fn press(&mut self, hal: &mut dyn Hal) {
        let player = &mut self.player;
        let song = &mut player.song;
        match self.picking.then(|| PICKS[self.pick]) {
            Some(Pick::Play) => {
                self.paused = !self.paused;
                if self.paused {
                    player.quiet(hal);
                } else {
                    player.restart(hal.now());
                }
            }
            Some(Pick::Edit) => self.picking = false,
            Some(Pick::Slide) => song.slide = (song.slide + 1) % SLIDES.len() as u8,
            Some(Pick::Key) => song.key = (song.key + 1) % KEYS.len() as u8,
            Some(Pick::Instrument) => {
                song.instrument = song.instrument.next();
                // Otherwise the next beat lets it be heard.
                if self.paused {
                    let notes = [ROWS - 1, ROWS - 3, ROWS - 5].map(|row| player.note(row));
                    hal.play(Sound::new(player.song.instrument, notes, PLACE_LONG_MS));
                }
            }
            Some(Pick::Tempo) => {
                song.bpm = if song.bpm >= BPM_MAX { BPM_MIN } else { song.bpm + BPM_STEP };
                if player.started {
                    player.at = hal.now().wrapping_add(player.beat_ms());
                }
            }
            // The screens open for these.
            Some(Pick::Save | Pick::Load) => {}
            None => {
                let bit = 1 << self.row;
                song.beats[self.col] ^= bit;
                if song.beats[self.col] & bit != 0 {
                    let beep = song.instrument == Instrument::Beep;
                    let ms = if beep { PLACE_MS } else { PLACE_LONG_MS };
                    hal.play(player.strike(self.col, self.row, ms));
                }
                self.col = (self.col + 1) % COLUMNS;
            }
        }
    }

    pub fn tick(&mut self, hal: &mut dyn Hal) {
        if !self.open || self.paused {
            return;
        }
        if let Some(beats) = self.player.due(hal.now()) {
            self.player.col = (self.player.col + beats % COLUMNS) % COLUMNS;
            self.player.play_beat(hal);
        }
    }

    // --- Drawing ---

    pub fn draw(&self, c: &mut Canvas) {
        chrome::title(c, "Write a song!");
        let picked = self.picked();
        let mut button = |x, y, label: &[u8], pick| {
            c.small(x, y, label);
            if picked == Some(pick) {
                c.invert(x, y, width(label), Font::Small.height());
            }
        };
        let song = &self.player.song;
        button(106, 3, if self.paused { b"Sing" } else { b"Pause" }, Pick::Play);
        button(2, 14, b"Edit", Pick::Edit);
        let slide = text!("Sld: {}", SLIDES[song.slide as usize]);
        button(2, 22, slide.as_bytes(), Pick::Slide);
        button(2, 30, text!("BPM: {}", song.bpm).as_bytes(), Pick::Tempo);
        button(2, 46, song.instrument.label().as_bytes(), Pick::Instrument);
        button(2, 54, b"Save", Pick::Save);
        button(22, 54, b"Load", Pick::Load);

        let key = KEYS[song.key as usize].0;
        c.small(2, 38, "Key:");
        c.small(19, 38, key);
        if picked == Some(Pick::Key) {
            c.invert(2, 38, 17 + width(key), Font::Small.height());
        }

        draw_grid(c);
        for (col, beat) in song.beats.iter().enumerate() {
            for row in (0..ROWS).filter(|row| beat & (1 << row) != 0) {
                let (x, y) = cell(col, row);
                c.hline(x + 2, y + 2, 2);
                c.hline(x + 2, y + 3, 2);
            }
        }
        if !self.picking {
            let (x, y) = cell(self.col, self.row);
            c.invert(x + 1, y + 1, CELL - 1, CELL - 1);
        }
        let (x, y) = cell(self.player.col, ROWS);
        c.hline(x + 2, y + 1, 2);
    }
}

fn silence(hal: &mut dyn Hal) {
    hal.tone(Note::C7, 0);
}

const CELL: i32 = 5;

fn cell(col: usize, row: usize) -> (i32, i32) {
    (43 + col as i32 * CELL, 14 + row as i32 * CELL)
}

fn draw_grid(c: &mut Canvas) {
    for row in 0..=ROWS {
        let (x, y) = cell(0, row);
        c.hline(x, y, COLUMNS as i32 * CELL + 1);
    }
    for col in 0..=COLUMNS {
        for row in 0..ROWS {
            let (x, y) = cell(col, row);
            // Every fourth line is whole. The others leave a gap, so a note sits in open space.
            if col % 4 == 0 {
                c.vline(x, y + 1, 4);
            } else {
                c.set(x, y + 1);
                c.set(x, y + 4);
            }
        }
    }
}
