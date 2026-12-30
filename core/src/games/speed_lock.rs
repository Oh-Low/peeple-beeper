//! Crack a safe by feel. Each direction says which way to turn the dial and how many times to pass
//! a number that is not shown. The motor runs each time that number is under the arrow.

use super::steps_due;
use crate::canvas::{width, Canvas, WIDTH};
use crate::hal::{between, roll, Hal};
use crate::util::{elapsed, text};

/// Close to the 24 clicks in a turn of the knob, and every fifth one still has a number all the way
/// round.
const PIPS: i32 = 25;
/// In the longest lock.
const STEPS_MAX: usize = 12;
const TIMES_MAX: i32 = 3;
/// The next number is at least this far away, whichever way that is.
const APART: i32 = 5;
/// How many clicks past the number still count as stopping on it.
const SLACK: i32 = 2;
const FELT_MS: u16 = 80;
const SLIP_MS: u16 = 250;
const OPEN_MS: u16 = 400;
/// After a move of the whole pager.
const DONE_MS: u16 = 150;
/// How long the time stays up before a press starts again.
const OVER_MS: u32 = 600;

const PITCH: i32 = 8;
/// Of the list.
const ROW_H: i32 = 10;
const MIDDLE: i32 = 64;

/// The compass is only right when held about this level.
const LEVEL_DEG: i32 = 20;
/// How far off a compass point still counts as facing it.
const FACING_DEG: i32 = 30;
/// How long a pose has to be held.
const HOLD_MS: u32 = 250;
/// Pulled at least this hard the wrong way, in thousandths of a g, it is upside down.
const OVER_MIN: i16 = 500;
/// A shake is this many jolts, each soon after the last.
const JOLTS: u8 = 4;
const JOLT_GAP_MS: u32 = 400;
/// In thousandths of a g, all three axes together. It has to calm down before the next jolt.
const JOLT: i32 = 1600;
const CALM: i32 = 1200;
/// A knock is a jump of this much from how the pager was lying. Anything under `QUIET` is noise. In
/// thousandths of a g, all three axes added up.
const KNOCK: i32 = 80;
const QUIET: i32 = 40;
/// It has to lie quiet this long before the first knock, and between the two.
const REST_MS: u32 = 300;
const RING_MS: u32 = 80;
const KNOCKS_MS: u32 = 1000;
/// With its screen up, the least pull along Z.
const FLAT_MIN: i32 = 900;
/// How long to stop on a number before the list goes on to DON'T or UNLOCK by itself, and for how
/// long nothing can be touched.
const STOP_MS: u32 = 400;
const HANDS_OFF_MS: u32 = 2000;
/// A touch right after being told, or right after another, is free.
const GRACE_MS: u32 = 400;
/// What a touch takes off the clock.
const TOUCH_COST_MS: u32 = 5000;

struct Level {
    name: &'static str,
    steps: usize,
    seconds: u32,
    /// What can come up besides turns of the dial. Each round draws from it, for at most a third of
    /// the steps.
    pool: &'static [Stunt],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stunt {
    Flip,
    Shake,
    Face,
    Knock,
    HandsOff,
}

static LEVELS: [Level; 5] = {
    use Stunt::*;
    [
        Level { name: "Easy", steps: 3, seconds: 120, pool: &[] },
        Level { name: "Medium", steps: 3, seconds: 60, pool: &[] },
        Level { name: "Hard", steps: 6, seconds: 60, pool: &[Flip, Shake] },
        Level { name: "Really?", steps: 8, seconds: 45, pool: &[Flip, Shake, Face] },
        Level {
            name: "Locksmith",
            steps: 12,
            seconds: 45,
            pool: &[Flip, Shake, Face, Knock, HandsOff],
        },
    ]
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Off,
    /// The opening page.
    Title,
    Locked,
    Open { since: u32 },
    /// Out of time.
    Over { since: u32 },
}

/// One of the directions to follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// A `way` of 1 is right, which is clockwise.
    Dial { way: i32, times: i32, number: i32 },
    /// Turn the pager upside down.
    Flip,
    Shake,
    /// Point the top of the pager this many quarter turns clockwise from north.
    Face(i32),
    /// Lay the pager down and rap the table twice.
    Knock,
    /// Leave the knob alone for a while.
    HandsOff,
}

impl Step {
    fn is_dial(self) -> bool {
        matches!(self, Step::Dial { .. })
    }
}

/// What the pager has been doing, while something other than a turn of the dial is asked for.
#[derive(Clone, Copy)]
struct Moved {
    held_since: Option<u32>,
    jolts: u8,
    jolted: u32,
    calm: bool,
    /// How it was lying, and when that last changed.
    rest: Option<[i32; 3]>,
    loud: u32,
}

impl Moved {
    const NOTHING: Moved = Moved {
        held_since: None,
        jolts: 0,
        jolted: 0,
        calm: true,
        rest: None,
        loud: 0,
    };

    fn hold(&mut self, posed: bool, now: u32) -> bool {
        self.held_for(posed, now, HOLD_MS)
    }

    fn held_for(&mut self, posed: bool, now: u32, ms: u32) -> bool {
        if !posed {
            self.held_since = None;
            return false;
        }
        elapsed(now, *self.held_since.get_or_insert(now)) >= ms
    }

    /// Whether it has now done what `step` asks.
    fn does(&mut self, step: Step, hal: &mut dyn Hal) -> bool {
        let now = hal.now();
        match step {
            Step::Dial { .. } => false,
            Step::Flip => {
                let Some(a) = hal.accel().filter(|a| !a.motor) else { return false };
                // On its face, or with its top edge down.
                self.hold(a.z < -OVER_MIN || a.y < -OVER_MIN, now)
            }
            Step::Shake => {
                let Some(a) = hal.accel().filter(|a| !a.motor) else { return false };
                let pull: i32 = [a.x, a.y, a.z].map(|n| (n as i32).pow(2)).iter().sum();
                if self.calm && pull > JOLT * JOLT {
                    let soon = elapsed(now, self.jolted) <= JOLT_GAP_MS;
                    self.jolts = if soon { self.jolts + 1 } else { 1 };
                    self.jolted = now;
                    self.calm = false;
                } else if pull < CALM * CALM {
                    self.calm = true;
                }
                self.jolts >= JOLTS
            }
            Step::Face(quarter) => {
                let Some(h) = hal.heading() else { return false };
                let off = (h.degrees - quarter * 90 + 180).rem_euclid(360) - 180;
                let sure = h.still && !h.motor && h.tilt_deg <= LEVEL_DEG;
                self.hold(sure && off.abs() <= FACING_DEG, now)
            }
            Step::Knock => {
                let Some(a) = hal.accel().filter(|a| !a.motor) else {
                    self.rest = None;
                    return false;
                };
                self.knocked([a.x, a.y, a.z].map(i32::from), now)
            }
            Step::HandsOff => self.held_for(true, now, HANDS_OFF_MS),
        }
    }

