//! What the master document promises, on simulated pagers.

use beeper::games::speed_lock::Step;
use beeper::canvas::Edge;
use beeper::gps::Offset;
use beeper::hal::{Hal, Knob, Note, WallClock};
use beeper::sound::Instrument;
use beeper::ui::mail::State;
use beeper::ui::stats::Stat;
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

/// Steps until the buzzer of pager 1 starts, then lists each pitch and how long it lasts.
fn listen(bench: &mut Bench) -> Vec<(u16, u32)> {
    let mut heard: Vec<(u16, u32)> = Vec::new();
    for _ in 0..4000 / STEP_MS {
        bench.run(STEP_MS);
        let hz = bench.field.units[1].machine.sound.hz(bench.now);
        match heard.last_mut() {
            Some((last, ms)) if *last == hz => *ms += STEP_MS,
            None if hz == 0 => {}
            _ => heard.push((hz, STEP_MS)),
        }
    }
    heard.retain(|&(hz, _)| hz != 0);
    heard
}

/// Opens the song maker from the main menu.
const TO_MUSIC: &str = "ddddpddpddp";

/// Pager 1 writes two notes with the first mascot, and leaves without saving the song.
fn with_ringtone() -> Bench {
    let mut bench = Bench::new(&[0, 75]);
    bench.hands(1, TO_MUSIC);
    // Two notes, back to the side menu, and out of the song maker, the tab, and the page.
    bench.hands(1, "ppbbbbbb");
    assert_eq!(bench.screen(1), Screen::Menu);
    bench
}

#[test]
fn a_message_rings_with_the_song_of_the_chosen_mascot() {
    let mut bench = with_ringtone();
    let send = |bench: &mut Bench| {
        [Knob::Press; 3].into_iter().for_each(|k| {
            bench.field.units[0].machine.push_knob(k);
            // Quiet between presses, and too short for the message to arrive.
            bench.run(if bench.screen(0) == Screen::PickMessage { STEP_MS } else { 220 });
        });
    };
    send(&mut bench);
    let heard = listen(&mut bench);
    assert_eq!(heard.len(), 2, "each note once: {heard:?}");
    assert!(heard.iter().all(|&(hz, ms)| hz == Note::D8.hz() && ms > 650), "{heard:?}");

    // Another mascot has the plain beep.
    bench.hands(1, "b");
    bench.field.units[1].beeper.ui.mascot = 1;
    // From the send screen to the outbox, the menu, and up to Compose.
    bench.hands(0, "bbuu");
    send(&mut bench);
    let heard = listen(&mut bench);
    assert!(matches!(heard[..], [(hz, ms)] if hz == Note::B7.hz() && ms < 100), "{heard:?}");
}

#[test]
fn a_touch_stops_the_ringtone_and_letting_go_does_not() {
    let mut bench = with_ringtone();
    bench.hands(0, "ppp");
    let ringing = |bench: &Bench| bench.field.units[1].machine.sound.hz(bench.now) != 0;
    assert!(ringing(&bench));
    bench.field.units[1].machine.push_knob(Knob::Release);
    bench.run(STEP_MS);
    assert!(ringing(&bench));
    bench.field.units[1].machine.push_knob(Knob::Clockwise);
    bench.run(STEP_MS);
    assert!(!ringing(&bench));
    assert!(listen(&mut bench).is_empty());
    assert_eq!(bench.screen(1), Screen::Alert);
}

#[test]
fn a_ringtone_is_kept_after_a_restart() {
    let mut bench = with_ringtone().restart();
    bench.hands(0, "ppp");
    assert_eq!(bench.field.units[1].machine.sound.hz(bench.now), Note::D8.hz());
}

#[test]
fn a_message_during_the_song_maker_rings_with_what_is_there() {
    let mut bench = Bench::new(&[0, 75]);
    bench.hands(1, TO_MUSIC);
    // The knob is on the grid. Pause, so that only the ringtone can sound.
    bench.hands(1, "ppbbbp");
    bench.hands(0, "ppp");
    assert_eq!(bench.screen(1), Screen::Alert);
    assert_eq!(bench.field.units[1].machine.sound.hz(bench.now), Note::D8.hz());
}

