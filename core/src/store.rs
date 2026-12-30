//! What is kept while the pager is off. Section 13 of the master document lists the format. The C
//! version stopped at version 17, so it cannot read what this one writes.

use crate::beeper::Link;
use crate::contacts::{Contact, CONTACTS_MAX, SAVED_MAX};
use crate::games::music::{Song, COLUMNS, SONGS_MAX};
use crate::hal::Fix;
use crate::mascots;
use crate::radio::frames::known_mascot;
use crate::radio::locate::TimedFix;
use crate::sound::Instrument;
use crate::ui::chrome::Time;
use crate::ui::clock::{LightMode, Stamp};
use crate::ui::mail::{Received, Sent, State, KEPT_MAX};
use crate::ui::stats::{Counts, Tallies, BEST_FRIEND, STATS};
use crate::ui::steps::{Day, Tally};
use crate::ui::Ui;
use crate::util::{Name, Text};

const MAGIC: [u8; 4] = *b"PB01";
const VERSION: u8 = 24;
/// How many Beeple there were before version 20, which keeps the number.
const FIRST_BEEPLE: usize = 12;
/// Stands for a time, a mascot, or a signal strength that is not known.
const NO_TIME: u8 = 255;
const NO_MASCOT: u8 = 255;
const NO_STRENGTH: i8 = 127;

pub fn hash(bytes: &[u8]) -> u32 {
    let step = |h: u32, b: &u8| (h ^ *b as u32).wrapping_mul(16777619);
    bytes.iter().fold(2166136261, step) ^ bytes.len() as u32
}

// --- Writing ---

struct Writer<'a> {
    out: &'a mut [u8],
    at: usize,
    full: bool,
}

impl Writer<'_> {
    fn raw(&mut self, bytes: &[u8]) {
        match self.out.get_mut(self.at..self.at + bytes.len()) {
            Some(room) if !self.full => {
                room.copy_from_slice(bytes);
                self.at += bytes.len();
            }
            _ => self.full = true,
        }
    }

    fn u8(&mut self, n: u8) {
        self.raw(&[n]);
    }

    fn u16(&mut self, n: u16) {
        self.raw(&n.to_le_bytes());
    }

    fn u32(&mut self, n: u32) {
        self.raw(&n.to_le_bytes());
    }

    fn text<const N: usize>(&mut self, t: &Text<N>) {
        self.u8(t.len() as u8);
        self.raw(t.as_bytes());
    }

    fn time(&mut self, time: Time) {
        let (hour, minute) = time.unwrap_or((NO_TIME, NO_TIME));
        self.raw(&[hour, minute]);
    }

    fn month_day(&mut self, stamp: &Stamp) {
        let (month, day) = stamp.month_day.unwrap_or((0, 0));
        self.raw(&[month, day]);
    }
}

/// Returns the length, or `None` if there is nothing to save yet. If it does not all fit, the
/// oldest messages are dropped: received ones first, then sent ones.
pub fn encode(link: &Link, ui: &mut Ui, out: &mut [u8]) -> Option<usize> {
    link.us.id?;
    loop {
        let mut w = Writer { out: &mut *out, at: 0, full: false };
        write_all(&mut w, link, ui);
        if !w.full {
            return Some(w.at);
        }
        if !ui.inbox.is_empty() {
            ui.inbox.drop_oldest();
        } else if !ui.outbox.is_empty() {
            ui.outbox.drop_oldest();
        } else {
            return None;
        }
    }
}

