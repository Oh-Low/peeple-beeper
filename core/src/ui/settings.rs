//! Settings, and the owner's name.

use super::chrome::{invert_cut, RIGHT};
use super::editor::Pressed;
use super::{menus, Go, Screen, Ui};
use crate::beeper::Link;
use crate::canvas::{fit, width, Canvas, HEADER_H, HEIGHT};
use crate::hal::{Hal, Note};
use crate::util::{elapsed, text, Text};

const BACK: usize = 0;
pub const NAME: usize = 1;
const TRACKING: usize = 2;
const STATUS: usize = 3;
const ZONE: usize = 4;
const DARK: usize = 5;
const LIGHT: usize = 6;
const VIBE: usize = 7;
const BEEP: usize = 8;
pub const ROWS: usize = 9;

static LABELS: [&str; ROWS] = [
    "BACK", "NAME", "TRACKING", "CLOCK BAT", "TIME ZONE", "DARK MODE", "BACKLIGHT", "VIBE TEST",
    "BEEP TEST",
];

const VISIBLE: usize = 5;
const RULE_X: i32 = 63;

pub struct SettingsPage {
    first: usize,
    /// The knob changes the chosen setting and not which one is chosen.
    editing: bool,
    vibe_since: Option<u32>,
    beeping: bool,
}

impl SettingsPage {
    pub const fn new() -> Self {
        SettingsPage { first: 0, editing: false, vibe_since: None, beeping: false }
    }

    pub fn release(&mut self) {
        self.editing = false;
    }

    pub fn stop_tests(&mut self, hal: &mut dyn Hal) {
        self.vibe_since = None;
        self.beeping = false;
        hal.vibe(0);
        hal.tone(Note::B7, 0);
    }

    /// The motor runs for a quarter of a second in every half. The tone is steady.
    pub fn tick_tests(&mut self, hal: &mut dyn Hal) {
        if let Some(since) = self.vibe_since {
            let phase = elapsed(hal.now(), since) % 500;
            hal.vibe(250_u32.saturating_sub(phase) as u16);
        }
        if self.beeping {
            hal.tone(Note::B7, u16::MAX);
        }
    }
}

impl Ui {
    pub(super) fn open_settings(&mut self) {
        self.go(Screen::Settings, NAME);
        self.settings.first = 0;
        self.settings.release();
    }

    pub(super) fn back_settings(&mut self, hal: &mut dyn Hal) {
        if self.settings.editing {
            self.settings.release();
        } else {
            self.settings.stop_tests(hal);
            self.go(Screen::Menu, menus::SETTINGS);
        }
    }

    /// Returns false when the knob is choosing a row.
    pub(super) fn turn_setting(&mut self, dir: i32) -> bool {
        if self.settings.editing {
            if self.sel == ZONE {
                self.zone = (self.zone + dir as i8).clamp(-12, 14);
            } else {
                self.light.mode = self.light.mode.turned(dir);
            }
        }
        self.settings.editing
    }

    pub(super) fn press_settings(&mut self, link: &mut Link, hal: &mut dyn Hal) -> Go {
        match self.sel {
            BACK => {
                self.settings.stop_tests(hal);
                self.go(Screen::Menu, menus::SETTINGS);
                return Go::Out;
            }
            NAME => {
                self.settings.stop_tests(hal);
                self.screen = Screen::EditName;
                self.editor.open(link.us.name(), 15, false);
                return Go::In;
            }
            TRACKING => link.locate.open = !link.locate.open,
            STATUS => self.show_status = !self.show_status,
            DARK => self.dark = !self.dark,
            ZONE | LIGHT => self.settings.editing = !self.settings.editing,
            VIBE => self.settings.vibe_since = Some(hal.now()),
            _ => self.settings.beeping = true,
        }
        Go::Stay
    }

    pub(super) fn press_name(&mut self, link: &mut Link) -> Go {
        if self.editor.press() != Pressed::Done {
            return Go::Stay;
        }
        link.us.set_name(self.editor.text());
        self.go(Screen::Settings, NAME);
        Go::Out
    }

    fn setting_value(&self, link: &Link, row: usize) -> Text<40> {
        let on = |on| if on { text!("on") } else { text!("off") };
        match row {
            NAME => text!("{}", link.us.name()),
            TRACKING if link.locate.open => text!("open"),
            TRACKING => text!("ask"),
            STATUS => on(self.show_status),
            ZONE if self.zone == 0 => text!("GMT"),
            ZONE => text!("GMT{:+}", self.zone),
            DARK => on(self.dark),
            LIGHT => text!("{}", self.light.mode.label()),
            VIBE => on(self.settings.vibe_since.is_some()),
            BEEP => on(self.settings.beeping),
            _ => Text::EMPTY,
        }
    }

    pub(super) fn draw_settings(&mut self, c: &mut Canvas, link: &Link) {
        c.header("SETTINGS");
        let first = &mut self.settings.first;
        *first = (*first).clamp((self.sel + 1).saturating_sub(VISIBLE), self.sel);
        let first = *first;

        for (row, y) in (first..ROWS).zip((12..).step_by(10)).take(VISIBLE) {
            c.small(4, y, LABELS[row]);
            let value = self.setting_value(link, row);
            let value = fit(value.as_bytes(), 60);
            let w = width(value);
            c.small(RIGHT + 1 - w, y, value);
            if row == self.sel && self.settings.editing {
                c.invert(RIGHT - w, y - 1, w + 2, 8);
            } else if row == self.sel {
                invert_cut(c, 1, y - 1, 61, 8);
            }
        }
        c.vline(RULE_X, HEADER_H, HEIGHT - HEADER_H);
    }
}