#[test]
fn the_song_maker_opens_with_the_song_of_the_chosen_mascot() {
    let mut bench = with_ringtone();
    let notes = |bench: &Bench, i: usize| bench.field.units[1].beeper.ui.rings[i].beats;
    let first = notes(&bench, 0);
    assert_eq!(first[..3], [1, 1, 0]);

    // Another mascot starts with none, and leaves the first one's alone.
    bench.field.units[1].beeper.ui.mascot = 1;
    bench.hands(1, "u");
    bench.hands(1, "d");
    let ui = &bench.field.units[1].beeper.ui;
    assert_eq!(ui.screen(), Screen::Menu);
    bench.hands(1, "pddpp");
    bench.hands(1, "pbbbbb");
    assert_eq!(bench.screen(1), Screen::Menu);
    assert_eq!((notes(&bench, 0), notes(&bench, 1)[..2].to_vec()), (first, vec![1, 0]));

    // Taking the notes out again goes back to the beep.
    bench.field.units[1].beeper.ui.mascot = 0;
    bench.hands(1, "pddpp");
    bench.hands(1, "ppbbbbbb");
    assert_eq!(notes(&bench, 0), [0; 16]);
}

#[test]
fn a_ringtone_picked_by_name_still_loads() {
    let mut bench = Bench::new(&[0, 75]);
    bench.hands(1, TO_MUSIC);
    // The same two notes, saved as "E".
    bench.hands(1, "ppbbbuuppuuup");
    bench.hands(1, "bbbb");
    let ui = &bench.field.units[1].beeper.ui;
    assert_eq!((ui.songs.len(), ui.songs[0].name.as_bytes()), (1, &b"E"[..]));

    // As version 18 had it: the name for the first mascot, and none for the other 11.
    let saved = &mut bench.field.units[1].machine.saved;
    // One song, with a name of one letter.
    *saved = with_12_beeple(saved, 1 + 37);
    saved.truncate(saved.len() - 12 * 36);
    saved[4] = 18;
    saved.extend([1, b'E']);
    saved.extend([0; 11]);
    let bench = bench.restart();
    let ui = &bench.field.units[1].beeper.ui;
    assert_eq!(ui.rings[0].beats, ui.songs[0].beats);
    assert_eq!(ui.rings[1].beats, [0; 16]);
}

/// A save as version 19 had it, from before Starlina and most stats. `songs` is how many bytes the
/// songs take.
fn with_12_beeple(saved: &[u8], songs: usize) -> Vec<u8> {
    const N: usize = beeper::mascots::COUNT;
    // After the stats are the brightness, an instrument for each song and ring, and the contrast.
    // There is at most one song.
    let instruments = N + (songs > 1) as usize;
    let saved = &saved[..saved.len() - 1 - instruments - 1 - N * STATS_BYTES];
    let rings = saved.len() - N * 36;
    let steps = rings - songs - 8 - 2 * 4 * N;
    assert_eq!(saved[steps - 1] as usize, N);
    let mut out = saved[..steps - 1].to_vec();
    out[4] = 19;
    saved[steps..][..2 * 4 * N].chunks(4 * N).for_each(|s| out.extend(&s[..4 * 12]));
    out.extend(&saved[steps + 2 * 4 * N..][..8 + songs + 12 * 36]);
    out
}

#[test]
fn a_save_from_before_starlina_still_loads() {
    let steps = |bench: &Bench| bench.field.units[0].beeper.ui.steps.saved.ever;
    let mut bench = Bench::new(&[0]);
    let ui = &mut bench.field.units[0].beeper.ui;
    ui.mascot = 11;
    ui.steps.saved.ever = core::array::from_fn(|i| 100 + i as u32);
    bench.hands(0, TO_MUSIC);
    bench.hands(0, "pbbbbb");
    let ring = bench.field.units[0].beeper.ui.rings[11];
    assert_ne!(ring.beats, [0; 16]);

    // As it is now, everything is kept.
    let mut bench = bench.restart();
    assert_eq!(steps(&bench)[12], 112);

    let saved = &mut bench.field.units[0].machine.saved;
    *saved = with_12_beeple(saved, 1);
    let bench = bench.restart();
    let ui = &bench.field.units[0].beeper.ui;
    assert_eq!((ui.mascot, ui.rings[11].beats), (11, ring.beats));
    assert_eq!(steps(&bench)[..12], core::array::from_fn::<u32, 12, _>(|i| 100 + i as u32));
    assert_eq!((steps(&bench)[12], ui.rings[12].beats), (0, [0; 16]));
}

/// For each mascot: seven counts for all time and today, and friendship.
const STATS_BYTES: usize = 2 * 7 * 4 + 2;