fn write_all(w: &mut Writer, link: &Link, ui: &Ui) {
    w.raw(&MAGIC);
    w.u8(VERSION);
    w.raw(&link.us.id());
    w.text(&link.us.chosen_name());

    w.u16(link.contacts.len() as u16);
    for c in link.contacts.iter() {
        w.raw(&c.id);
        w.text(&c.name);
        w.raw(&c.key);
        w.u32(c.paired_at);
        w.u8(c.mascot.unwrap_or(NO_MASCOT));
    }

    w.u8(ui.quick.saved.len() as u8);
    ui.quick.saved.iter().for_each(|text| w.text(text));

    w.u16(ui.inbox.len() as u16);
    for m in ui.inbox.iter() {
        w.text(&m.from);
        w.text(&m.text);
        w.u8(m.strength as u8);
        w.u32(m.at);
        w.time(m.when.time);
        w.month_day(&m.when);
    }

    w.u16(ui.outbox.len() as u16);
    for m in ui.outbox.iter() {
        w.raw(&m.to);
        w.text(&m.name);
        w.text(&m.text);
        w.u8(m.state as u8);
        w.time(m.when.time);
        w.time(m.delivered);
        w.raw(&m.id.unwrap_or_default());
        w.month_day(&m.when);
        w.u8(m.strength.unwrap_or(NO_STRENGTH) as u8);
    }

    let ours = link.locate.ours;
    let fix = ours.unwrap_or(TimedFix { fix: Fix::default(), hour: 0, minute: 0 });
    w.u8(ours.is_some() as u8);
    w.u32(fix.fix.lat as u32);
    w.u32(fix.fix.lon as u32);
    w.raw(&[fix.hour, fix.minute]);
    w.u8(link.locate.open as u8);

    w.u8(ui.show_status as u8);
    w.u8(ui.dark as u8);
    w.u8(ui.mascot as u8);
    w.u8(ui.light.mode as u8);
    w.u8(ui.zone as u8);

    let Tally { ever, today, day } = &ui.steps.saved;
    w.u8(mascots::COUNT as u8);
    ever.iter().chain(today).for_each(|&n| w.u32(n));
    w.u8(day.known as u8);
    w.u16(day.minute);
    w.u8(day.zone as u8);
    w.u16(day.year);
    w.raw(&[day.month, day.day]);

    w.u8(ui.songs.len() as u8);
    for song in ui.songs.iter().chain(&ui.rings) {
        w.text(&song.name);
        w.raw(&[song.bpm, song.key, song.slide]);
        song.beats.iter().for_each(|&beat| w.u16(beat));
    }

    let Tallies { ever, today, friendship } = &ui.stats.saved;
    ever.iter().chain(today).flatten().for_each(|&n| w.u32(n));
    friendship.iter().for_each(|&n| w.u16(n));

    w.u8(ui.light.bright);

    ui.songs.iter().chain(&ui.rings).for_each(|song| w.u8(song.instrument as u8));

    w.u8(ui.light.contrast as u8);
}

// --- Reading ---

struct Reader<'a> {
    left: &'a [u8],
    version: u8,
}

