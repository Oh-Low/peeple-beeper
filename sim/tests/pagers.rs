//! What the master document promises, on simulated pagers.

use beeper::gps::Offset;
use beeper::hal::{Knob, WallClock};
use beeper::ui::mail::State;
use beeper::ui::Screen;
use sim::Field;

const NOON: WallClock = WallClock { time: Some((12, 0)), date: None };
const STEP_MS: u32 = 16;

struct Bench {
    field: Field,
    now: u32,
    clock: WallClock,
}

impl Bench {
    /// Pagers in a line, some feet apart, that know each other.
    fn new(east: &[i32]) -> Bench {
        Self::at(0, east)
    }

    fn at(now: u32, east: &[i32]) -> Bench {
        let mut bench = Self::strangers(now, east);
        bench.field.introduce_all();
        bench
    }

    fn strangers(now: u32, east: &[i32]) -> Bench {
        let mut field = Field::default();
        for (name, &east) in ["A", "B", "C"].iter().zip(east) {
            field.add_stranger(name, Offset { north: 0, east }, |_| Vec::new());
        }
        let mut bench = Bench { field, now, clock: NOON };
        bench.run(1);
        bench
    }

    fn run(&mut self, ms: u32) {
        for _ in 0..ms.div_ceil(STEP_MS) {
            self.now = self.now.wrapping_add(STEP_MS);
            for i in 0..self.field.units.len() {
                self.field.tick(i, self.now, self.clock);
            }
        }
    }

    /// `d` and `u` turn, `p` presses and `b` is Back.
    fn hands(&mut self, i: usize, moves: &str) {
        for c in moves.chars() {
            let machine = &mut self.field.units[i].machine;
            match c {
                'd' => machine.push_knob(Knob::Clockwise),
                'u' => machine.push_knob(Knob::CounterClockwise),
                'p' => machine.push_knob(Knob::Press),
                _ => machine.push_back(),
            }
            self.run(300);
        }
    }

    fn screen(&self, i: usize) -> Screen {
        self.field.units[i].beeper.ui.screen()
    }

    fn sent(&self, i: usize) -> State {
        self.field.units[i].beeper.ui.outbox[0].state
    }

    fn restart(&mut self) -> Bench {
        let mut field = Field::default();
        for unit in &self.field.units {
            field.add_stranger(&unit.name, unit.place, |_| unit.machine.saved.clone());
        }
        let mut bench = Bench { field, now: 0, clock: NOON };
        bench.run(1);
        bench
    }
}

#[test]
fn a_message_is_delivered() {
    let mut bench = Bench::new(&[0, 75]);
    bench.hands(0, "ppp");
    bench.run(1000);
    assert_eq!(bench.screen(0), Screen::Sent);
    assert_eq!(bench.screen(1), Screen::Alert);
    assert_eq!(bench.sent(0), State::Delivered);
    assert_eq!(bench.field.units[1].beeper.ui.inbox[0].text.as_bytes(), b"On my way");
}

#[test]
fn someone_between_passes_it_on() {
    let mut bench = Bench::new(&[0, 75, 150]);
    // The newest contact is first, so this is for C.
    bench.hands(0, "ppp");
    bench.run(20_000);
    assert_eq!(bench.sent(0), State::Delivered);
    assert_eq!(bench.field.units[2].beeper.ui.inbox.len(), 1);
    assert_eq!(bench.field.units[1].beeper.ui.inbox.len(), 0);
}

#[test]
fn nobody_hears_it() {
    let mut bench = Bench::new(&[0, 500]);
    bench.hands(0, "ppp");
    bench.run(11_000);
    assert_eq!(bench.screen(0), Screen::NotFound);
    bench.run(8 * 60_000);
    assert_eq!(bench.sent(0), State::Failed);
}

#[test]
fn holding_two_together_pairs_them() {
    let mut bench = Bench::strangers(0, &[0, 0]);
    bench.hands(0, "dddpdp");
    bench.hands(1, "dddpdp");
    bench.run(5000);
    for i in 0..2 {
        assert_eq!(bench.screen(i), Screen::Peeple);
        assert_eq!(bench.field.units[i].beeper.link.contacts.len(), 1);
    }
    let keys = [0, 1].map(|i: usize| bench.field.units[i].beeper.link.contacts[0].key);
    assert_eq!(keys[0], keys[1]);
}

#[test]
fn a_person_allows_being_located() {
    let mut bench = Bench::new(&[0, 75]);
    bench.run(3000);
    bench.hands(0, "dddppp");
    bench.run(12_000);
    assert_eq!(bench.screen(1), Screen::AskTrack);
    // It starts on Deny.
    bench.hands(1, "up");
    bench.run(5000);
    assert_eq!(bench.screen(0), Screen::Located);
    assert!(bench.field.units[0].beeper.link.locate.theirs.is_some());
}

#[test]
fn everything_works_after_months() {
    // The count of milliseconds starts over every 49.7 days.
    for now in [0x7FFF_FFF0, 0x9000_0000, u32::MAX - 5000] {
        let mut bench = Bench::at(now, &[0, 75]);
        bench.hands(0, "ppp");
        bench.run(1000);
        assert_eq!(bench.sent(0), State::Delivered, "after {now} ms");
        bench.hands(1, "b");
        bench.hands(0, "bbdppp");
        bench.run(12_000);
        assert_eq!(bench.screen(1), Screen::AskTrack, "after {now} ms");
        bench.hands(1, "up");
        bench.run(5000);
        assert!(bench.field.units[0].beeper.link.locate.theirs.is_some(), "after {now} ms");
    }
}

#[test]
fn contacts_stay_in_order_after_a_restart() {
    let mut bench = Bench::new(&[0, 75, 150]);
    bench.run(100);
    let names = |bench: &Bench| {
        bench.field.units[0].beeper.link.contacts.iter().map(|c| c.name).collect::<Vec<_>>()
    };
    let before = names(&bench);
    assert_eq!(before[0].as_bytes(), b"C");
    let after = names(&bench.restart());
    assert!(before.iter().zip(&after).all(|(a, b)| a.as_bytes() == b.as_bytes()));
}

#[test]
fn a_reset_forgets_everything() {
    let mut bench = Bench::new(&[0, 75]);
    bench.run(100);
    let unit = &mut bench.field.units[0];
    unit.beeper.reset(&mut unit.machine);
    assert!(unit.machine.saved.is_empty());
    assert!(unit.beeper.link.contacts.is_empty());
}