    fn knocked(&mut self, pull: [i32; 3], now: u32) -> bool {
        let Some(rest) = self.rest else {
            (self.rest, self.loud, self.jolts) = (Some(pull), now, 0);
            return false;
        };
        let jump: i32 = pull.iter().zip(rest).map(|(p, r)| (p - r).abs()).sum();
        if jump < QUIET {
            return false;
        }
        let quiet = elapsed(now, self.loud);
        if jump >= KNOCK && rest[2] >= FLAT_MIN {
            if self.jolts == 1 && quiet >= RING_MS && elapsed(now, self.jolted) <= KNOCKS_MS {
                self.jolts = 2;
            } else if quiet >= REST_MS {
                (self.jolts, self.jolted) = (1, now);
            }
        }
        (self.rest, self.loud) = (Some(pull), now);
        self.jolts == 2
    }
}

pub struct SpeedLock {
    phase: Phase,
    /// Kept until the pager is turned off.
    level: usize,
    /// On the opening page, whether the difficulty is chosen, and whether the knob changes it.
    on_level: bool,
    editing: bool,
    /// Only the first few are used, as many as the level has.
    steps: [Step; STEPS_MAX],
    /// The one being followed.
    step: usize,
    /// Under the arrow, from 0.
    at: i32,
    /// Clicks in the right direction, less those the other way.
    turned: i32,
    /// What `turned` was at the last pass that counted.
    passed_at: Option<i32>,
    passes: i32,
    /// The way of the last click.
    last_way: i32,
    motion: Moved,
    /// Stopped on the last number, so only the press is left.
    unlocking: bool,
    /// How far the list has slid up, in pixels.
    scroll: i32,
    /// From the first click.
    started: Option<u32>,
    /// Taken off the clock, in milliseconds.
    lost: u32,
    /// How far the dial is drawn from where it is, so that it slides.
    lag: i32,
    moved: u32,
}

impl SpeedLock {
    pub const fn new() -> Self {
        SpeedLock {
            phase: Phase::Off,
            level: 0,
            on_level: false,
            editing: false,
            steps: [Step::Flip; STEPS_MAX],
            step: 0,
            at: PIPS - 1,
            turned: 0,
            passed_at: None,
            passes: 0,
            last_way: 0,
            motion: Moved::NOTHING,
            unlocking: false,
            scroll: 0,
            started: None,
            lost: 0,
            lag: 0,
            moved: 0,
        }
    }

    pub fn playing(&self) -> bool {
        self.phase != Phase::Off
    }

    pub fn is_on_title(&self) -> bool {
        self.phase == Phase::Title
    }

    /// Whether there is a lock to crack, and time left.
    pub fn is_locked(&self) -> bool {
        self.phase == Phase::Locked
    }

    /// Whether the clock is running.
    pub fn is_timed(&self) -> bool {
        self.is_locked() && self.started.is_some()
    }

    pub fn is_open(&self) -> bool {
        matches!(self.phase, Phase::Open { .. })
    }

    pub fn is_out_of_time(&self) -> bool {
        matches!(self.phase, Phase::Over { .. })
    }

    /// Goes to the opening page.
    pub fn show_title(&mut self) {
        *self = SpeedLock { phase: Phase::Title, level: self.level, ..SpeedLock::new() };
    }

    /// The directions to follow.
    pub fn steps(&self) -> &[Step] {
        &self.steps[..LEVELS[self.level].steps]
    }

    /// The first and the last are always turns of the dial. A step that needs a sensor the pager
    /// does not have is a turn of the dial too.
    pub fn start(&mut self, hal: &mut dyn Hal) {
        let level = self.level;
        *self = SpeedLock { phase: Phase::Locked, level, moved: hal.now(), ..SpeedLock::new() };
        let (tilts, points) = (hal.accel().is_some(), hal.heading().is_some());
        let mut stunts = [Stunt::Flip; STEPS_MAX];
        let mut found = 0;
        for &stunt in LEVELS[level].pool {
            let works = match stunt {
                Stunt::Flip | Stunt::Shake | Stunt::Knock => tilts,
                Stunt::Face => points,
                Stunt::HandsOff => true,
            };
            if works {
                stunts[found] = stunt;
                found += 1;
            }
        }
        shuffle(hal, &mut stunts[..found]);
        // None comes twice in a round.
        let most = found.min(LEVELS[level].steps / 3);
        let mut left = if most > 0 { between(hal, 1, most as i32) as usize } else { 0 };

        let mut way = if roll(hal, 2) == 0 { 1 } else { -1 };
        let mut from = self.at;
        let last = LEVELS[level].steps - 1;
        for i in 0..=last {
            if (1..last).contains(&i) && roll(hal, (last - i) as u32) < left as u32 {
                left -= 1;
                self.steps[i] = match stunts[left] {
                    Stunt::Flip => Step::Flip,
                    Stunt::Shake => Step::Shake,
                    Stunt::Face => Step::Face(roll(hal, 4) as i32),
                    Stunt::Knock => Step::Knock,
                    Stunt::HandsOff => Step::HandsOff,
                };
                continue;
            }
            // Turning right brings lower numbers to the arrow.
            let number = (from - way * between(hal, APART, PIPS - APART)).rem_euclid(PIPS);
            self.steps[i] = Step::Dial { way, times: between(hal, 1, TIMES_MAX), number };
            (way, from) = (-way, number);
        }
    }

    pub fn stop(&mut self, hal: &mut dyn Hal) {
        self.dismiss();
        hal.vibe(0);
    }

    /// Leaves the motor alone, for when a notice has just started it.
    pub fn dismiss(&mut self) {
        self.phase = Phase::Off;
    }