impl Reader<'_> {
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (bytes, left) = self.left.split_first_chunk()?;
        self.left = left;
        Some(*bytes)
    }

    fn u8(&mut self) -> Option<u8> {
        self.array().map(|[n]| n)
    }

    fn flag(&mut self) -> Option<bool> {
        self.u8().map(|n| n != 0)
    }

    fn u16(&mut self) -> Option<u16> {
        self.array().map(u16::from_le_bytes)
    }

    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    fn text<const N: usize>(&mut self) -> Option<Text<N>> {
        let n = self.u8()? as usize;
        let (bytes, left) = self.left.split_at_checked(n)?;
        self.left = left;
        (n <= N).then(|| Text::new(bytes))
    }

    /// How many rows follow. More than `max` is not a save of ours.
    fn count(&self, n: usize, max: usize) -> Option<usize> {
        (n <= max).then_some(n)
    }

    fn time(&mut self) -> Option<Time> {
        let [hour, minute] = self.array()?;
        Some((hour < 24 && minute < 60).then_some((hour, minute)))
    }

    fn month_day(&mut self) -> Option<Option<(u8, u8)>> {
        let [month, day] = self.array()?;
        Some((month != 0).then_some((month, day)))
    }

    /// Reads something added in a later version, or takes what stands in for it.
    fn since<T>(
        &mut self,
        version: u8,
        otherwise: T,
        read: impl FnOnce(&mut Self) -> Option<T>,
    ) -> Option<T> {
        if self.version >= version {
            read(self)
        } else {
            Some(otherwise)
        }
    }

    fn contact(&mut self) -> Option<Contact> {
        Some(Contact {
            id: self.array()?,
            name: self.text()?,
            key: self.array()?,
            paired_at: self.u32()?,
            mascot: self.since(8, NO_MASCOT, Self::u8).map(known_mascot)?,
        })
    }

    fn received(&mut self) -> Option<Received> {
        Some(Received {
            from: self.text()?,
            text: self.text()?,
            strength: self.u8()? as i8,
            at: self.u32()?,
            when: Stamp {
                time: self.since(2, Some((0, 0)), Self::time)?,
                month_day: self.since(17, None, Self::month_day)?,
            },
            mascot: None,
        })
    }

    fn sent(&mut self) -> Option<Sent> {
        let to = self.array()?;
        let (name, text) = (self.text()?, self.text()?);
        // A send that was cut off by turning the pager off has failed.
        let state =
            if self.u8()? == State::Delivered as u8 { State::Delivered } else { State::Failed };
        let time = self.since(2, Some((0, 0)), Self::time)?;
        let delivered = self.since(2, None, Self::time)?;
        let id = self.since(16, [0; 8], Self::array)?;
        let month_day = self.since(17, None, Self::month_day)?;
        let strength = self.since(17, NO_STRENGTH, |r| r.u8().map(|n| n as i8))?;
        Some(Sent {
            to,
            name,
            text,
            state,
            when: Stamp { time, month_day },
            delivered,
            strength: (strength != NO_STRENGTH).then_some(strength),
            id: (id != [0; 8]).then_some(id),
        })
    }

    /// One for each of the first `beeple`.
    fn counts(&mut self, beeple: usize) -> Option<[u32; mascots::COUNT]> {
        let mut out = [0; mascots::COUNT];
        for n in &mut out[..beeple] {
            *n = self.u32()?;
        }
        Some(out)
    }

    fn stats(&mut self, beeple: usize) -> Option<Counts> {
        let mut out = [[0; STATS]; mascots::COUNT];
        for n in out[..beeple].iter_mut().flatten() {
            *n = self.u32()?;
        }
        Some(out)
    }

    fn song(&mut self) -> Option<Song> {
        let name = self.text()?;
        let [bpm, key, slide] = self.array()?;
        let mut beats = [0; COLUMNS];
        for beat in &mut beats {
            *beat = self.u16()?;
        }
        // The instruments come later.
        Some(Song { name, bpm, key, slide, beats, ..Song::EMPTY })
    }
}

/// Changes nothing and returns false if any of it is not as expected.
pub fn decode(bytes: &[u8], link: &mut Link, ui: &mut Ui) -> bool {
    // Once to check all of it, and again to keep it. There is no room to hold two copies.
    read_all(bytes, None).is_some() && read_all(bytes, Some((link, ui))).is_some()
}

