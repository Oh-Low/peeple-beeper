//! Turns, presses, moves and tips three pagers at random, and compares after every step.

use beeper::gps::Offset;
use beeper::hal::{Date, Knob, WallClock};
use beeper::ui::stats::Stat;
use beeper::ui::Screen;
use parity::{as_c, Pair};
use std::collections::HashMap;
use std::sync::Mutex;

struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 20) % n as u64) as u32
    }

    fn one_in(&mut self, n: u32) -> bool {
        self.roll(n) == 0
    }
}

/// Ways to get from the main menu to somewhere chance seldom goes: `d` and `u` turn the knob, `p`
/// presses, `b` is Back, and a letter in capitals is typed. Each waits for the last to finish.
const TRIPS: [&str; 12] = [
    "ppp",             // Send a quick message.
    "ppup",            // Write one.
    "dddppp",          // Locate someone.
    "dddpdp",          // Pair.
    "dddpddp",         // Tracks.
    "ddddpddpp",       // Fishing.
    "ddddpddpp",
    "ddddpddpp",
    "ddddpddpdp",      // Farming.
    "ddddpddpdp",
    "ddddpdpd",        // Stats.
    "dddddpdp",        // Open tracking.
];

/// With two pagers, each has one contact, so the lists stay the same when saves are read back.
/// The C version turns longer ones upside down.
fn run(seed: u64, steps: u32, seen: &mut HashMap<String, u32>) {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let restarts = seed.is_multiple_of(2);
    let mut places = vec![Offset { north: 0, east: 0 }, Offset { north: 0, east: 75 }];
    if !restarts {
        places.push(Offset { north: 0, east: 150 });
    }
    let n = places.len();
    let mut pair = Pair::new(&places, &[]);
    pair.clock = WallClock {
        time: Some((dice.roll(24) as u8, dice.roll(60) as u8)),
        date: (!dice.one_in(3)).then_some(Date { year: 2026, month: 12, day: 30 }),
    };
    if dice.one_in(6) {
        // GPS has not found the time yet.
        pair.clock = WallClock { time: None, date: None };
    }
    pair.tick(0);
    // Some meet by pairing.
    if !dice.one_in(3) {
        pair.introduce();
    }
    let mut minute = 0;
    // Someone who is busy now, and someone who leaves things alone for a while.
    let mut rest = [0u32; 3];
    let mut trips = [""; 3];
    for step in 0..steps {
        if restarts && step % 1500 == 1499 {
            let saved: Vec<_> = pair.field.units.iter().map(|u| as_c(&u.machine.saved)).collect();
            let clock = pair.clock;
            pair = Pair::new(&places, &saved);
            pair.clock = clock;
            (minute, trips) = (0, [""; 3]);
        }
        for i in 0..n {
            if rest[i] > 0 {
                rest[i] -= 1;
                continue;
            }
            if dice.one_in(60) {
                rest[i] = dice.roll(300);
            }
            if let Some(step) = trips[i].chars().next() {
                if dice.one_in(16) {
                    trips[i] = &trips[i][1..];
                    match step {
                        'd' => pair.knob(i, Knob::Clockwise),
                        'u' => pair.knob(i, Knob::CounterClockwise),
                        'p' => pair.knob(i, Knob::Press),
                        'b' => pair.back(i),
                        c => pair.key(i, Some(c)),
                    }
                }
                continue;
            }
            if pair.screen(i) == Screen::Menu && dice.one_in(4) {
                (0..dice.roll(2)).for_each(|_| pair.back(i));
                trips[i] = TRIPS[dice.roll(TRIPS.len() as u32) as usize];
            }
            match dice.roll(100) {
                0..=11 => pair.knob(i, Knob::Clockwise),
                12..=18 => pair.knob(i, Knob::CounterClockwise),
                19..=24 => {
                    pair.knob(i, Knob::Press);
                    pair.knob(i, Knob::Release);
                }
                28 if dice.one_in(3) => pair.back(i),
                29 if dice.one_in(4) => {
                    places[i].east += dice.roll(51) as i32 - 25;
                    places[i].north += dice.roll(51) as i32 - 25;
                    if dice.one_in(8) {
                        places[i].north += dice.roll(20_000) as i32 - 10_000;
                    } else if dice.one_in(3) {
                        places[i] = Offset { north: 0, east: 40 * i as i32 };
                    }
                    let sky = !dice.one_in(6);
                    pair.place(i, places[i], sky);
                }
                30 if dice.one_in(4) => {
                    let tilt = if dice.one_in(3) { 25 } else { 0 };
                    let still = !dice.one_in(3);
                    pair.hold(i, tilt, still, dice.roll(360) as i32);
                }
                31..=33 => {
                    let mut tip = || dice.roll(700) as i16 - 350;
                    let accel = (tip(), tip(), 1000);
                    pair.accel(i, (!dice.one_in(4)).then_some(accel));
                }
                34 => pair.key(i, Some((b' ' + dice.roll(95) as u8) as char)),
                35 if dice.one_in(4) => pair.key(i, None),
                _ => {}
            }
            // Something to do on the screens that chance rarely finishes.
            let screen = pair.screen(i);
            *seen.entry(format!("{screen:?}")).or_default() += 1;
            if screen == Screen::Pair && dice.one_in(2) {
                rest[i] = 20;
            }
        }
        let ms = if dice.one_in(200) { dice.roll(20_000) } else { [16, 16, 33, 7][dice.roll(4) as usize] };
        pair.tick(ms);
        if pair.now / 60_000 != minute {
            minute = pair.now / 60_000;
            pair.clock.time = pair.clock.time.map(|(h, m)| match m {
                59 => ((h + 1) % 24, 0),
                _ => (h, m + 1),
            });
        }
        pair.check();
    }
}

