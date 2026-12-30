//! Everything on the screen, and what the knob and Back do to it.
//!
//! This file has the parts every screen shares: which one is showing, notices that cover it, and
//! the slide from one to the next. The other files each have a group of screens.

mod beeple;
pub mod chrome;
pub mod clock;
pub mod editor;
mod find;
pub mod mail;
mod menus;
mod settings;
pub mod stats;
pub mod steps;

use crate::beeper::Link;
use crate::canvas::{Canvas, Edge};
use crate::contacts::{NodeId, QuickMessages};
use crate::games::music::{Music, Ring, Song, Songs};
use crate::games::{farming::Farming, fishing::Fishing, speed_lock::SpeedLock};
use crate::hal::{Hal, Knob, Note};
use crate::mascots;
use crate::motion::Upright;
use crate::util::{elapsed, Name, Newest};
use beeple::BeeplePage;
use clock::Light;
use editor::Editor;
use find::FindPage;
use mail::{Received, Sent, KEPT_MAX};
use settings::SettingsPage;
use stats::{Stat, Stats};
use steps::Steps;

const SLIDE_MS: u32 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Menu,
    Inbox,
    /// One received message.
    Read,
    Outbox,
    /// One sent message.
    ReadSent,
    PickContact,
    PickMessage,
    WriteMessage,
    Sending,
    Sent,
    /// The first try was not answered. More are made.
    NotFound,
    /// A message just arrived.
    Alert,
    Peeple,
    Pair,
    /// Pick who to locate.
    Locate,
    Locating,
    Located,
    /// Someone wants to locate this pager.
    AskTrack,
    /// Someone is locating this pager.
    Tracked,
    /// Who can locate this pager without asking.
    Tracks,
    Beeple,
    NameSong,
    PickSong,
    Settings,
    EditName,
}

/// How a press moved between screens, which decides the slide.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Go {
    Stay,
    In,
    Out,
}

/// What a notice is covering.
#[derive(Clone, Copy)]
struct Place {
    screen: Screen,
    sel: usize,
    reading: usize,
}

struct Slide {
    from: Canvas,
    to: Screen,
    at: u32,
    go: Go,
}

pub struct Ui {
    screen: Screen,
    /// The chosen row, on screens with a list.
    sel: usize,
    /// The open message.
    reading: usize,
    held: Option<Place>,
    slide: Option<Slide>,
    /// How the pager is held.
    upright: Upright,

    pub inbox: Newest<Received, KEPT_MAX>,
    pub outbox: Newest<Sent, KEPT_MAX>,
    /// Messages not cleared yet: this many at the top of the inbox, shown oldest first.
    waiting: usize,
    /// Cleared since the first of them came up.
    cleared: usize,
    flash_at: u32,

    compose_to: NodeId,
    sending_to: Name,
    heard_at: Option<i8>,
    pub quick: QuickMessages,
    pub editor: Editor,

    find: FindPage,
    settings: SettingsPage,
    beeple: BeeplePage,
    pub fishing: Fishing,
    farming: Farming,
    pub lock: SpeedLock,
    music: Music,
    pub songs: Songs,
    /// The last song open with each mascot, which it rings with. One with no notes is the plain beep.
    pub rings: [Song; mascots::COUNT],
    /// The song maker has been showing since `rings` was last brought up to date.
    song_open: bool,
    ring: Ring,
    pub steps: Steps,
    pub stats: Stats,

    /// Show the time and battery above the menus.
    pub show_status: bool,
    /// Hours from GMT.
    pub zone: i8,
    pub dark: bool,
    pub mascot: usize,
    pub light: Light,
}