fn read_all(bytes: &[u8], mut keep: Option<(&mut Link, &mut Ui)>) -> Option<()> {
    let mut r = Reader { left: bytes, version: 0 };
    if r.array()? != MAGIC {
        return None;
    }
    r.version = r.u8()?;
    if !(1..=VERSION).contains(&r.version) {
        return None;
    }

    let id = r.array()?;
    let name = r.text::<15>()?;
    if let Some((link, ui)) = &mut keep {
        link.us.id = Some(id);
        link.us.set_name(name);
        link.contacts.clear();
        ui.quick.saved.clear();
        ui.inbox.clear();
        ui.outbox.clear();
    }

    let n = r.u16()? as usize;
    for _ in 0..r.count(n, CONTACTS_MAX)? {
        let contact = r.contact()?;
        if let Some((link, _)) = &mut keep {
            link.contacts.push_oldest(contact);
        }
    }
    let n = r.u8()? as usize;
    for _ in 0..r.count(n, SAVED_MAX)? {
        let text = r.text()?;
        if let Some((_, ui)) = &mut keep {
            ui.quick.saved.push_oldest(text);
        }
    }
    let n = r.u16()? as usize;
    for _ in 0..r.count(n, KEPT_MAX)? {
        let message = r.received()?;
        if let Some((_, ui)) = &mut keep {
            ui.inbox.push_oldest(message);
        }
    }
    let n = r.u16()? as usize;
    for _ in 0..r.count(n, KEPT_MAX)? {
        let message = r.sent()?;
        if let Some((_, ui)) = &mut keep {
            ui.outbox.push_oldest(message);
        }
    }

    let ours = r.since(3, None, |r| {
        let has = r.flag()?;
        let fix = Fix { lat: r.u32()? as i32, lon: r.u32()? as i32 };
        let [hour, minute] = r.array()?;
        Some(has.then_some(TimedFix { fix, hour, minute }))
    })?;
    let open = r.since(4, false, Reader::flag)?;
    let show_status = r.since(5, true, Reader::flag)?;
    let dark = r.since(6, false, Reader::flag)?;
    let mascot = r.since(7, 0, Reader::u8)?;
    let light = r.since(9, LightMode::On as u8, Reader::u8)?;
    let light = match light {
        0 => LightMode::Off,
        // Only on and off, before version 11.
        _ if r.version < 11 => LightMode::On,
        n => LightMode::from_saved(n),
    };
    let zone = r.since(10, 0, Reader::u8)? as i8;
    let beeple = r.since(20, FIRST_BEEPLE, |r| r.u8().map(usize::from))?;
    let beeple = r.count(beeple, mascots::COUNT)?;
    let ever = r.since(12, [0; mascots::COUNT], |r| r.counts(beeple))?;
    let today = r.since(13, [0; mascots::COUNT], |r| r.counts(beeple))?;
    let mut day = r.since(13, Day::default(), |r| {
        let (known, minute, zone) = (r.flag()?, r.u16()?, r.u8()? as i8);
        Some(Day { known, minute, zone, ..Day::default() })
    })?;
    (day.year, [day.month, day.day]) =
        r.since(14, (0, [0, 0]), |r| Some((r.u16()?, r.array()?)))?;

    if let Some((link, ui)) = &mut keep {
        link.locate.ours = ours;
        link.locate.open = open;
        ui.show_status = show_status;
        ui.dark = dark;
        ui.mascot = known_mascot(mascot).unwrap_or(0) as usize;
        ui.light.mode = light;
        ui.zone = if (-12..=14).contains(&zone) { zone } else { 0 };
        ui.steps.load(Tally { ever, today, day });
        ui.songs.clear();
    }
    let n = r.since(15, 0, Reader::u8)? as usize;
    for _ in 0..r.count(n, SONGS_MAX)? {
        let song = r.song()?;
        if let Some((_, ui)) = &mut keep {
            ui.songs.push(song);
        }
    }
    if let Some((_, ui)) = &mut keep {
        ui.rings = [Song::EMPTY; mascots::COUNT];
    }
    for i in 0..beeple {
        // Version 18 had the name of a saved song.
        let name: Name = if r.version == 18 { r.text()? } else { Name::EMPTY };
        let ring = r.since(19, Song::EMPTY, Reader::song)?;
        if let Some((_, ui)) = &mut keep {
            let named = ui.songs.iter().find(|s| !name.is_empty() && s.name == name);
            ui.rings[i] = Song { name: Name::EMPTY, ..*named.unwrap_or(&ring) };
        }
    }
    let tallies = r.since(21, Tallies::ZERO, |r| {
        let (ever, today) = (r.stats(beeple)?, r.stats(beeple)?);
        let mut friendship = [0; mascots::COUNT];
        for n in &mut friendship[..beeple] {
            *n = r.u16()?.min(BEST_FRIEND);
        }
        Some(Tallies { ever, today, friendship })
    })?;
    if let Some((_, ui)) = &mut keep {
        ui.stats.load(&tallies);
    }
    let bright = r.since(22, None, |r| r.u8().map(Some))?;
    if let Some((_, ui)) = &mut keep {
        ui.light.load_bright(bright);
    }
    for i in 0..n + beeple {
        let instrument = r.since(23, 0, Reader::u8).map(Instrument::from_saved)?;
        if let Some((_, ui)) = &mut keep {
            let song = if i < n { &mut ui.songs[i] } else { &mut ui.rings[i - n] };
            song.instrument = instrument;
        }
    }
    let contrast = r.since(24, 0, Reader::u8)? as i8;
    if let Some((_, ui)) = &mut keep {
        ui.light.load_contrast(contrast);
    }
    r.left.is_empty().then_some(())
}
