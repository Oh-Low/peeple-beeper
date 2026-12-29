//! Pagers on a grid of feet.

use crate::Machine;
use beeper::contacts::Contact;
use beeper::gps::{fix_at, Offset};
use beeper::hal::{Hal, WallClock};
use beeper::radio::crypto::Key;
use beeper::Beeper;

pub const RANGE_FT: i32 = 100;
pub const UNITS_MAX: usize = 16;

/// dBm at a distance. `None` is out of range.
pub fn strength_at(feet: i32) -> Option<i8> {
    (0..RANGE_FT).contains(&feet).then(|| (-30.0 - feet as f64 / RANGE_FT as f64 * 60.0).round() as i8)
}

pub struct Unit {
    /// Counts up from 1, and is never used twice.
    pub id: u32,
    pub name: String,
    pub beeper: Box<Beeper>,
    pub machine: Machine,
    pub place: Offset,
    /// Whether GPS can find itself.
    pub sky: bool,
}

impl Unit {
    fn contact(&self, key: Key, paired_at: u32) -> Contact {
        let us = &self.beeper.link.us;
        Contact { id: us.id(), name: us.name(), key, paired_at, mascot: Some(0) }
    }

    /// Makes two pagers know each other without holding them together.
    fn introduce(&mut self, other: &mut Unit) {
        let (us, them) = (self.beeper.link.us.id(), other.beeper.link.us.id());
        let known = |c: &Contact| (c.key, c.paired_at);
        let ours = self.beeper.link.contacts.find(&them).map(known);
        let theirs = other.beeper.link.contacts.find(&us).map(known);
        let (key, at) = ours.or(theirs).unwrap_or_else(|| {
            let mut key = Key::default();
            self.machine.random(&mut key);
            (key, 0)
        });
        if ours.is_none() {
            let _ = self.beeper.link.contacts.save(other.contact(key, at));
        }
        if theirs.is_none() {
            let _ = other.beeper.link.contacts.save(self.contact(key, at));
        }
    }
}

#[derive(Default)]
pub struct Field {
    pub units: Vec<Unit>,
    added: u32,
}

impl Field {
    pub fn distance(&self, a: usize, b: usize) -> i32 {
        let (a, b) = (self.units[a].place, self.units[b].place);
        Offset { north: a.north - b.north, east: a.east - b.east }.distance()
    }

    /// `None` when they are too far apart to hear each other.
    pub fn strength(&self, a: usize, b: usize) -> Option<i8> {
        strength_at(self.distance(a, b))
    }

    /// Adds a pager that knows nobody. `saved` is what it kept from an earlier run.
    pub fn add_stranger(&mut self, name: &str, place: Offset, saved: impl FnOnce(u32) -> Vec<u8>) {
        self.added += 1;
        let id = self.added;
        let mut machine = Machine::new(id.wrapping_mul(2654435761).wrapping_add(1));
        machine.saved = saved(id);
        let beeper = Box::new(Beeper::new());
        self.units.push(Unit { id, name: name.into(), beeper, machine, place, sky: true });
    }

    /// Gives every pager a name, and introduces any two that do not know each other. Call it
    /// after a tick, since that is when a pager reads what it saved.
    pub fn introduce_all(&mut self) {
        for unit in &mut self.units {
            unit.beeper.link.us.ensure(&mut unit.machine);
            if unit.beeper.link.us.chosen_name().is_empty() {
                unit.beeper.link.us.set_name(&unit.name);
            }
        }
        for i in 0..self.units.len() {
            let (left, right) = self.units.split_at_mut(i + 1);
            right.iter_mut().for_each(|other| left[i].introduce(other));
        }
    }

    /// The others forget it too.
    pub fn remove_last(&mut self) {
        let Some(gone) = self.units.pop() else { return };
        for unit in &mut self.units {
            unit.beeper.link.contacts.remove(&gone.beeper.link.us.id());
        }
    }

    /// One step of one pager. The others hear what it sends at once.
    pub fn tick(&mut self, i: usize, now: u32, clock: WallClock) {
        let unit = &mut self.units[i];
        unit.machine.now = now;
        unit.machine.clock = clock;
        unit.machine.fix = unit.sky.then(|| fix_at(unit.place));
        unit.beeper.tick(&mut unit.machine);
        for frame in std::mem::take(&mut unit.machine.sent) {
            for j in (0..self.units.len()).filter(|&j| j != i) {
                if let Some(strength) = self.strength(i, j) {
                    self.units[j].machine.hear(frame, strength);
                }
            }
        }
    }
}