    /// Goes up one level. False when there is none, so the game is to be left.
    pub fn back(&mut self, hal: &mut dyn Hal) -> bool {
        if !self.is_on_title() {
            hal.vibe(0);
            self.show_title();
            return true;
        }
        core::mem::take(&mut self.editing)
    }

    /// Chooses on the opening page. Then opens the lock, on the last number. Anywhere else nothing
    /// happens. Once open or out of time, starts a new one.
    pub fn press(&mut self, hal: &mut dyn Hal) {
        self.touch(hal);
        match self.phase {
            Phase::Title if self.on_level => self.editing = !self.editing,
            Phase::Title => self.start(hal),
            Phase::Locked if self.is_last() && self.is_passed() && self.is_on_number() => {
                self.phase = Phase::Open { since: hal.now() };
                hal.vibe(OPEN_MS);
            }
            Phase::Open { since } | Phase::Over { since }
                if elapsed(hal.now(), since) >= OVER_MS =>
            {
                self.start(hal)
            }
            _ => {}
        }
    }

    /// One click. 1 is clockwise.
    pub fn turn(&mut self, hal: &mut dyn Hal, way: i32) {
        if self.is_on_title() {
            if self.editing {
                let last = LEVELS.len() as i32 - 1;
                self.level = (self.level as i32 + way).clamp(0, last) as usize;
            } else {
                self.on_level = way > 0;
            }
        }
        if self.phase != Phase::Locked {
            return;
        }
        self.started.get_or_insert(hal.now());
        self.at = (self.at - way).rem_euclid(PIPS);
        self.lag = (self.lag - way * PITCH).clamp(-3 * PITCH, 3 * PITCH);

        self.touch(hal);
        // Being told not to touch anything waits for the dial to stop.
        self.motion.held_since = self.motion.held_since.filter(|_| !self.steps[self.step].is_dial());

        // Turning back from the number, once it has been passed enough, goes on to the next one.
        let Step::Dial { way: right_way, .. } = self.steps[self.step] else { return };
        let turned_back = way != right_way && self.last_way == right_way;
        self.last_way = way;
        let next_is_dial = !self.is_last() && self.steps[self.step + 1].is_dial();
        if turned_back && next_is_dial && self.is_passed() && self.is_on_number() {
            self.go_to(self.step + 1);
        }
        let Step::Dial { way: right_way, number, .. } = self.steps[self.step] else { return };
        self.turned += way * right_way;
        if self.at == number {
            hal.vibe(FELT_MS);
            // Rocking back and forth over it is one pass.
            let new = self.passed_at.is_none_or(|at| self.turned >= at + PIPS);
            if way == right_way && new {
                self.passed_at = Some(self.turned);
                self.passes += 1;
            }
        } else if self.step > 0 && self.is_passed() && !self.is_on_number() {
            // Too far. The count for this direction starts over. As on a real lock, the first number
            // can be passed any number of times more.
            (self.passed_at, self.passes, self.unlocking) = (None, 0, false);
            hal.vibe(SLIP_MS);
        }
    }

    /// The knob was turned or pressed. Where it should have been left alone, that costs time.
    fn touch(&mut self, hal: &mut dyn Hal) {
        if !self.is_locked() || self.steps[self.step] != Step::HandsOff {
            return;
        }
        let now = hal.now();
        if elapsed(now, *self.motion.held_since.get_or_insert(now)) >= GRACE_MS {
            self.lost += TOUCH_COST_MS;
            self.motion.held_since = Some(now);
            hal.vibe(SLIP_MS);
        }
    }

    fn go_to(&mut self, step: usize) {
        self.step = step;
        (self.turned, self.passed_at, self.passes) = (0, None, 0);
        self.motion = Moved::NOTHING;
    }

    fn is_last(&self) -> bool {
        self.step == self.steps().len() - 1
    }

    /// Whether the number has been passed as many times as the direction says.
    fn is_passed(&self) -> bool {
        matches!(self.steps[self.step], Step::Dial { times, .. } if self.passes >= times)
    }

    /// Whether it stands where it last passed the number, or a little farther. When a press or a
    /// move of the whole pager comes next it can also be a little before, since either can move the
    /// knob.
    fn is_on_number(&self) -> bool {
        let turns_next = !self.is_last() && self.steps[self.step + 1].is_dial();
        let before = if turns_next { 0 } else { SLACK };
        self.passed_at.is_some_and(|at| (-before..=SLACK).contains(&(self.turned - at)))
    }

    /// The step that a move of the whole pager would finish now. From a number that is done, that is
    /// the one after it.
    fn waiting_for(&self) -> Option<usize> {
        let step = match self.steps[self.step] {
            Step::Dial { .. } if self.is_last() || !self.is_passed() || !self.is_on_number() => {
                return None
            }
            Step::Dial { .. } => self.step + 1,
            _ => self.step,
        };
        (!self.steps[step].is_dial()).then_some(step)
    }

    /// Where the arrow should be in the list. The row after the last step is the press.
    fn row(&self) -> usize {
        self.step + self.unlocking as usize
    }

    fn left_ms(&self, now: u32) -> u32 {
        let gone = self.started.map_or(0, |at| elapsed(now, at));
        (LEVELS[self.level].seconds * 1000).saturating_sub(gone.saturating_add(self.lost))
    }

    pub fn tick(&mut self, hal: &mut dyn Hal) {
        let now = hal.now();
        let steps = steps_due(&mut self.moved, now);
        for _ in 0..steps {
            self.lag -= self.lag.signum() * (self.lag.abs() / 3).max(1).min(self.lag.abs());
            self.scroll += (self.row() as i32 * ROW_H - self.scroll).signum();
        }
        if !self.is_locked() {
            return;
        }
        let next = self.waiting_for();
        // A knock is over so soon that every chance to feel it counts.
        if steps == 0 && next.is_none_or(|step| self.steps[step] != Step::Knock) {
            return;
        }
        if self.left_ms(now) == 0 {
            self.phase = Phase::Over { since: now };
            hal.vibe(OPEN_MS);
            return;
        }
        match next {
            // This one has to be seen before it can be followed.
            Some(step) if step != self.step && self.steps[step] == Step::HandsOff => {
                if self.motion.held_for(true, now, STOP_MS) {
                    self.go_to(step);
                }
            }
            Some(step) if self.motion.does(self.steps[step], hal) => {
                self.go_to(step + 1);
                self.last_way = 0;
                hal.vibe(DONE_MS);
            }
            Some(_) => {}
            None if self.is_last() && self.is_passed() && self.is_on_number() => {
                self.unlocking |= self.motion.held_for(true, now, STOP_MS);
            }
            None => self.motion = Moved::NOTHING,
        }
    }