/// The C pagers are shared, so one test at a time.
static TURN: Mutex<()> = Mutex::new(());

#[test]
fn both_versions_do_the_same() {
    let _turn = TURN.lock();
    let number = |name: &str, or| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(or);
    let (first, runs, steps) = (number("SEED", 1), number("RUNS", 40), number("STEPS", 4000));
    let mut seen = HashMap::new();
    for seed in first..first + runs {
        println!("seed {seed}");
        run(seed, steps as u32, &mut seen);
    }
    let mut seen: Vec<_> = seen.into_iter().collect();
    seen.sort();
    println!("steps on each screen: {seen:#?}");
}

/// Someone good at it lands fish, which tipping at random never does.
#[test]
fn both_versions_land_the_same_fish() {
    const BITE: i32 = 2;
    const POND: i32 = 3;
    const CAUGHT: i32 = 4;
    let _turn = TURN.lock();
    let mut pair = Pair::new(&[Offset { north: 0, east: 0 }], &[]);
    let mut weights = Vec::new();
    let (mut last, mut steady) = (0, 0);
    let mut presses = "ddddpddpp".chars();
    for step in 0..400_000 {
        let [phase, x, y, weight] = pair.fish(0);
        if step % 20 == 0 {
            match presses.next() {
                Some('d') => pair.knob(0, Knob::Clockwise),
                Some(_) => pair.knob(0, Knob::Press),
                None if phase == BITE || phase == 0 => pair.knob(0, Knob::Press),
                None => {}
            }
        }
        // How it is held when the fish bites counts as level, so wait before tipping it.
        steady = if phase == POND { steady + 1 } else { 0 };
        let tip = |d: i32| if steady > 30 { (d * 60 / 256).clamp(-400, 400) as i16 } else { 0 };
        pair.accel(0, Some((-tip(x), tip(y), 1000)));
        if phase == CAUGHT && last != CAUGHT {
            weights.push(weight);
        }
        if phase == CAUGHT && step % 300 == 0 {
            pair.back(0);
        }
        last = phase;
        pair.tick(16);
        pair.check();
        if weights.len() == 25 {
            break;
        }
    }
    println!("weights: {weights:?}");
    assert_eq!(weights.len(), 25);
    assert!(weights.iter().all(|w| (50..=200).contains(w)));
    let ui = &pair.field.units[0].beeper.ui;
    assert_eq!(ui.stats.live.ever[ui.mascot][Stat::Fish as usize], 25);
}