impl Ui {
    pub const fn new() -> Self {
        Ui {
            screen: Screen::Menu,
            sel: 0,
            reading: 0,
            held: None,
            slide: None,
            upright: Upright::new(),
            inbox: Newest::new(Received::BLANK),
            outbox: Newest::new(Sent::BLANK),
            waiting: 0,
            cleared: 0,
            flash_at: 0,
            compose_to: [0; 8],
            sending_to: Name::EMPTY,
            heard_at: None,
            quick: QuickMessages::new(),
            editor: Editor::new(),
            find: FindPage::new(),
            settings: SettingsPage::new(),
            beeple: BeeplePage::new(),
            fishing: Fishing::new(),
            farming: Farming::new(),
            lock: SpeedLock::new(),
            music: Music::new(),
            songs: Songs::new(),
            rings: [Song::EMPTY; mascots::COUNT],
            song_open: false,
            ring: Ring::new(),
            steps: Steps::new(),
            stats: Stats::new(),
            show_status: true,
            zone: 0,
            dark: false,
            mascot: 0,
            light: Light::new(),
        }
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    fn go(&mut self, screen: Screen, sel: usize) {
        self.screen = screen;
        self.sel = sel;
    }

    /// Whether letters are being entered, so the bench can pass on its keyboard.
    pub fn is_typing(&self) -> bool {
        matches!(self.screen, Screen::EditName | Screen::WriteMessage | Screen::NameSong)
    }

    /// Types a letter from a keyboard, where there is one.
    pub fn insert(&mut self, c: u8) {
        if self.is_typing() {
            self.editor.insert(c);
        }
    }

    pub fn delete(&mut self) {
        if self.is_typing() {
            self.editor.delete();
        }
    }

    pub fn finish_pairing(&mut self) {
        self.waiting = 0;
        self.cleared = 0;
        self.held = None;
        self.go(Screen::Peeple, menus::ADD);
    }

    // --- Notices ---

    /// Remembers this place. A second notice keeps the first one's.
    fn hold(&mut self) {
        let here = Place { screen: self.screen, sel: self.sel, reading: self.reading };
        self.held.get_or_insert(here);
    }

    /// Goes to the next message, or to what was under the notices.
    fn leave_notice(&mut self, now: u32) {
        if self.waiting > 0 {
            self.show_alert(now);
            return;
        }
        self.cleared = 0;
        let Some(place) = self.held.take() else { return };
        self.go(place.screen, place.sel);
        self.reading = place.reading;
        self.find.held_since = None;
        if self.screen == Screen::Beeple && self.music.open {
            self.music.resume(now);
        }
    }

    /// Buzzes and rings, and stops the tests in Settings from doing the same.
    fn announce(&mut self, hal: &mut dyn Hal) {
        self.settings.release();
        self.settings.stop_tests(hal);
        hal.vibe(250);
        self.ring.stop(hal);
        self.keep_ringtone();
        if !self.ring.start(&self.rings[self.mascot], hal.now()) {
            hal.tone(Note::B7, 80);
        }
        self.light.wake(hal);
    }

    // --- Every step ---

    pub fn tick(&mut self, link: &mut Link, hal: &mut dyn Hal) {
        self.tick_locate(link, hal);
        let accel = self.steps.tick(hal, self.zone, self.mascot);
        let outside = link.locate.take_outside_minutes();
        if outside > 0 {
            self.stats.add(hal.now(), self.mascot, Stat::OutsideMinutes, outside);
        }
        self.stats.tick(hal.now(), self.steps.new_day);
        // Moving the pager in a game is not turning the screen.
        let is_moved = self.is_tilt_steered() || self.lock.is_locked();
        if let Some(accel) = accel.filter(|_| !is_moved) {
            self.upright.read(&accel, hal.now());
        }
        self.tick_games(hal);
        self.tick_send(link, hal);
    }

    /// Runs after presses are read.
    pub fn tick_after_input(&mut self, hal: &mut dyn Hal) {
        if self.screen == Screen::Beeple {
            self.fishing.expire(hal);
        }
        self.tick_music(hal);
        self.ring.tick(hal);
    }

    // --- Knob and Back ---

    pub fn input(&mut self, link: &mut Link, hal: &mut dyn Hal) {
        let mut touched = false;
        self.end_slide(hal.now());
        if hal.back() {
            touched = true;
            self.ring.stop(hal);
            let before = self.screen;
            self.back(link, hal);
            if before == Screen::PickMessage && self.screen == Screen::PickContact {
                drop_turns(hal);
            } else if self.screen != before {
                self.start_slide(hal, Go::Out);
            }
        }
        if self.sliding(hal.now()) {
            touched |= drop_turns(hal);
        }
        while let Some(event) = hal.knob() {
            touched = true;
            // Letting go does not count, since the press may have been before the notice.
            if event != Knob::Release {
                self.ring.stop(hal);
            }
            match event {
                Knob::Clockwise => self.turn(link, hal, 1),
                Knob::CounterClockwise => self.turn(link, hal, -1),
                Knob::Release => {}
                Knob::Press => {
                    if matches!(self.screen, Screen::Pair | Screen::Sending | Screen::Locating) {
                        continue;
                    }
                    let before = self.screen;
                    let go = self.press(link, hal);
                    if go != Go::Stay {
                        self.start_slide(hal, go);
                    }
                    // Turns made before the new screen showed were not meant for it.
                    let picked = before == Screen::PickContact && self.screen != before;
                    if go != Go::Stay || picked || self.screen == Screen::Beeple {
                        drop_turns(hal);
                        break;
                    }
                }
            }
        }
        if touched {
            self.light.wake(hal);
        }
    }

    fn turn(&mut self, link: &Link, hal: &mut dyn Hal, dir: i32) {
        let rows = match self.screen {
            Screen::Menu => menus::MAIN_ROWS,
            Screen::Peeple => menus::PEEPLE_ROWS,
            Screen::Inbox => self.inbox.len(),
            Screen::Outbox => self.outbox.len(),
            Screen::PickContact => link.contacts.len(),
            // The last row is for writing one.
            Screen::PickMessage => self.quick.len() + 1,
            // The first row is Back.
            Screen::Locate => link.contacts.len() + 1,
            Screen::AskTrack => 2,
            Screen::Tracks => find::who_can_see(&link.locate, hal.now()).count(),
            Screen::PickSong => self.songs.len(),
            Screen::Settings => {
                if self.turn_setting(dir) {
                    return;
                }
                settings::ROWS
            }
            Screen::Read | Screen::ReadSent => {
                let read = self.screen == Screen::Read;
                let n = if read { self.inbox.len() } else { self.outbox.len() };
                if n > 0 {
                    self.reading = (self.reading as i32 + dir).rem_euclid(n as i32) as usize;
                }
                return;
            }
            Screen::EditName | Screen::WriteMessage | Screen::NameSong => {
                return self.editor.turn(dir)
            }
            Screen::Beeple => return self.turn_beeple(hal, dir),
            Screen::Alert
            | Screen::Pair
            | Screen::Sending
            | Screen::Sent
            | Screen::NotFound
            | Screen::Locating
            | Screen::Located
            | Screen::Tracked => return,
        };
        let sel = self.sel as i32 + dir;
        self.sel = match sel {
            ..=-1 => rows.saturating_sub(1),
            n if n as usize >= rows => 0,
            n => n as usize,
        };
    }

    fn press(&mut self, link: &mut Link, hal: &mut dyn Hal) -> Go {
        match self.screen {
            Screen::Menu => self.press_menu(),
            Screen::Peeple => self.press_peeple(link, hal),
            Screen::Inbox => self.press_inbox(),
            Screen::Outbox => self.press_outbox(link, hal),
            Screen::Read => self.press_read(hal.now()),
            Screen::ReadSent => self.press_read_sent(link, hal),
            Screen::Alert => {
                self.reading = self.waiting.saturating_sub(1);
                self.screen = Screen::Read;
                Go::In
            }
            Screen::PickContact => self.press_contact(link),
            Screen::PickMessage => self.press_message(link, hal),
            Screen::WriteMessage => self.press_write(link, hal),
            Screen::Sent | Screen::NotFound => {
                self.leave_send(hal.now());
                if self.screen == Screen::Outbox {
                    Go::Out
                } else {
                    Go::Stay
                }
            }
            Screen::Locate => self.press_locate(link),
            Screen::Located => {
                self.ask_again(link);
                Go::Stay
            }
            Screen::Tracks => {
                let chosen = find::who_can_see(&link.locate, hal.now()).nth(self.sel);
                if let Some(grant) = chosen {
                    link.locate.revoke(&grant.id);
                }
                Go::Stay
            }
            Screen::AskTrack => {
                self.answer_tracking(link, hal, self.sel == 0);
                Go::Out
            }
            Screen::Tracked => {
                self.leave_notice(hal.now());
                Go::Out
            }
            Screen::Beeple => self.press_beeple(hal),
            Screen::NameSong => self.press_name_song(hal.now()),
            Screen::PickSong => self.press_song(hal.now()),
            Screen::Settings => self.press_settings(link, hal),
            Screen::EditName => self.press_name(link),
            Screen::Pair | Screen::Sending | Screen::Locating => Go::Stay,
        }
    }

    fn back(&mut self, link: &mut Link, hal: &mut dyn Hal) {
        let now = hal.now();
        match self.screen {
            Screen::Menu => {}
            Screen::Inbox => self.go(Screen::Menu, menus::INBOX),
            Screen::Outbox => self.go(Screen::Menu, menus::OUTBOX),
            Screen::PickContact => self.go(Screen::Menu, menus::COMPOSE),
            Screen::Peeple => self.go(Screen::Menu, menus::PEEPLE),
            Screen::Alert => self.clear_alert(now),
            Screen::Read if self.held.is_some() => self.clear_alert(now),
            Screen::Read => self.go(Screen::Menu, menus::INBOX),
            Screen::ReadSent => self.go(Screen::Outbox, self.reading),
            Screen::PickMessage => {
                self.go(Screen::PickContact, link.contacts.position(&self.compose_to).unwrap_or(0))
            }
            Screen::WriteMessage => self.go(Screen::PickMessage, self.quick.len()),
            Screen::Sending | Screen::Sent | Screen::NotFound => self.leave_send(now),
            Screen::Pair => {
                link.pairing.cancel(hal);
                self.go(Screen::Peeple, menus::ADD);
            }
            Screen::Locate => self.go(Screen::Peeple, menus::LOCATE),
            Screen::Tracks => self.go(Screen::Peeple, menus::TRACKS),
            Screen::Locating => {
                link.locate.stop();
                self.open_locate_list(link);
            }
            Screen::Located => {
                if link.locate.is_busy() {
                    link.locate.stop();
                }
                self.open_locate_list(link);
            }
            Screen::AskTrack => self.answer_tracking(link, hal, false),
            Screen::Tracked => self.leave_notice(now),
            Screen::Beeple => self.back_beeple(hal),
            Screen::NameSong | Screen::PickSong => self.back_to_music(now),
            Screen::Settings => self.back_settings(hal),
            Screen::EditName => self.go(Screen::Settings, settings::NAME),
        }
    }

    // --- Drawing ---

    fn start_slide(&mut self, hal: &mut dyn Hal, go: Go) {
        // These are cuts.
        let cut = matches!(self.screen, Screen::Sending | Screen::Alert | Screen::Located);
        self.slide = (!cut).then(|| Slide {
            from: hal.display().clone(),
            to: self.screen,
            at: hal.now(),
            go,
        });
    }

    fn sliding(&self, now: u32) -> bool {
        let live = |s: &Slide| s.to == self.screen && elapsed(now, s.at) < SLIDE_MS;
        self.slide.as_ref().is_some_and(live)
    }

    /// If its time is up, or something else changed the screen.
    fn end_slide(&mut self, now: u32) {
        if !self.sliding(now) {
            self.slide = None;
        }
    }

    pub fn render(&mut self, link: &Link, hal: &mut dyn Hal) {
        self.light.tick(hal);
        if self.screen == Screen::Settings {
            self.settings.tick_tests(hal);
        }
        let up = if self.is_in_game() { Edge::Top } else { self.upright.edge };
        let mut next = Canvas::with_up(up);
        self.draw(&mut next, link, hal);
        if self.dark {
            next.invert_all();
        }

        let now = hal.now();
        self.end_slide(now);
        // What it was sliding from is the wrong way up.
        self.slide.take_if(|slide| slide.from.up() != up);
        if let Some(slide) = &self.slide {
            let shift = (elapsed(now, slide.at) * next.width() as u32 / SLIDE_MS) as i32;
            let shift = if slide.go == Go::Out { -shift } else { shift };
            hal.display().slide(&slide.from, &next, shift);
        } else if *hal.display() != next {
            *hal.display() = next;
        } else {
            return;
        }
        hal.flush();
    }

    fn draw(&mut self, c: &mut Canvas, link: &Link, hal: &mut dyn Hal) {
        let time = clock::local(hal, self.zone).time;
        match self.screen {
            Screen::Menu => self.draw_menu(c, link, hal),
            Screen::Peeple => self.draw_peeple(c, link, hal),
            Screen::Inbox => self.draw_inbox(c, time),
            Screen::Outbox => self.draw_outbox(c, link, time, hal.now()),
            Screen::Read => self.draw_read(c, time),
            Screen::ReadSent => self.draw_read_sent(c, link, time),
            Screen::PickContact => self.draw_compose(c, link, time, false),
            Screen::PickMessage => self.draw_compose(c, link, time, true),
            Screen::Sending | Screen::Sent | Screen::NotFound => self.draw_sending(c),
            Screen::Alert => self.draw_alert(c, hal.now()),
            Screen::Pair => menus::draw_pair(c, link, hal.now()),
            Screen::Locate => self.draw_locate_list(c, link),
            Screen::Locating => self.draw_locating(c, link, hal.now()),
            Screen::Located => self.draw_located(c, link, hal),
            Screen::AskTrack => self.draw_ask_track(c, link),
            Screen::Tracked => self.draw_tracked(c),
            Screen::Tracks => self.draw_tracks(c, link, time, hal.now()),
            Screen::Beeple => self.draw_beeple(c, hal.now()),
            Screen::PickSong => self.draw_songs(c, time),
            Screen::Settings => self.draw_settings(c, link),
            Screen::EditName | Screen::WriteMessage => self.editor.draw(c, "", time),
            Screen::NameSong => self.editor.draw(c, "Name song!", time),
        }
    }
}

/// Empties the knob, and says whether there was anything.
fn drop_turns(hal: &mut dyn Hal) -> bool {
    let mut any = false;
    while hal.knob().is_some() {
        any = true;
    }
    any
}