/// For all time, which has to be the same as today's.
fn stat(bench: &Bench, i: usize, stat: Stat) -> u32 {
    let ui = &bench.field.units[i].beeper.ui;
    let (ever, today) = (&ui.stats.live.ever[ui.mascot], &ui.stats.live.today[ui.mascot]);
    assert_eq!(ever, today);
    ever[stat as usize]
}

/// In points, rounded up.
fn friendship(bench: &Bench, i: usize) -> u16 {
    let ui = &bench.field.units[i].beeper.ui;
    ui.stats.live.friendship[ui.mascot].div_ceil(60)
}

#[test]
fn beeps_and_the_time_to_clear_them_are_counted_and_kept() {
    let mut bench = Bench::new(&[0, 75]);
    bench.field.units[0].beeper.ui.mascot = 4;
    bench.hands(0, "ppp");
    bench.run(20_000);
    bench.hands(1, "pp");
    assert_eq!((stat(&bench, 0, Stat::Beeps), friendship(&bench, 0)), (1, 5));
    assert_eq!((stat(&bench, 1, Stat::Beeps), stat(&bench, 1, Stat::Cleared)), (0, 1));
    assert!((20..23).contains(&stat(&bench, 1, Stat::ClearSeconds)));

    bench.run(40_000);
    let bench = bench.restart();
    assert_eq!((stat(&bench, 0, Stat::Beeps), friendship(&bench, 0)), (1, 5));
    assert_eq!(bench.field.units[0].beeper.ui.stats.live.ever[0], [0; 7]);
    assert_eq!(stat(&bench, 1, Stat::Cleared), 1);
}

#[test]
fn time_outside_is_counted_from_looks_that_find_the_sky() {
    let mut bench = Bench::new(&[0]);
    // Nothing here is quick, so the steps can be long.
    let minutes = |bench: &mut Bench, n: u32| {
        for _ in 0..n * 120 {
            bench.now += 500;
            bench.field.tick(0, bench.now, bench.clock);
        }
    };
    bench.field.units[0].sky = true;
    minutes(&mut bench, 125);
    let outside = stat(&bench, 0, Stat::OutsideMinutes);
    assert!((119..=121).contains(&outside), "{outside}");
    bench.field.units[0].sky = false;
    minutes(&mut bench, 120);
    assert_eq!(stat(&bench, 0, Stat::OutsideMinutes), outside);
}

#[test]
fn coming_within_30_feet_completes_a_track_once() {
    let mut bench = Bench::new(&[0, 75]);
    bench.field.units.iter_mut().for_each(|u| u.sky = true);
    bench.field.units[1].beeper.link.locate.open = true;
    bench.run(1000);
    let walk = |bench: &mut Bench, east: i32| {
        bench.field.units[0].machine.still = false;
        bench.run(2000);
        bench.field.units[0].place.east = east;
        bench.field.units[0].machine.still = true;
        bench.run(30_000);
        stat(bench, 0, Stat::Tracked)
    };
    bench.hands(0, "dddppp");
    bench.run(15_000);
    assert_eq!(bench.screen(0), Screen::Located);
    assert_eq!(walk(&mut bench, 40), 0);
    assert_eq!(walk(&mut bench, 45), 1);
    assert_eq!(friendship(&bench, 0), 20);
    assert_eq!(walk(&mut bench, 40), 1);
    assert_eq!(walk(&mut bench, 50), 1, "still the same track");
    assert_eq!(walk(&mut bench, 0), 1);
    assert_eq!(walk(&mut bench, 60), 2);
}

#[test]
fn carrots_and_flights_are_counted() {
    let mut bench = Bench::new(&[0]);
    // Low over the ground, with the hook going down all the time.
    bench.hands(0, "ddddpddpdpdddddddddddd");
    let mut crashes = 0;
    while crashes < 5 || stat(&bench, 0, Stat::Carrots) == 0 {
        assert!(crashes < 60);
        let before = friendship(&bench, 0);
        bench.hands(0, "p");
        if friendship(&bench, 0) > before {
            crashes += 1;
            bench.run(3000);
            bench.hands(0, "pdddddddddddd");
        }
    }
    assert!(friendship(&bench, 0) >= 24);
}