    // --- Drawing ---

    pub fn draw(&self, c: &mut Canvas, now: u32) {
        let end = match self.phase {
            Phase::Title => return self.draw_title(c, now),
            Phase::Open { since } | Phase::Over { since } => since,
            _ => now,
        };
        if self.is_open() {
            draw_ending(c, "SUCCESS");
        } else if self.is_out_of_time() {
            draw_ending(c, "TIME UP");
        } else {
            self.draw_steps(c);
        }
        draw_timer(c, self.left_ms(end).div_ceil(100));
        self.draw_dial(c);
    }

    /// In a frame, with the one being followed at the top, next to an arrow.
    fn draw_steps(&self, c: &mut Canvas) {
        const TOP: i32 = 1;
        const BOTTOM: i32 = 33;
        let steps = self.steps();
        for i in 0..=steps.len() {
            let y = 4 + i as i32 * ROW_H - self.scroll;
            if !(TOP - ROW_H..BOTTOM).contains(&y) {
                continue;
            }
            match steps.get(i) {
                Some(&step) => draw_step(c, y, step),
                None => c.small(4, y, "UNLOCK"),
            }
            if i < self.row() {
                c.hline(3, y + 3, 51);
            }
        }
        // What slides past the frame is hidden.
        c.erase(0, 0, WIDTH, TOP + 1);
        c.erase(0, BOTTOM, WIDTH, ROW_H);
        draw_frame(c, (0, 62), (TOP, BOTTOM), 3);
        c.rows(57, 3, &["....#", "...##", "..###", ".####", "#####", ".####", "..###", "...##", "....#"]);
    }

    fn draw_title(&self, c: &mut Canvas, now: u32) {
        draw_name(c);
        let level = &LEVELS[self.level];
        for (label, y, chosen) in [("start game", 27, !self.on_level), (level.name, 39, self.on_level)] {
            let inset = if chosen && self.editing { 7 } else { 0 };
            c.small(5 + inset, y + 2, label);
            if !chosen {
                c.vline(1, y + 2, 7);
                continue;
            }
            if self.editing {
                c.rows(5, y + 3, &LEFT);
            }
            c.rows(53, y + 3, &RIGHT);
            draw_bar(c, y);
        }
        if self.on_level {
            c.small(5, 54, text!("{} steps {}s", level.steps, level.seconds));
        } else {
            draw_stripes(c, 55);
        }
        draw_safe(c, now);
    }

    /// A black drum with white pips, under an arrow.
    fn draw_dial(&self, c: &mut Canvas) {
        const TOP: i32 = 42;
        const BOTTOM: i32 = 63;
        for i in -9..=9 {
            let shown = (self.at + i).rem_euclid(PIPS) + 1;
            let x = MIDDLE + i * PITCH + self.lag;
            if shown % 5 == 0 {
                (-1..=1).for_each(|dx| c.vline(x + dx, TOP + 2, 7));
                let label = text!("{shown}");
                let left = x - (width(label) - 1) / 2;
                // Half a number could be read as another one.
                if left >= 2 && left + width(label) < WIDTH {
                    c.tall(left, TOP + 12, label);
                }
            } else {
                c.vline(x, TOP + 2, 4);
            }
        }
        for y in TOP..=BOTTOM {
            // Every corner is cut.
            let cut = (3 - (y - TOP)).max(3 - (BOTTOM - y)).max(0);
            c.invert(cut, y, WIDTH - 2 * cut, 1);
        }
        c.rows(MIDDLE - 5, TOP - 7, &["###########", ".#########.", "..#######..", "...#####...", "....###....", ".....#....."]);
        // The rail it runs under steps down on both sides of the arrow.
        for (from, to, side) in [(0, MIDDLE - 12, 1), (MIDDLE + 12, WIDTH - 1, -1)] {
            c.hline(from, TOP - 2, to - from + 1);
            let near = if side > 0 { to } else { from };
            c.line(near, TOP - 2, near + side * 4, TOP - 6);
        }
    }
}

static LEFT: [&str; 5] = ["..##", ".##.", "##..", ".##.", "..##"];
static RIGHT: [&str; 5] = ["##..", ".##.", "..##", ".##.", "##.."];

fn draw_step(c: &mut Canvas, y: i32, step: Step) {
    const LEFT_X: i32 = 4;
    /// The last column, clear of the arrow.
    const END: i32 = 54;
    const POINTS: [&str; 4] = ["NORTH", "EAST", "SOUTH", "WEST"];
    match step {
        Step::Dial { way, times, .. } => {
            let (word, arrow) = if way > 0 { ("right", &RIGHT) } else { ("left", &LEFT) };
            c.small(LEFT_X, y, text!("{times}"));
            c.small(LEFT_X + 8, y, word);
            for i in 0..times {
                c.rows(END - 3 - i * 5, y + 1, arrow);
            }
        }
        Step::Flip => c.small(LEFT_X, y, "UPSIDE DOWN"),
        Step::Shake => c.small(LEFT_X, y, "SHAKESHAKE"),
        Step::Knock => c.small(LEFT_X, y, "KNOCK KNOCK"),
        Step::HandsOff => c.small(LEFT_X, y, "DON'T"),
        Step::Face(quarter) => {
            c.small(LEFT_X, y, POINTS[quarter as usize]);
            // The compass needs it.
            c.small(END + 1 - width("flat"), y, "flat");
        }
    }
}

/// With two cut corners, filled in.
fn draw_frame(c: &mut Canvas, (left, right): (i32, i32), (top, bottom): (i32, i32), cut: i32) {
    c.hline(left + cut, top, right - left - cut + 1);
    c.line(left + cut, top, left, top + cut);
    c.vline(left, top + cut, bottom - top - cut + 1);
    c.hline(left, bottom, right - left - cut + 1);
    c.line(right - cut, bottom, right, bottom - cut);
    c.vline(right, top, bottom - top - cut + 1);
    for i in 0..cut {
        c.hline(left, top + i, cut - i - 1);
        c.hline(right - i + 1, bottom - cut + 1 + i, i);
    }
}

