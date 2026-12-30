//! The Beeple page: pick a mascot, see its stats, and play games with it.

use super::chrome::{self, mark, Rows, Time};
use super::editor::Pressed;
use super::stats::{Stat, BEST_FRIEND, FOR_GAME};
use super::{menus, Go, Screen, Ui};
use crate::canvas::{width, wrap, Canvas, Font, Pane, WIDTH};
use crate::games::music::Pick;
use crate::games::{fishing, speed_lock};
use crate::hal::Hal;
use crate::mascots;
use crate::sketches;
use crate::util::{elapsed, text, Name, Text};

const HALF: i32 = WIDTH / 2;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Select,
    Stats,
    Games,
}

impl Tab {
    const ALL: [Tab; 3] = [Tab::Select, Tab::Stats, Tab::Games];

    fn label(self) -> &'static str {
        ["Select", "Stats", "Games"][self as usize]
    }

    /// Where the part under the choice starts.
    fn body_y(self) -> i32 {
        [32, 29, 33][self as usize]
    }

    fn choices(self) -> usize {
        [mascots::COUNT, SPANS.len(), GAMES.len()][self as usize]
    }
}

static SPANS: [&str; 2] = ["Today", "All time"];
const TODAY: usize = 0;

/// Each with where its label goes.
static GAMES: [(&str, i32); 4] =
    [("Fishing", 21), ("Farming", 19), ("Music", 23), ("Speed Lock", 10)];
const FISHING: usize = 0;
const FARMING: usize = 1;
const MUSIC: usize = 2;

struct Turn {
    from: usize,
    dir: i32,
    at: u32,
}

pub struct BeeplePage {
    tab: usize,
    /// The knob changes what is in the tab and not which tab it is.
    inside: bool,
    span: usize,
    game: usize,
    turn: Option<Turn>,
}

impl BeeplePage {
    pub const fn new() -> Self {
        BeeplePage { tab: 0, inside: false, span: TODAY, game: FISHING, turn: None }
    }

    fn tab(&self) -> Tab {
        Tab::ALL[self.tab]
    }

    fn turning(&self, now: u32) -> Option<&Turn> {
        self.turn.as_ref().filter(|t| elapsed(now, t.at) < super::SLIDE_MS)
    }
}

impl Ui {
    pub(super) fn open_beeple(&mut self) {
        self.screen = Screen::Beeple;
        self.beeple.tab = 0;
        self.beeple.inside = false;
        self.beeple.turn = None;
    }

    fn choice(&mut self) -> &mut usize {
        match self.beeple.tab() {
            Tab::Select => &mut self.mascot,
            Tab::Stats => &mut self.beeple.span,
            Tab::Games => &mut self.beeple.game,
        }
    }

    pub fn is_on_stats(&self) -> bool {
        self.screen == Screen::Beeple && !self.is_in_game() && self.beeple.tab() == Tab::Stats
    }

    /// Which game the knob is on, while it changes that.
    pub fn picking_game(&self) -> Option<usize> {
        let page = &self.beeple;
        let picking = self.screen == Screen::Beeple && !self.is_in_game() && page.inside;
        (picking && page.tab() == Tab::Games).then_some(page.game)
    }

    /// Whether the knob changes the chosen Beeple.
    pub fn is_picking_beeple(&self) -> bool {
        let page = &self.beeple;
        self.screen == Screen::Beeple && !self.is_in_game() && page.inside && page.tab() == Tab::Select
    }

    pub(super) fn turn_beeple(&mut self, hal: &mut dyn Hal, dir: i32) {
        let now = hal.now();
        if self.fishing.playing() {
            return;
        }
        if self.farming.playing() {
            return self.farming.turn(dir);
        }
        if self.lock.playing() {
            return self.lock.turn(hal, dir);
        }
        if self.music.open {
            return self.music.turn(dir);
        }
        if self.beeple.turning(now).is_some() {
            return;
        }
        let (at, n) = if self.beeple.inside {
            let n = self.beeple.tab().choices();
            (self.choice(), n)
        } else {
            (&mut self.beeple.tab, Tab::ALL.len())
        };
        let from = *at;
        *at = (from as i32 + dir).rem_euclid(n as i32) as usize;
        self.beeple.turn = Some(Turn { from, dir, at: now });
    }