#[test]
fn brightness_changes_as_the_knob_turns_and_is_kept() {
    let mut bench = Bench::new(&[0]);
    let shines = |bench: &Bench| bench.field.units[0].machine.brightness;
    // Settings, then up from NAME past the end.
    bench.hands(0, "uuuuuuuu");
    while bench.screen(0) != Screen::Settings {
        bench.hands(0, "bdp");
    }
    while !bench.field.units[0].beeper.ui.is_on_brightness() {
        bench.hands(0, "d");
    }
    assert_eq!(shines(&bench), 50);
    bench.hands(0, "pd");
    assert_eq!(shines(&bench), 51);
    bench.hands(0, &"d".repeat(52));
    assert_eq!(shines(&bench), 100);
    bench.hands(0, &"u".repeat(102));
    assert_eq!(shines(&bench), 1);
    bench.hands(0, "ddp");
    let mut bench = bench.restart();
    bench.hands(0, "d");
    assert_eq!(shines(&bench), 3);
}

#[test]
fn an_instrument_is_kept_with_the_song_and_rings() {
    let mut bench = Bench::new(&[0, 75]);
    bench.hands(1, TO_MUSIC);
    // Two notes on the first beat. Then Back to the menu, up to the instrument, and on to Chords.
    bench.hands(1, "pbddp");
    bench.hands(1, "bbuuu");
    assert!(bench.field.units[1].beeper.ui.is_on_instrument());
    bench.hands(1, "ppppp");
    let chords = |bench: &Bench| {
        bench.field.units[1].beeper.ui.rings[0].instrument == Instrument::Chords
    };
    bench.hands(1, "bb");
    assert!(chords(&bench));

    let mut bench = bench.restart();
    assert!(chords(&bench));
    bench.hands(0, "ppp");
    let mut heard: Vec<u16> = (0..300 / STEP_MS)
        .map(|_| {
            bench.run(STEP_MS);
            bench.field.units[1].machine.sound.hz(bench.now)
        })
        .collect();
    heard.sort();
    heard.dedup();
    assert_eq!(heard, [Note::Bb7.hz(), Note::D8.hz()]);
}

#[test]
fn contrast_changes_as_the_knob_turns_and_is_kept() {
    let mut bench = Bench::new(&[0]);
    let ink = |bench: &Bench| bench.field.units[0].machine.contrast;
    while bench.screen(0) != Screen::Settings {
        bench.hands(0, "bdp");
    }
    while !bench.field.units[0].beeper.ui.is_on_contrast() {
        bench.hands(0, "d");
    }
    bench.hands(0, "pd");
    assert_eq!(ink(&bench), 1);
    bench.hands(0, &"d".repeat(12));
    assert_eq!(ink(&bench), 11);
    bench.hands(0, &"u".repeat(33));
    assert_eq!(ink(&bench), -20);
    bench.hands(0, "dp");
    // From the start, with no touch.
    assert_eq!(ink(&bench.restart()), -19);
}

#[test]
fn fishing_opens_on_a_page_that_back_returns_to() {
    let mut bench = Bench::new(&[0]);
    let at = |bench: &Bench| {
        let ui = &bench.field.units[0].beeper.ui;
        (ui.is_fishing(), ui.is_on_fishing_title())
    };
    bench.hands(0, "ddddpddpp");
    assert_eq!(at(&bench), (true, true));
    // Nothing bites until it is started.
    bench.run(20_000);
    bench.hands(0, "du");
    assert_eq!(at(&bench), (true, true));
    bench.hands(0, "p");
    assert_eq!(at(&bench), (true, false));
    bench.hands(0, "b");
    assert_eq!(at(&bench), (true, true));
    bench.hands(0, "b");
    assert_eq!(at(&bench), (false, false));
    assert_eq!(bench.screen(0), Screen::Beeple);
}