/// Slanted, from the left edge to where the list ends.
fn draw_stripes(c: &mut Canvas, y: i32) {
    for x in (0..58).step_by(6) {
        for row in 0..7 {
            c.hline(x + 6 - row, y + row, 3);
        }
    }
    c.erase(60, y, 6, 7);
}

/// A solid bar with a cut corner, over what is drawn there.
fn draw_bar(c: &mut Canvas, y: i32) {
    for row in 0..11 {
        c.invert(1, y + row, 59 - (row - 7).max(0), 1);
    }
}

/// On a banner.
fn draw_name(c: &mut Canvas) {
    // The name at twice the size, leaning to the right.
    const GAP: i32 = 5;
    const TOP: i32 = 1;
    const H: i32 = 23;
    let mut name = Canvas::new();
    name.tall(0, 0, "SPEED");
    name.tall(width("SPEED") + GAP, 0, "LOCK");
    let w = width("SPEED") + GAP + width("LOCK");
    let left = (WIDTH - 2 * w - 6) / 2;
    for (x, y) in (0..w).flat_map(|x| (0..9).map(move |y| (x, y))) {
        if name.get(x, y) {
            for row in [2 * y, 2 * y + 1] {
                c.hline(left + 2 * x + 6 - row / 3, TOP + 4 + row, 2);
            }
        }
    }
    for row in 0..H {
        let lean = (H - 1 - row) / 3;
        c.invert(lean, TOP + row, WIDTH - 7, 1);
    }
}

/// The dial from the front, turning one way and then the other. Only its top half shows.
fn draw_safe(c: &mut Canvas, now: u32) {
    const X: i32 = 96;
    const Y: i32 = 63;
    const R: i32 = 31;
    const TURN_MS: u32 = 2400;
    const REST_MS: u32 = 500;
    let t = now % (2 * (TURN_MS + REST_MS));
    let (back, t) = (t >= TURN_MS + REST_MS, t % (TURN_MS + REST_MS));
    let gone = (t.min(TURN_MS) * 44 / TURN_MS) as i32;
    let angle = if back { 44 - gone } else { gone };

    c.disc(X, Y, R, R, true);
    let at = |angle: i32, r: i32| (X + turn_of(angle) * r / 256, Y - turn_of(angle + 25) * r / 256);
    let spoke = |c: &mut Canvas, angle: i32, from: i32, to: i32, w: i32| {
        for r in from..=to {
            let (x, y) = at(angle, r);
            c.erase(x - w / 2, y - w / 2, w, w);
        }
    };
    for pip in 0..25 {
        let (from, w) = if pip % 5 == 0 { (22, 3) } else { (26, 1) };
        spoke(c, angle + pip * 4, from, R - 3, w);
    }
    c.disc(X, Y, 17, 17, false);
    c.disc(X, Y, 15, 15, true);
    (0..3).for_each(|arm| spoke(c, angle + arm * 100 / 3, 4, 11, 3));
    c.rows(X - 3, 27, &["#######", ".#####.", "..###..", "...#..."]);
}

/// The sine of so many hundredths of a turn, times 256.
fn turn_of(hundredths: i32) -> i32 {
    const QUARTER: [i32; 26] = [
        0, 16, 32, 48, 64, 79, 94, 109, 123, 137, 150, 163, 175, 187, 197, 207, 216, 224, 232, 238, 243, 248, 251, 254, 255, 256,
    ];
    let n = hundredths.rem_euclid(100);
    let half = n % 50;
    let size = QUARTER[half.min(50 - half) as usize];
    if n < 50 { size } else { -size }
}

fn draw_ending(c: &mut Canvas, words: &str) {
    draw_stripes(c, 1);
    draw_stripes(c, 28);
    c.tall(1 + (59 - width(words)) / 2, 14, words);
    c.invert(1, 11, 59, 14);
}

/// Tenths of a second, in a frame.
fn draw_timer(c: &mut Canvas, tenths: u32) {
    const RIGHT: i32 = 127;
    draw_frame(c, (65, RIGHT), (1, 33), 5);

    let mut left = tenths.min(9999);
    let mut x = RIGHT - 4 - DIGIT_W;
    for place in 0..4 {
        if place > 1 && left == 0 {
            // Not lit, but still there.
            draw_digit(c, x, 8, 8);
            for (dx, dy) in (0..DIGIT_W).flat_map(|dx| (0..19).map(move |dy| (dx, dy))) {
                if dx % 2 != 0 || dy % 2 != 0 {
                    c.put(x + dx, 8 + dy, false);
                }
            }
        } else {
            draw_digit(c, x, 8, left % 10);
        }
        left /= 10;
        x -= DIGIT_W + 2;
        if place == 0 {
            x -= 3;
            c.rows(x + DIGIT_W + 1, 24, &["###", "###", "###"]);
        }
    }
}

const DIGIT_W: i32 = 11;

/// Seven segments, each with slanted ends. 19 high.
fn draw_digit(c: &mut Canvas, x: i32, y: i32, n: u32) {
    // From the lowest bit: top, top right, bottom right, bottom, bottom left, top left, middle.
    const LIT: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
    let lit = |segment: u8| LIT[n as usize] >> segment & 1 != 0;
    for i in 0..3 {
        let across = |c: &mut Canvas, y: i32, inset: i32| c.hline(x + 1 + inset, y, 9 - 2 * inset);
        let down = |c: &mut Canvas, x: i32, y: i32| c.vline(x, y + i, 8 - 2 * i);
        if lit(0) {
            across(c, y + i, i);
        }
        if lit(3) {
            across(c, y + 18 - i, i);
        }
        if lit(6) {
            across(c, y + 8 + i, (i - 1).abs() + 1);
        }
        for (segment, x, y) in
            [(1, x + 10 - i, y + 1), (2, x + 10 - i, y + 10), (4, x + i, y + 10), (5, x + i, y + 1)]
        {
            if lit(segment) {
                down(c, x, y);
            }
        }
    }
}

/// Into a random order.
fn shuffle<T>(hal: &mut dyn Hal, of: &mut [T]) {
    for i in (1..of.len()).rev() {
        of.swap(i, roll(hal, i as u32 + 1) as usize);
    }
}