    pub(super) fn press_beeple(&mut self, hal: &mut dyn Hal) -> Go {
        let now = hal.now();
        if self.music.open {
            match self.music.picked() {
                Some(Pick::Save) => {
                    self.screen = Screen::NameSong;
                    self.editor.open("", 15, false);
                }
                Some(Pick::Load) => self.go(Screen::PickSong, 0),
                _ => {
                    self.music.press(hal);
                    return Go::Stay;
                }
            }
            self.music.quiet(hal);
            return Go::In;
        }
        if self.fishing.playing() {
            self.fishing.press(hal);
        } else if self.farming.playing() {
            self.farming.press(now);
        } else if self.lock.playing() {
            let shut = !self.lock.is_open();
            self.lock.press(hal);
            if shut && self.lock.is_open() {
                self.stats.befriend(now, self.mascot, FOR_GAME);
            }
        } else if self.beeple.turning(now).is_some() {
        } else if !self.beeple.inside {
            self.beeple.inside = true;
        } else if self.beeple.tab() == Tab::Games {
            match self.beeple.game {
                FISHING => self.fishing.show_title(),
                FARMING => self.farming.start(now),
                MUSIC => {
                    self.music.play(&self.rings[self.mascot], now);
                    self.stats.befriend(now, self.mascot, FOR_GAME);
                }
                _ => self.lock.show_title(),
            }
        }
        Go::Stay
    }

    pub(super) fn back_beeple(&mut self, hal: &mut dyn Hal) {
        if self.music.open {
            self.music.back(hal);
        } else if self.fishing.playing() && self.fishing.back(hal)
            || self.lock.playing() && self.lock.back(hal)
        {
            // Up one level, and still in the game.
        } else if self.is_in_game() {
            self.stop_games(hal);
        } else {
            self.beeple.turn = None;
            if !core::mem::take(&mut self.beeple.inside) {
                self.go(Screen::Menu, menus::BEEPLE);
            }
        }
    }

    pub(super) fn stop_games(&mut self, hal: &mut dyn Hal) {
        if self.music.open {
            self.music.stop(hal);
        }
        if self.fishing.playing() {
            self.fishing.stop(hal);
        }
        if self.farming.playing() {
            self.farming.stop(hal);
        }
        if self.lock.playing() {
            self.lock.stop(hal);
        }
    }

    /// Whether tipping the pager steers something.
    pub fn is_tilt_steered(&self) -> bool {
        self.fishing.fighting()
    }

    pub(super) fn tick_games(&mut self, hal: &mut dyn Hal) {
        // A notice ends a game.
        if self.screen != Screen::Beeple {
            self.fishing.dismiss();
            self.farming.dismiss();
            self.lock.dismiss();
            return;
        }
        let (fighting, flying) = (self.fishing.fighting(), self.farming.flying());
        let carrots = self.farming.carrots();
        self.fishing.tick(hal);
        self.farming.tick(hal);
        self.lock.tick(hal);
        // A fight ends only with a catch, and a flight only with a crash.
        let caught = fighting && !self.fishing.fighting();
        let crashed = flying && !self.farming.flying();
        let hooked = self.farming.carrots() - carrots;
        let now = hal.now();
        if caught {
            self.stats.add(now, self.mascot, Stat::Fish, 1);
        }
        if hooked > 0 {
            self.stats.add(now, self.mascot, Stat::Carrots, hooked as u32);
        }
        if caught || crashed {
            self.stats.befriend(now, self.mascot, FOR_GAME);
        }
        // Moving the pager is not a touch, and a flight can go a while without one.
        if self.fishing.fighting() || self.farming.flying() || self.lock.is_timed() {
            self.light.hold(hal.now());
        }
    }

    /// The button of the song maker that the C version does not have.
    pub fn is_on_instrument(&self) -> bool {
        self.is_in_music() && self.music.picked() == Some(Pick::Instrument)
    }

    pub fn is_in_music(&self) -> bool {
        self.screen == Screen::Beeple && self.music.open
    }

    pub(super) fn tick_music(&mut self, hal: &mut dyn Hal) {
        match self.screen {
            Screen::Beeple if self.music.open => {
                self.song_open = true;
                return self.music.tick(hal);
            }
            Screen::NameSong | Screen::PickSong => {}
            // Under a notice it stops sounding but stays open.
            _ if self.held.is_some() => {}
            _ => self.music.open = false,
        }
        self.keep_ringtone();
    }

    // --- Songs ---

    pub(super) fn back_to_music(&mut self, now: u32) {
        self.screen = Screen::Beeple;
        self.music.resume(now);
    }