/// Does what the lock on the first pager says, up to the last press.
fn crack(bench: &mut Bench) {
    let steps = bench.field.units[0].beeper.ui.lock.steps().to_vec();
    for step in steps {
        match step {
            Step::Dial { way, times, .. } => {
                let mut felt = 0;
                while felt < times {
                    let way = if way > 0 { Knob::Clockwise } else { Knob::CounterClockwise };
                    bench.field.units[0].machine.push_knob(way);
                    bench.run(STEP_MS);
                    if bench.field.units[0].machine.motor_running() {
                        felt += 1;
                        bench.run(200);
                    }
                }
            }
            Step::Flip => {
                bench.field.units[0].machine.accel = Some((0, 0, -1000));
                bench.run(400);
            }
            Step::Shake => {
                for _ in 0..4 {
                    bench.field.units[0].machine.accel = Some((1600, 0, 1000));
                    bench.run(80);
                    bench.field.units[0].machine.accel = None;
                    bench.run(80);
                }
            }
            Step::Face(quarter) => {
                bench.field.units[0].machine.heading_deg = quarter * 90;
                bench.run(400);
            }
            Step::Knock => {
                bench.run(500);
                for _ in 0..2 {
                    bench.field.units[0].machine.accel = Some((0, 0, 1200));
                    bench.run(STEP_MS);
                    bench.field.units[0].machine.accel = None;
                    bench.run(200);
                }
            }
            Step::HandsOff => bench.run(2600),
        }
        bench.field.units[0].machine.accel = None;
        // The buzz for a move ends.
        bench.run(200);
    }
}

#[test]
fn a_lock_is_cracked_by_feel() {
    let mut bench = Bench::new(&[0]);
    bench.hands(0, "ddddpddpdddp");
    let title = |bench: &Bench| bench.field.units[0].beeper.ui.lock.is_on_title();
    assert!(title(&bench));
    // Down to the difficulty, change it, and back up to start.
    for (level, (pick, steps)) in
        [("", 3), ("dpdpu", 3), ("dpdpu", 6), ("dpdpu", 8), ("dpddpu", 12)].iter().enumerate()
    {
        bench.hands(0, pick);
        assert!(title(&bench));
        bench.hands(0, "p");
        assert_eq!(bench.field.units[0].beeper.ui.lock.steps().len(), *steps);
        crack(&mut bench);
        assert_eq!(friendship(&bench, 0), 5 * level as u16);
        bench.hands(0, "p");
        assert_eq!(friendship(&bench, 0), 5 * (level as u16 + 1));
        // Back goes to the opening page.
        bench.hands(0, "b");
        assert!(title(&bench));
    }
    // Then it stops changing the difficulty, leaves the game, and leaves the page.
    bench.hands(0, "dpb");
    assert!(title(&bench));
    bench.hands(0, "bbb");
    assert_eq!(bench.screen(0), Screen::Menu);
}

#[test]
fn a_lock_not_cracked_in_time_stays_shut() {
    let mut bench = Bench::new(&[0]);
    bench.hands(0, "ddddpddpdddppd");
    bench.run(120_500);
    assert!(bench.field.units[0].beeper.ui.lock.is_out_of_time());
    assert_eq!(friendship(&bench, 0), 0);
    bench.hands(0, "p");
    assert!(bench.field.units[0].beeper.ui.lock.is_locked());
}

fn up(bench: &mut Bench, i: usize) -> Edge {
    bench.run(500);
    bench.field.units[i].machine.canvas.up()
}

#[test]
fn the_screen_turns_with_the_pager_except_in_games() {
    let mut bench = Bench::new(&[0]);
    assert_eq!(up(&mut bench, 0), Edge::Top);
    for edge in [Edge::Left, Edge::Right] {
        bench.field.units[0].machine.up = Some(edge);
        assert_eq!(up(&mut bench, 0), edge);
        // Laid flat, it stays as it was.
        bench.field.units[0].machine.up = None;
        assert_eq!(up(&mut bench, 0), edge);
    }

    bench.hands(0, TO_MUSIC);
    assert_eq!(up(&mut bench, 0), Edge::Top, "the song maker");
    bench.hands(0, "bb");
    assert_eq!(up(&mut bench, 0), Edge::Right);
    bench.hands(0, "bb");
    // Fishing, then Farming.
    for game in ["pddpdp", "pddpdp"] {
        bench.hands(0, game);
        assert_eq!(up(&mut bench, 0), Edge::Top, "{game}");
        bench.hands(0, "bbb");
        assert_eq!(bench.screen(0), Screen::Menu);
        assert_eq!(up(&mut bench, 0), Edge::Right);
    }

    bench.field.units[0].machine.up = Some(Edge::Top);
    assert_eq!(up(&mut bench, 0), Edge::Top);
}

#[test]
fn a_ringing_motor_does_not_turn_the_screen() {
    let mut bench = Bench::new(&[0]);
    let machine = &mut bench.field.units[0].machine;
    machine.up = Some(Edge::Left);
    machine.vibe(1000);
    assert_eq!(up(&mut bench, 0), Edge::Top);
    bench.run(1000);
    assert_eq!(up(&mut bench, 0), Edge::Left);
}