/// For the Games tab: the dial from the front, with an arrow over it.
pub fn draw_icon(c: &mut Canvas) {
    const X: i32 = 32;
    const Y: i32 = 49;
    c.rows(X - 3, 31, &["#######", ".#####.", "..###..", "...#..."]);
    c.disc(X, Y, 13, 13, true);
    // Pips around the edge, a ring, and a handle.
    for (dx, dy) in [(0, -11), (8, -8), (11, 0), (8, 8), (0, 11), (-8, 8), (-11, 0), (-8, -8)] {
        c.put(X + dx, Y + dy, false);
        c.put(X + dx - dx.signum(), Y + dy - dy.signum(), false);
    }
    c.disc(X, Y, 7, 7, false);
    c.disc(X, Y, 5, 5, true);
    c.erase(X, Y - 5, 1, 5);
}

#[cfg(test)]
mod tests {
    use super::super::STEP_MS;
    use super::*;
    use crate::hal::{Accel, Heading, Knob, Received};

    /// Remembers what the motor was last told.
    #[derive(Default)]
    struct Hands {
        canvas: Canvas,
        felt: Option<u16>,
        seed: u8,
        now: u32,
        /// `None` for a pager without the sensors.
        accel: Option<(i16, i16, i16)>,
        heading: Option<i32>,
        tilt_deg: i32,
    }

    impl Hal for Hands {
        fn display(&mut self) -> &mut Canvas {
            &mut self.canvas
        }
        fn flush(&mut self) {}
        fn knob(&mut self) -> Option<Knob> {
            None
        }
        fn back(&mut self) -> bool {
            false
        }
        fn random(&mut self, out: &mut [u8]) {
            for b in out {
                self.seed = self.seed.wrapping_mul(141).wrapping_add(89);
                *b = self.seed;
            }
        }
        fn set_whisper(&mut self, _on: bool) {}
        fn send(&mut self, _bytes: &[u8]) {}
        fn receive(&mut self) -> Option<Received> {
            None
        }
        fn load(&mut self, _out: &mut [u8]) -> usize {
            0
        }
        fn save(&mut self, _bytes: &[u8]) -> bool {
            true
        }
        fn now(&self) -> u32 {
            self.now
        }
        fn accel(&mut self) -> Option<Accel> {
            self.accel.map(|(x, y, z)| Accel { x, y, z, motor: false })
        }
        fn heading(&mut self) -> Option<Heading> {
            let tilt_deg = self.tilt_deg;
            self.heading.map(|degrees| Heading { tilt_deg, still: true, motor: false, degrees })
        }
        fn vibe(&mut self, ms: u16) {
            self.felt = Some(ms);
        }
    }

    fn lock(directions: [(i32, i32, i32); 3]) -> SpeedLock {
        lock_of(1, &directions.map(|(way, times, number)| Step::Dial { way, times, number }))
    }

    fn lock_of(level: usize, steps: &[Step]) -> SpeedLock {
        let mut lock = SpeedLock { phase: Phase::Locked, level, ..SpeedLock::new() };
        lock.steps[..steps.len()].copy_from_slice(steps);
        lock
    }

    fn wait(lock: &mut SpeedLock, hal: &mut Hands, ms: u32) {
        for _ in 0..ms / STEP_MS {
            hal.now += STEP_MS;
            lock.tick(hal);
        }
    }

    fn shake(lock: &mut SpeedLock, hal: &mut Hands, jolts: i32, gap: u32) {
        for _ in 0..jolts {
            hal.accel = Some((1500, 0, 1000));
            wait(lock, hal, 60);
            hal.accel = LEVEL;
            wait(lock, hal, gap - 60);
        }
    }

    const LEVEL: Option<(i16, i16, i16)> = Some((0, 0, 1000));

    /// Returns after which clicks something was felt, and for how long.
    fn turn(lock: &mut SpeedLock, hal: &mut Hands, way: i32, clicks: i32) -> Vec<(i32, u16)> {
        (1..=clicks)
            .filter_map(|n| {
                lock.turn(hal, way);
                hal.felt.take().map(|ms| (n, ms))
            })
            .collect()
    }

    /// 3 left, 2 right, 1 left.
    const EXAMPLE: [(i32, i32, i32); 3] = [(-1, 3, 9), (1, 2, 20), (-1, 1, 4)];

    #[test]
    fn following_the_directions_opens_it() {
        let (mut lock, mut hal) = (lock(EXAMPLE), Hands::default());
        let felt = |n| (n, FELT_MS);
        assert_eq!(turn(&mut lock, &mut hal, -1, 60), [felt(10), felt(35), felt(60)]);
        assert_eq!(turn(&mut lock, &mut hal, 1, 39), [felt(14), felt(39)]);
        assert_eq!(turn(&mut lock, &mut hal, -1, 8), []);
        lock.press(&mut hal);
        assert!(!lock.is_open());
        assert_eq!(turn(&mut lock, &mut hal, -1, 1), [felt(1)]);
        assert!(!lock.is_open());
        lock.press(&mut hal);
        assert!(lock.is_open());
        assert_eq!(hal.felt, Some(OPEN_MS));
    }

    #[test]
    fn a_press_opens_it_only_on_the_last_number() {
        for (past, way, opens) in [(2, -1, true), (3, -1, false), (2, 1, true), (3, 1, false)] {
            let (mut lock, mut hal) = (lock(EXAMPLE), Hands::default());
            for (way, clicks) in [(-1, 60), (1, 39), (-1, 9)] {
                assert!(!lock.is_open());
                turn(&mut lock, &mut hal, way, clicks);
                // On the first two numbers it does nothing.
                if lock.step < 2 {
                    lock.press(&mut hal);
                }
            }
            turn(&mut lock, &mut hal, way, past);
            lock.press(&mut hal);
            assert_eq!(lock.is_open(), opens, "{past} {way}");
        }
    }

    #[test]
    fn stopping_on_the_last_number_brings_up_unlock() {
        let (mut lock, mut hal) = (lock(EXAMPLE), Hands::default());
        for (way, clicks) in [(-1, 60), (1, 39), (-1, 9)] {
            wait(&mut lock, &mut hal, 1000);
            assert_eq!((lock.row(), lock.scroll), (lock.step, lock.step as i32 * ROW_H));
            turn(&mut lock, &mut hal, way, clicks);
        }
        wait(&mut lock, &mut hal, STOP_MS - 40);
        assert_eq!(lock.row(), 2);
        wait(&mut lock, &mut hal, 1000);
        assert_eq!((lock.row(), lock.scroll), (3, 3 * ROW_H));
        // Still on it, and then too far.
        turn(&mut lock, &mut hal, -1, SLACK);
        assert_eq!(lock.row(), 3);
        turn(&mut lock, &mut hal, -1, 1);
        assert_eq!(lock.row(), 2);
    }