    pub(super) fn press_name_song(&mut self, now: u32) -> Go {
        if self.editor.press() != Pressed::Done {
            return Go::Stay;
        }
        let name = Name::new(self.editor.text());
        if !name.is_empty() {
            self.songs.save(self.music.song(name));
        }
        self.back_to_music(now);
        Go::Out
    }

    pub(super) fn press_song(&mut self, now: u32) -> Go {
        let Some(song) = self.songs.get(self.sel) else { return Go::Stay };
        self.music.play(song, now);
        self.screen = Screen::Beeple;
        Go::Out
    }

    pub(super) fn draw_songs(&self, c: &mut Canvas, time: Time) {
        let top = chrome::page(c, "Pick song!", time);
        if self.songs.is_empty() {
            c.small(2, top, "no songs");
        }
        chrome::list(c, Rows::below(c, top, 1), self.songs.len(), self.sel, |c, i, y| {
            c.small_clipped(2, y, self.songs[i].name, c.width() - 4)
        });
    }

    // --- Ringtones ---

    /// The last song open with a mascot is what it rings with. This waits until the song maker is
    /// left or covered, since every change is a write to flash.
    pub(super) fn keep_ringtone(&mut self) {
        if core::mem::take(&mut self.song_open) {
            self.rings[self.mascot] = self.music.song(Name::EMPTY);
        }
    }

    // --- Drawing ---

    /// Games are always drawn wide.
    pub fn is_in_game(&self) -> bool {
        self.screen == Screen::Beeple
            && (self.music.open
                || self.fishing.playing()
                || self.farming.playing()
                || self.lock.playing())
    }

    pub fn is_fishing(&self) -> bool {
        self.screen == Screen::Beeple && self.fishing.playing()
    }

    pub fn is_on_fishing_title(&self) -> bool {
        self.is_fishing() && self.fishing.is_on_title()
    }

    pub(super) fn draw_beeple(&self, c: &mut Canvas, now: u32) {
        if self.music.open {
            return self.music.draw(c);
        }
        if self.fishing.is_on_title() {
            let caught = self.stats.live.ever[self.mascot][Stat::Fish as usize];
            return fishing::draw_title(c, now, count_text(caught));
        }
        if self.fishing.playing() {
            return self.fishing.draw(c, now);
        }
        if self.farming.playing() {
            return self.farming.draw(c);
        }
        if self.lock.playing() {
            return self.lock.draw(c, now);
        }

        let page = &self.beeple;
        let tab = page.tab();
        let turn = page.turning(now);
        let slide = |c: &mut Canvas, x, y, draw: &dyn Fn(&mut Canvas, bool)| {
            let Some(turn) = turn else { return draw(c, true) };
            let (mut from, mut to) = (Canvas::with_up(c.up()), Canvas::with_up(c.up()));
            draw(&mut from, false);
            draw(&mut to, true);
            let shift = elapsed(now, turn.at) as i32 * HALF / super::SLIDE_MS as i32;
            // Down to the end of the half that `y` is in.
            let pane = Pane { x, y, w: HALF, h: HALF - y % HALF };
            c.slide_pane(&pane, &from, &to, shift * turn.dir);
        };
        // Only the part that is changing slides. `new` is which of the two to draw.
        let before = |new: bool, now: usize| match turn {
            Some(turn) if !new => turn.from,
            _ => now,
        };

        if page.inside && tab == Tab::Select {
            let (x, y) = chrome::picture_half(c);
            slide(c, x, y, &|c, new| menus::draw_mascot(c, before(new, self.mascot)));
        } else {
            menus::draw_mascot(c, self.mascot);
        }
        // No time here, since it would cover the picture.
        chrome::title(c, "BEEPLE");
        draw_label(c, 13, tab.label(), !page.inside);

        if page.inside {
            self.draw_choice(c, tab, true);
            let chosen = match tab {
                Tab::Select => self.mascot,
                Tab::Stats => page.span,
                Tab::Games => page.game,
            };
            slide(c, 0, tab.body_y(), &|c, new| self.draw_body(c, tab, before(new, chosen)));
        } else {
            slide(c, 0, 21, &|c, new| {
                let tab = Tab::ALL[before(new, page.tab)];
                self.draw_choice(c, tab, false);
                self.draw_body(c, tab, if tab == Tab::Stats { page.span } else { page.game });
            });
        }
    }

