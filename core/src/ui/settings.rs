//! Settings, and the owner's name.

use super::chrome::invert_cut;
use super::editor::Pressed;
use super::{menus, Go, Screen, Ui};
use crate::beeper::Link;
use crate::canvas::{fit, width, Canvas, HEADER_H};
use crate::hal::{Hal, Note};
use crate::util::{elapsed, text, Text};

const BACK: usize = 0;
pub const NAME: usize = 1;
const TRACKING: usize = 2;
const STATUS: usize = 3;
const ZONE: usize = 4;
const DARK: usize = 5;
const LIGHT: usize = 6;
const BRIGHT: usize = 7;
const CONTRAST: usize = 8;
const VIBE: usize = 9;
const BEEP: usize = 10;
pub const ROWS: usize = 11;

static LABELS: [&str; ROWS] = [
    "BACK", "NAME", "TRACKING", "CLOCK BAT", "TIME ZONE", "DARK MODE", "BACKLIGHT",
    "BRIGHTNESS", "CONTRAST", "VIBE TEST", "BEEP TEST",
];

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

    /// The rows that the C version does not have.
    pub fn is_on_new_setting(&self) -> bool {
        self.is_on_brightness() || self.is_on_contrast()
    }

    pub fn is_on_contrast(&self) -> bool {
        self.screen == Screen::Settings && self.sel == CONTRAST
    }

    pub fn is_on_brightness(&self) -> bool {
        self.screen == Screen::Settings && self.sel == BRIGHT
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
            match self.sel {
                ZONE => self.zone = (self.zone + dir as i8).clamp(-12, 14),
                BRIGHT => self.light.turn_bright(dir),
                CONTRAST => self.light.turn_contrast(dir),
                _ => self.light.mode = self.light.mode.turned(dir),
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
            ZONE | LIGHT | BRIGHT | CONTRAST => self.settings.editing = !self.settings.editing,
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
            BRIGHT => text!("{}%", self.light.bright),
            CONTRAST if self.light.contrast == 0 => text!("0"),
            CONTRAST => text!("{:+}", self.light.contrast),
            VIBE => on(self.settings.vibe_since.is_some()),
            BEEP => on(self.settings.beeping),
            _ => Text::EMPTY,
        }
    }

    pub(super) fn draw_settings(&mut self, c: &mut Canvas, link: &Link) {
        c.header("SETTINGS");
        // A tall page has room for all of them, even with a long value or two under its label.
        let tall = c.is_tall();
        let visible = if tall { ROWS } else { 5 };
        let first = &mut self.settings.first;
        *first = (*first).clamp((self.sel + 1).saturating_sub(visible), self.sel);
        // Turned from wide to tall, there may be room for more above.
        let first = (*first).min(ROWS - visible);
        let right = c.width() - 4;

        // Close enough that every row fits when three values are under their labels. The last one
        // then goes up by 1.
        let (mut y, next_row) = if tall { (11, 9) } else { (12, 10) };
        for row in (first..ROWS).take(visible) {
            c.small(4, y, LABELS[row]);
            let value = self.setting_value(link, row);
            let value = fit(value.as_bytes(), 60);
            let w = width(value);
            let under = tall && 4 + width(LABELS[row]) + 3 + w > right;
            let value_y = if under { y + 8 } else { y };
            c.small(right + 1 - w, value_y, value);
            if row == self.sel && self.settings.editing {
                c.invert(right - w, value_y - 1, w + 2, 8);
            } else if row == self.sel {
                invert_cut(c, 1, y - 1, if tall && !under { right - 2 - w } else { 61 }, 8);
            }
            y = (value_y + if under { 8 } else { next_row }).min(c.height() - 7);
        }
        if !tall {
            c.vline(RULE_X, HEADER_H, c.height() - HEADER_H);
        }
    }
}