    #[test]
    fn the_first_number_can_be_passed_more_times() {
        for extra in 0..4 {
            for past in 0..=SLACK {
                let (mut lock, mut hal) = (lock(EXAMPLE), Hands::default());
                let felt = turn(&mut lock, &mut hal, -1, 60 + extra * PIPS + past);
                assert_eq!(felt.len() as i32, 3 + extra);
                assert!(felt.iter().all(|&(_, ms)| ms == FELT_MS));
                turn(&mut lock, &mut hal, 1, 1);
                assert_eq!(lock.step, 1);
            }
        }
    }

    #[test]
    fn it_has_to_stop_on_the_first_number() {
        let (mut lock, mut hal) = (lock(EXAMPLE), Hands::default());
        // Too soon, and then too far past it. Backing onto it is not stopping there either.
        turn(&mut lock, &mut hal, -1, 35);
        turn(&mut lock, &mut hal, 1, 1);
        assert_eq!(lock.step, 0);
        turn(&mut lock, &mut hal, -1, 1 + PIPS + SLACK + 1);
        turn(&mut lock, &mut hal, 1, 10);
        assert_eq!(lock.step, 0);
        // Once more around, to it, and back.
        turn(&mut lock, &mut hal, -1, 10 - SLACK - 1 + PIPS);
        turn(&mut lock, &mut hal, 1, 1);
        assert_eq!(lock.step, 1);
    }

    #[test]
    fn too_far_past_a_later_number_starts_it_over() {
        let (mut lock, mut hal) = (lock(EXAMPLE), Hands::default());
        turn(&mut lock, &mut hal, -1, 60);
        turn(&mut lock, &mut hal, 1, 39 + SLACK);
        assert_eq!((lock.step, lock.passes), (1, 2));
        assert_eq!(turn(&mut lock, &mut hal, 1, 1), [(1, SLIP_MS)]);
        assert_eq!((lock.step, lock.passes), (1, 0));
        turn(&mut lock, &mut hal, 1, 2 * PIPS - SLACK - 1);
        assert_eq!((lock.step, lock.passes), (1, 2));
        turn(&mut lock, &mut hal, -1, 1);
        assert_eq!(lock.step, 2);
    }

    #[test]
    fn rocking_over_the_number_is_one_pass() {
        let (mut lock, mut hal) = (lock(EXAMPLE), Hands::default());
        turn(&mut lock, &mut hal, -1, 11);
        for _ in 0..5 {
            assert_eq!(turn(&mut lock, &mut hal, 1, 2), [(1, FELT_MS)]);
            assert_eq!(turn(&mut lock, &mut hal, -1, 2), [(1, FELT_MS)]);
        }
        assert_eq!((lock.step, lock.passes), (0, 1));
    }

    #[test]
    fn every_lock_can_be_opened_by_feel() {
        for (seed, level) in (0..=255).flat_map(|seed| (0..LEVELS.len()).map(move |l| (seed, l))) {
            let mut hal = Hands { seed, accel: LEVEL, heading: Some(45), ..Hands::default() };
            let mut lock = SpeedLock { level, ..SpeedLock::new() };
            lock.start(&mut hal);
            let steps = lock.steps().to_vec();
            assert_eq!(steps.len(), LEVELS[level].steps);
            let stunts: Vec<_> = steps.iter().filter(|s| !s.is_dial()).collect();
            assert!(stunts.len() <= steps.len() / 3);
            assert_eq!(stunts.is_empty(), LEVELS[level].pool.is_empty());
            assert!(steps[0].is_dial() && steps[steps.len() - 1].is_dial());
            let mut last_way = 0;
            for (i, &step) in steps.iter().enumerate() {
                match step {
                    Step::Dial { way, times, .. } => {
                        assert!((1..=TIMES_MAX).contains(&times) && way != last_way);
                        last_way = way;
                        let mut felt = 0;
                        while felt < times {
                            felt += turn(&mut lock, &mut hal, way, 1).len() as i32;
                        }
                    }
                    Step::Flip => {
                        hal.accel = Some((0, 0, -1000));
                        wait(&mut lock, &mut hal, HOLD_MS + 2 * STEP_MS);
                        hal.accel = LEVEL;
                    }
                    Step::Shake => shake(&mut lock, &mut hal, JOLTS as i32, 200),
                    Step::Face(quarter) => {
                        hal.heading = Some(quarter * 90);
                        wait(&mut lock, &mut hal, HOLD_MS + 2 * STEP_MS);
                        hal.heading = Some(45);
                    }
                    Step::Knock => {
                        wait(&mut lock, &mut hal, 400);
                        knock(&mut lock, &mut hal, 2, 200, 200);
                    }
                    Step::HandsOff => wait(&mut lock, &mut hal, STOP_MS + HANDS_OFF_MS + 60),
                }
                if !step.is_dial() {
                    assert_eq!(lock.step, i + 1);
                    assert_eq!(hal.felt.take(), Some(DONE_MS));
                }
            }
            assert!(!lock.is_open());
            lock.press(&mut hal);
            assert!(lock.is_open());
        }
    }

    #[test]
    fn rounds_draw_from_the_whole_pool() {
        for (level, kinds, most) in [(0, 0, 0), (1, 0, 0), (2, 2, 2), (3, 6, 2), (4, 8, 4)] {
            let mut hal = Hands { accel: LEVEL, heading: Some(45), ..Hands::default() };
            let (mut seen, mut counts) = (Vec::new(), Vec::new());
            for seed in 0..=255 {
                hal.seed = seed;
                let mut lock = SpeedLock { level, ..SpeedLock::new() };
                lock.start(&mut hal);
                let stunts: Vec<_> = lock.steps().iter().filter(|s| !s.is_dial()).copied().collect();
                counts.push(stunts.len());
                for step in stunts {
                    if !seen.contains(&step) {
                        seen.push(step);
                    }
                }
            }
            // Each compass point is one.
            assert_eq!(seen.len(), kinds, "{seen:?}");
            assert_eq!(counts.iter().max(), Some(&most));
            assert_eq!(counts.iter().min(), Some(&most.min(1)));
        }
    }