    fn draw_choice(&self, c: &mut Canvas, tab: Tab, marked: bool) {
        match tab {
            Tab::Select => draw_label(c, 22, mascots::ALL[self.mascot].name, marked),
            Tab::Stats => draw_label(c, 22, SPANS[self.beeple.span], marked),
            Tab::Games => {
                let (label, x) = GAMES[self.beeple.game];
                c.small(x, 21, label);
                if marked {
                    mark(c, x, 21, label);
                }
            }
        }
    }

    fn draw_body(&self, c: &mut Canvas, tab: Tab, choice: usize) {
        match tab {
            Tab::Select => draw_flavor(c),
            Tab::Stats => self.draw_stats(c, choice == TODAY),
            Tab::Games => match choice {
                FISHING => c.rows(9, 33, &sketches::FISHING),
                FARMING => c.rows(2, 35, &sketches::FARM),
                MUSIC => c.rows(23, 34, &sketches::MUSIC),
                _ => speed_lock::draw_icon(c),
            },
        }
    }

    /// Of the chosen mascot. Friendship is how it is now, so it is the same in both views.
    fn draw_stats(&self, c: &mut Canvas, today: bool) {
        let m = self.mascot;
        let (steps, stats) = (&self.steps.live, &self.stats.live);
        let steps = if today { steps.today } else { steps.ever }[m];
        let counts = if today { &stats.today } else { &stats.ever }[m];
        let count = |stat: Stat| counts[stat as usize];

        c.rows(3, 30, &sketches::BATTERY);
        c.small(14, 29, count_text(steps));
        c.rows(2, 38, &sketches::HEART);
        c.rows(14, 38, &sketches::BAR_EMPTY);
        let level = (stats.friendship[m] as u32 * 15).div_ceil(BEST_FRIEND as u32) as i32;
        c.invert(15, 39, level, 5);
        c.rows(2, 47, &sketches::MAIL);
        c.small(14, 47, count_text(count(Stat::Beeps)));
        c.rows(2, 56, &sketches::CLOCK);
        let outside = count(Stat::OutsideMinutes);
        c.small(14, 56, if outside == 0 { text!("0 hr") } else { span_text(outside * 60) });

        c.rows(34, 29, &sketches::SPARK);
        c.small(46, 29, count_text(count(Stat::Tracked)));
        c.rows(34, 37, &sketches::BOLT);
        let average = count(Stat::ClearSeconds).checked_div(count(Stat::Cleared));
        c.small(46, 38, average.map_or(text!("--"), span_text));
        c.rows(34, 47, &sketches::FIGURE);
        c.small(46, 48, count_text(count(Stat::Fish)));
        c.rows(37, 56, &sketches::CARROT);
        c.small(46, 56, count_text(count(Stat::Carrots)));
        (29..62).step_by(2).for_each(|y| c.set(34, y));
    }
}

/// Centered in the left half.
fn draw_label(c: &mut Canvas, y: i32, label: &str, marked: bool) {
    let x = ((HALF - width(label)) / 2).max(6);
    c.small(x, y, label);
    if marked {
        mark(c, x, y, label);
    }
}

/// Stands in until each mascot has words of its own.
fn draw_flavor(c: &mut Canvas) {
    const WORDS: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit.";
    let mut lines: [&[u8]; 4] = [b""; 4];
    let n = wrap(WORDS.as_bytes(), 58, &mut lines);
    for (line, y) in lines[..n].iter().zip((32..).step_by(8)) {
        c.text(Font::Small, 3, y, line);
    }
}

/// At most five characters.
fn count_text(n: u32) -> Text<40> {
    let short = |unit: u32, letter| text!("{}.{}{letter}", n / unit, n % unit / (unit / 10));
    match n {
        0..=9_999 => text!("{n}"),
        10_000..=99_999 => short(1_000, 'k'),
        100_000..=999_999 => text!("{}k", n / 1_000),
        1_000_000..=9_999_999 => short(1_000_000, 'm'),
        10_000_000..=999_999_999 => text!("{}m", n / 1_000_000),
        _ => short(1_000_000_000, 'b'),
    }
}

/// In the largest unit that fits, rounded down.
fn span_text(seconds: u32) -> Text<40> {
    let hours = seconds / 3600;
    match seconds {
        0..60 => text!("{seconds} s"),
        60..3600 => text!("{} m", seconds / 60),
        _ if hours < 100 => text!("{hours} hr"),
        _ => text!("{} d", hours / 24),
    }
}