/// Saves from every version, whole and damaged, are read the same way.
#[test]
fn both_versions_read_the_same_saves() {
    let _turn = TURN.lock();
    let mut dice = Dice(0x1234_5678_9ABC_DEF1);
    for round in 0..4000 {
        let mut blob = old_save(&mut dice, 1 + (round % 17) as u8);
        let damaged = dice.one_in(3);
        let mut flipped = false;
        if damaged {
            match dice.roll(3) {
                0 => blob.truncate(dice.roll(blob.len() as u32) as usize),
                1 => blob.push(0),
                _ => {
                    let at = dice.roll(blob.len() as u32) as usize;
                    blob[at] ^= 1 << dice.roll(8);
                    flipped = true;
                }
            }
        }
        let mut pair = Pair::new(&[Offset { north: 0, east: 0 }], &[blob]);
        pair.log.push(format!("round {round}, damaged {damaged}"));
        if flipped {
            // A time of 27:00 can be kept or dropped. What matters is that both take the save, or
            // both start fresh.
            pair.tick(16);
            pair.check_who();
            continue;
        }
        for _ in 0..3 {
            pair.tick(16);
            pair.check();
        }
        // Something to change what is saved, so all of it is written again.
        "dddddpdpdpb".chars().for_each(|c| {
            match c {
                'd' => pair.knob(0, Knob::Clockwise),
                'p' => pair.knob(0, Knob::Press),
                _ => pair.back(0),
            }
            (0..16).for_each(|_| pair.tick(16));
            pair.check();
        });
    }
}