    #[test]
    fn without_the_sensors_every_step_is_the_dial() {
        for level in 0..LEVELS.len() {
            let mut lock = SpeedLock { level, ..SpeedLock::new() };
            lock.start(&mut Hands::default());
            assert!(lock.steps().iter().all(|s| s.is_dial() || *s == Step::HandsOff));
        }
    }

    /// A number to stop on, and then something to do with the pager.
    fn then(step: Step) -> (SpeedLock, Hands) {
        let dial = |way| Step::Dial { way, times: 1, number: 9 };
        let lock = lock_of(1, &[dial(-1), step, dial(1)]);
        (lock, Hands { accel: LEVEL, heading: Some(180), ..Hands::default() })
    }

    #[test]
    fn a_move_counts_only_on_the_number() {
        let over = Some((0, -900, 300));
        for (clicks, step) in [(5, 0), (8, 0), (10, 2), (12, 2), (13, 0), (35, 2)] {
            let (mut lock, mut hal) = then(Step::Flip);
            turn(&mut lock, &mut hal, -1, clicks);
            hal.accel = over;
            wait(&mut lock, &mut hal, 1000);
            assert_eq!(lock.step, step, "{clicks}");
        }
        // Turning back does not go past it.
        let (mut lock, mut hal) = then(Step::Flip);
        turn(&mut lock, &mut hal, -1, 10);
        turn(&mut lock, &mut hal, 1, 1);
        assert_eq!(lock.step, 0);
        // Held the usual way, tipped toward the player, is not upside down.
        hal.accel = Some((0, 900, 300));
        wait(&mut lock, &mut hal, 1000);
        assert_eq!(lock.step, 0);
    }

    #[test]
    fn a_shake_is_several_jolts_close_together() {
        for (jolts, gap, step) in [(3, 200, 0), (4, 200, 2), (4, 340, 2), (9, 500, 0)] {
            let (mut lock, mut hal) = then(Step::Shake);
            turn(&mut lock, &mut hal, -1, 10);
            shake(&mut lock, &mut hal, jolts, gap);
            assert_eq!(lock.step, step, "{jolts} {gap}");
        }
    }

    #[test]
    fn facing_needs_the_pager_flat() {
        for (degrees, tilt_deg, step) in
            [(0, 0, 2), (330, 10, 2), (30, 20, 2), (31, 0, 0), (180, 0, 0), (0, 30, 0)]
        {
            let (mut lock, mut hal) = then(Step::Face(0));
            turn(&mut lock, &mut hal, -1, 10);
            (hal.heading, hal.tilt_deg) = (Some(degrees), tilt_deg);
            wait(&mut lock, &mut hal, 1000);
            assert_eq!(lock.step, step, "{degrees} {tilt_deg}");
        }
    }

    fn knock(lock: &mut SpeedLock, hal: &mut Hands, times: i32, pull: i16, gap: u32) {
        for _ in 0..times {
            hal.accel = Some((0, 0, 1000 + pull));
            wait(lock, hal, 20);
            hal.accel = LEVEL;
            wait(lock, hal, gap - 20);
        }
    }

    #[test]
    fn two_knocks_on_a_quiet_table() {
        for (times, pull, gap, step) in
            [(2, 100, 200, 2), (2, -100, 600, 2), (1, 100, 200, 0), (2, 60, 200, 0), (3, 100, 1200, 0)]
        {
            let (mut lock, mut hal) = then(Step::Knock);
            turn(&mut lock, &mut hal, -1, 10);
            wait(&mut lock, &mut hal, 400);
            knock(&mut lock, &mut hal, times, pull, gap);
            assert_eq!(lock.step, step, "{times} {pull} {gap}");
        }
        // Being carried around is not knocking.
        let (mut lock, mut hal) = then(Step::Knock);
        turn(&mut lock, &mut hal, -1, 10);
        for i in 0..200 {
            hal.accel = Some((0, (i * 37 % 300) as i16, 1000 - (i * 53 % 200) as i16));
            wait(&mut lock, &mut hal, 20);
        }
        assert_eq!(lock.step, 0);
    }

    #[test]
    fn touching_when_told_not_to_costs_time() {
        let (mut lock, mut hal) = then(Step::HandsOff);
        turn(&mut lock, &mut hal, -1, 10);
        wait(&mut lock, &mut hal, STOP_MS - 40);
        turn(&mut lock, &mut hal, -1, 1);
        wait(&mut lock, &mut hal, STOP_MS - 40);
        assert_eq!(lock.step, 0, "the dial had not stopped");
        wait(&mut lock, &mut hal, 60);
        assert_eq!((lock.step, hal.felt), (1, None));
        // Too soon to have read it.
        lock.press(&mut hal);
        turn(&mut lock, &mut hal, -1, 1);
        assert_eq!(lock.lost, 0);
        wait(&mut lock, &mut hal, 1500);
        let left = lock.left_ms(hal.now);
        // One slip of the knob is several clicks.
        assert_eq!(turn(&mut lock, &mut hal, 1, 5), [(1, SLIP_MS)]);
        assert_eq!(lock.left_ms(hal.now), left - TOUCH_COST_MS);
        wait(&mut lock, &mut hal, 1500);
        lock.press(&mut hal);
        assert_eq!(lock.left_ms(hal.now), left - 1500 - 2 * TOUCH_COST_MS);
        wait(&mut lock, &mut hal, HANDS_OFF_MS - 20);
        assert_eq!(lock.step, 1);
        wait(&mut lock, &mut hal, 40);
        assert_eq!((lock.step, hal.felt), (2, Some(DONE_MS)));
    }

    #[test]
    fn it_runs_out_of_time_from_the_first_click() {
        let (mut lock, mut hal) = (lock(EXAMPLE), Hands::default());
        wait(&mut lock, &mut hal, 90_000);
        assert!(lock.is_locked());
        turn(&mut lock, &mut hal, -1, 1);
        wait(&mut lock, &mut hal, 59_980);
        assert!(lock.is_locked());
        wait(&mut lock, &mut hal, 20);
        assert!(lock.is_out_of_time());
        assert_eq!(turn(&mut lock, &mut hal, -1, 30), [(1, OPEN_MS)]);
        // A press right away is a slip of the hand.
        lock.press(&mut hal);
        assert!(lock.is_out_of_time());
        wait(&mut lock, &mut hal, OVER_MS);
        lock.press(&mut hal);
        assert!(lock.is_locked() && lock.steps().len() == 3);
    }
}