fn old_save(dice: &mut Dice, version: u8) -> Vec<u8> {
    fn bytes(dice: &mut Dice, out: &mut Vec<u8>, n: usize) {
        (0..n).for_each(|_| out.push(dice.roll(256) as u8));
    }
    fn text(dice: &mut Dice, out: &mut Vec<u8>, max: u32) {
        let n = dice.roll(max + 1);
        out.push(n as u8);
        (0..n).for_each(|_| out.push(b'!' + dice.roll(94) as u8));
    }
    fn time(dice: &mut Dice, out: &mut Vec<u8>) {
        if dice.one_in(5) {
            out.extend([255, 255]);
        } else {
            out.extend([dice.roll(24) as u8, dice.roll(60) as u8]);
        }
    }
    fn day(dice: &mut Dice, out: &mut Vec<u8>) {
        if dice.one_in(5) {
            out.extend([0, 0]);
        } else {
            out.extend([1 + dice.roll(12) as u8, 1 + dice.roll(28) as u8]);
        }
    }
    /// Some that neither version knows, but not Starlina, which only one does.
    fn mascot(dice: &mut Dice) -> u8 {
        match dice.roll(14) as u8 {
            12 => 200,
            n => n,
        }
    }
    let mut out = b"PB01".to_vec();
    out.push(version);
    bytes(dice, &mut out, 8);
    text(dice, &mut out, 15);
    let contacts = dice.roll(2) as u8;
    out.extend([contacts, 0]);
    for _ in 0..contacts {
        bytes(dice, &mut out, 8);
        text(dice, &mut out, 15);
        bytes(dice, &mut out, 16 + 4);
        if version >= 8 {
            out.push(mascot(dice));
        }
    }
    let quick = dice.roll(4) as u8;
    out.push(quick);
    (0..quick).for_each(|_| text(dice, &mut out, 79));
    let inbox = dice.roll(5) as u8;
    out.extend([inbox, 0]);
    for _ in 0..inbox {
        text(dice, &mut out, 15);
        text(dice, &mut out, 79);
        bytes(dice, &mut out, 5);
        if version >= 2 {
            time(dice, &mut out);
        }
        if version >= 17 {
            day(dice, &mut out);
        }
    }
    let outbox = dice.roll(5) as u8;
    out.extend([outbox, 0]);
    for _ in 0..outbox {
        bytes(dice, &mut out, 8);
        text(dice, &mut out, 15);
        text(dice, &mut out, 79);
        out.push(dice.roll(3) as u8);
        if version >= 2 {
            time(dice, &mut out);
            time(dice, &mut out);
        }
        if version >= 16 {
            bytes(dice, &mut out, 8);
        }
        if version >= 17 {
            day(dice, &mut out);
            out.push(dice.roll(256) as u8);
        }
    }
    if version >= 3 {
        if dice.one_in(2) {
            out.push(1);
            bytes(dice, &mut out, 8);
            time(dice, &mut out);
        } else {
            out.extend([0; 11]);
        }
    }
    (4..=6).filter(|&v| version >= v).for_each(|_| out.push(dice.roll(2) as u8));
    if version >= 7 {
        out.push(mascot(dice));
    }
    if version >= 9 {
        out.push(dice.roll(if version >= 11 { 6 } else { 2 }) as u8);
    }
    if version >= 10 {
        out.push(dice.roll(256) as u8);
    }
    if version >= 12 {
        bytes(dice, &mut out, 48);
    }
    if version >= 13 {
        bytes(dice, &mut out, 48);
        out.extend([dice.roll(2) as u8, dice.roll(256) as u8, dice.roll(6) as u8]);
        out.push(dice.roll(4) as u8);
    }
    if version >= 14 {
        out.extend((2024 + dice.roll(4) as u16).to_le_bytes());
        out.extend([1 + dice.roll(12) as u8, 1 + dice.roll(28) as u8]);
    }
    if version >= 15 {
        let songs = dice.roll(3) as u8;
        out.push(songs);
        for _ in 0..songs {
            text(dice, &mut out, 15);
            bytes(dice, &mut out, 3);
            (0..16).for_each(|_| out.extend(((dice.roll(65536)) as u16).to_le_bytes()));
        }
    }
    out
}

/// One pager writes, saves, and loads songs at random until it leaves the song maker.
#[test]
fn both_versions_make_the_same_songs() {
    const RUNS: u64 = 60;
    let _turn = TURN.lock();
    let (mut steps, mut named, mut loaded) = (0, 0, 0);
    for seed in 1..=RUNS {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut pair = Pair::new(&[Offset { north: 0, east: 0 }], &[]);
        pair.music = true;
        pair.tick(0);
        for key in "ddddpddpddp".chars() {
            pair.knob(0, match key {
                'd' => Knob::Clockwise,
                'u' => Knob::CounterClockwise,
                _ => Knob::Press,
            });
            for _ in 0..20 {
                pair.tick(16);
                pair.check();
            }
        }
        for _ in 0..6000 {
            match dice.roll(100) {
                0..=9 => pair.knob(0, Knob::Clockwise),
                10..=16 => pair.knob(0, Knob::CounterClockwise),
                17..=22 => {
                    pair.knob(0, Knob::Press);
                    pair.knob(0, Knob::Release);
                }
                23 if dice.one_in(2) => pair.back(0),
                24 => pair.key(0, Some((b'a' + dice.roll(26) as u8) as char)),
                _ => {}
            }
            pair.tick([16, 16, 33, 7][dice.roll(4) as usize]);
            pair.check();
            // Left. Opening it again would show that this version keeps the song for each mascot.
            if pair.is_on_music(0) {
                break;
            }
            steps += 1;
            named += (pair.screen(0) == Screen::NameSong) as u32;
            loaded += (pair.screen(0) == Screen::PickSong) as u32;
        }
    }
    println!("{steps} steps, {named} naming a song, {loaded} picking one");
    assert!(steps > 10_000 && named > 0 && loaded > 0);
}
