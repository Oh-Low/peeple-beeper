//! The fight after a hook: a pond seen from above, a fish, and a crosshair moved by tipping the
//! pager.

use super::panel::{draw_frame, readout, turn_of};
use super::sign;
use super::{per_step, steps_due, PX};
use crate::canvas::{Canvas, Picture, HEIGHT, WIDTH};
use crate::hal::{roll, Hal};
use crate::util::isqrt;

const POND_W: i32 = 117;
const POND_H: i32 = HEIGHT;
const AIM_R: i32 = 12;
/// How near the edge the middle of the fish or the crosshair can get.
const SHORE: i32 = 6;

/// The way the pager is held at the hook counts as level. This is how many steps that takes.
const SETTLE_STEPS: u8 = 16;
/// Tipping, in thousandths of a g from level. 250 is about 14 degrees.
const TILT_DEAD: i32 = 40;
const TILT_PER_PX: i32 = 4;
const AIM_MAX: i32 = 80;

/// About 5 seconds on the fish to fill the bar, and 10 off it to empty.
const FILL_FULL: i32 = 500;
const FILL_UP: i32 = 2;
const FILL_DOWN: i32 = 1;

pub const DROP_MS: u32 = 600;

// --- Fish ---

/// How hard the fish in a pond are to follow. A harder pond needs only another of these.
pub struct Temper {
    /// Pixels a second.
    speed: i32,
    /// It changes its mind about once in this many steps, or 50 to the second.
    turn_every: u32,
    /// One in this many changes of mind is a dart, at this many percent of its speed.
    dart_one_in: u32,
    dart_percent: i32,
    /// How gently it speeds up and turns. At 1 it does so at once.
    ease: i32,
}

pub static CALM: Temper =
    Temper { speed: 24, turn_every: 150, dart_one_in: 6, dart_percent: 130, ease: 8 };
/// The first fish there was. No pond has it now, but it is a start for a harder one, and the
/// comparison with the C version uses it.
pub static WILD: Temper =
    Temper { speed: 28, turn_every: 50, dart_one_in: 3, dart_percent: 150, ease: 5 };

/// One row for each fish. To add one, write how it swims and give it a row.
struct Kind {
    /// Runs every step and sets the fish's speed. The pond moves it and keeps it inside.
    swim: fn(&mut Swim, &Temper, &mut dyn Hal),
    /// Pounds.
    weight: (u32, u32),
    /// Facing right, and `None` draws a stand-in shape. On the water, the ink
    /// of the small one is what is light. The large one has 74 by 38 to itself.
    small: Option<&'static Picture>,
    large: Option<&'static Picture>,
}

static KINDS: [Kind; 1] =
    [Kind { swim: skittish, weight: (5, 20), small: None, large: None }];

#[derive(Clone, Copy, Default)]
struct Point {
    x: i32,
    y: i32,
}

impl Point {
    fn anywhere(hal: &mut dyn Hal) -> Point {
        let mut along = |size: i32| (SHORE + roll(hal, (size - 2 * SHORE) as u32) as i32) * PX;
        Point { x: along(POND_W), y: along(POND_H) }
    }

    fn keep_in(&mut self) {
        self.x = self.x.clamp(SHORE * PX, (POND_W - 1 - SHORE) * PX);
        self.y = self.y.clamp(SHORE * PX, (POND_H - 1 - SHORE) * PX);
    }

    fn length(self) -> i32 {
        isqrt(self.x as i64 * self.x as i64 + self.y as i64 * self.y as i64)
    }

    fn pixel(self) -> (i32, i32) {
        (self.x / PX, self.y / PX)
    }
}

#[derive(Clone, Copy, Default)]
struct Swim {
    at: Point,
    speed: Point,
    /// For the way it swims. What they mean is up to that.
    goal: Point,
    rest: u32,
    dart: u32,
    /// The last way it swam. It keeps it while it rests.
    facing: Point,
    /// Where its tail is, in hundredths of a beat.
    beat: i32,
}

impl Swim {
    fn go(&mut self) {
        self.at.x += self.speed.x;
        self.at.y += self.speed.y;
        self.at.keep_in();
        let speed = self.speed.length();
        if speed > per_step(4) {
            self.facing = self.speed;
        }
        self.beat = (self.beat + 2 + speed / 40) % 100;
    }
}

/// Swims for a random spot, but can change its mind on the way, sometimes with a dart. Rests a
/// little at each spot it does reach.
fn skittish(fish: &mut Swim, temper: &Temper, hal: &mut dyn Hal) {
    let to = Point { x: fish.goal.x - fish.at.x, y: fish.goal.y - fish.at.y };
    let far = to.length();
    let mut want = Point::default();
    let mut turn = false;
    fish.dart = fish.dart.saturating_sub(1);
    if fish.rest > 0 {
        fish.rest -= 1;
        turn = fish.rest == 0;
    } else if far < 4 * PX {
        fish.rest = 3 + roll(hal, 15);
    } else {
        let speed = per_step(temper.speed) * if fish.dart > 0 { temper.dart_percent } else { 100 } / 100;
        want.x = (to.x as i64 * speed as i64 / far as i64) as i32;
        want.y = (to.y as i64 * speed as i64 / far as i64) as i32;
        turn = roll(hal, temper.turn_every) == 0;
    }
    if turn {
        fish.goal = Point::anywhere(hal);
        if roll(hal, temper.dart_one_in) == 0 {
            fish.dart = 10 + roll(hal, 10);
        }
    }
    fish.speed.x += (want.x - fish.speed.x) / temper.ease;
    fish.speed.y += (want.y - fish.speed.y) / temper.ease;
}

// --- Play ---

pub struct Pond {
    kind: usize,
    temper: &'static Temper,
    at: u32,
    settle: u8,
    level: Point,
    tilt: Option<Point>,
    aim: Point,
    fish: Swim,
    fill: i32,
    on_fish: bool,
}

/// What came out of the pond.
#[derive(Clone, Copy)]
pub struct Catch {
    kind: usize,
    /// Tenths of a pound.
    weight: u32,
}

impl Pond {
    pub fn new(temper: &'static Temper, hal: &mut dyn Hal) -> Pond {
        let kind = roll(hal, KINDS.len() as u32) as usize;
        let (at, goal) = (Point::anywhere(hal), Point::anywhere(hal));
        Pond {
            kind,
            temper,
            at: hal.now(),
            settle: SETTLE_STEPS,
            level: Point::default(),
            tilt: None,
            aim: Point { x: POND_W / 2 * PX, y: POND_H / 2 * PX },
            fish: Swim { at, goal, facing: Point { x: PX, y: 0 }, ..Swim::default() },
            fill: 0,
            on_fish: false,
        }
    }

    /// Right and down are positive.
    fn read_tilt(&mut self, hal: &mut dyn Hal) {
        let Some(a) = hal.accel().filter(|a| !a.motor) else { return };
        let now = Point { x: -(a.x as i32), y: a.y as i32 };
        match &mut self.tilt {
            Some(tilt) => {
                tilt.x += (now.x - tilt.x) / 3;
                tilt.y += (now.y - tilt.y) / 3;
            }
            None => {
                self.tilt = Some(now);
                self.level = now;
            }
        }
    }

    /// Returns the catch once the bar is full.
    pub fn tick(&mut self, hal: &mut dyn Hal) -> Option<Catch> {
        let steps = steps_due(&mut self.at, hal.now());
        if steps == 0 {
            return None;
        }
        self.read_tilt(hal);
        for _ in 0..steps {
            self.step(hal);
            if self.fill >= FILL_FULL {
                return Some(Catch { kind: self.kind, weight: weigh(&KINDS[self.kind], hal) });
            }
        }
        None
    }

    fn step(&mut self, hal: &mut dyn Hal) {
        let tilt = self.tilt.unwrap_or_default();
        if self.settle > 0 {
            self.settle -= 1;
            self.level = tilt;
            return;
        }
        self.aim.x += aim_speed(tilt.x - self.level.x);
        self.aim.y += aim_speed(tilt.y - self.level.y);
        self.aim.keep_in();

        (KINDS[self.kind].swim)(&mut self.fish, self.temper, hal);
        self.fish.go();

        let dx = (self.fish.at.x - self.aim.x) as i64;
        let dy = (self.fish.at.y - self.aim.y) as i64;
        let reach = (AIM_R * PX) as i64;
        self.on_fish = dx * dx + dy * dy <= reach * reach;
        let change = if self.on_fish { FILL_UP } else { -FILL_DOWN };
        self.fill = (self.fill + change).clamp(0, FILL_FULL);
    }

    pub fn draw(&self, c: &mut Canvas) {
        let (x, y) = self.fish.at.pixel();
        let mut fish = Canvas::new();
        draw_small(&mut fish, &KINDS[self.kind], &self.fish);
        draw_water(c);
        draw_waves(c, self.at, x, y);
        // The edge first, all the way round.
        for light in [false, true] {
            for (px, py) in (x - 16..=x + 16).flat_map(|px| (y - 16..=y + 16).map(move |py| (px, py))) {
                if fish.get(px, py) {
                    if light {
                        c.put(px, py, false);
                    } else {
                        (-1..=1).for_each(|dy| c.hline(px - 1, py + dy, 3));
                    }
                }
            }
        }
        let (ax, ay) = self.aim.pixel();
        draw_aim(c, ax, ay, self.on_fish.then_some(&fish));
        // The crosshair can hang over the shore, but not over the gauge.
        c.erase(POND_W, 0, WIDTH - POND_W, HEIGHT);
        draw_gauge(c, self.fill);
    }
}

fn aim_speed(tilt: i32) -> i32 {
    let past = match tilt {
        t if t > TILT_DEAD => t - TILT_DEAD,
        t if t < -TILT_DEAD => t + TILT_DEAD,
        _ => return 0,
    };
    per_step((past / TILT_PER_PX).clamp(-AIM_MAX, AIM_MAX))
}

/// The average of four rolls. Near the middle is common, and near either end is rare.
fn weigh(kind: &Kind, hal: &mut dyn Hal) -> u32 {
    let (low, high) = kind.weight;
    let sum: u32 = (0..4).map(|_| roll(hal, (high - low) * 10 + 1)).sum();
    low * 10 + (sum + 2) / 4
}

// --- Drawing ---

/// How far the bank reaches in, by how far along it. It repeats.
const BANK: [i32; 16] = [1, 1, 2, 2, 3, 3, 3, 2, 2, 1, 1, 0, 0, 0, 1, 1];

fn is_water(x: i32, y: i32) -> bool {
    /// How round the corners are.
    const ROUND: i32 = 9;
    let bank = |along: i32| BANK[(along / 2 % 16) as usize];
    let left = x - bank(y + 6);
    let right = POND_W - 1 - x - bank(y + 21);
    let top = y - bank(x);
    let bottom = POND_H - 1 - y - bank(x + 13);
    let (side, end) = (left.min(right), top.min(bottom));
    let (dx, dy) = ((ROUND - side).max(0), (ROUND - end).max(0));
    side >= 0 && end >= 0 && dx * dx + dy * dy <= ROUND * ROUND + 4
}

/// Dark, inside an uneven bank.
fn draw_water(c: &mut Canvas) {
    for (x, y) in (0..POND_W).flat_map(|x| (0..POND_H).map(move |y| (x, y))) {
        if is_water(x, y) {
            c.set(x, y);
        }
    }
}

fn draw_small(c: &mut Canvas, kind: &Kind, fish: &Swim) {
    let (x, y) = fish.at.pixel();
    match kind.small {
        Some(p) => {
            c.picture_flipped(p, x - p.width / 2, y - p.height / 2, fish.facing.x < 0, false)
        }
        None => draw_small_stand_in(c, fish),
    }
}

/// A fish that crosses dark water from one side to the other, and later comes back. Nothing is drawn
/// outside of `left` to `right`.
pub fn draw_passing(c: &mut Canvas, now: u32, (left, right): (i32, i32), y: i32) {
    const CROSS_MS: u32 = 5000;
    /// Out of sight on each side.
    const PAST: i32 = 14;
    let (trip, t) = (now / CROSS_MS, (now % CROSS_MS) as i32);
    let gone = (right - left + 2 * PAST) * PX / 8 * t / (CROSS_MS as i32 / 8);
    let way = if trip.is_multiple_of(2) { 1 } else { -1 };
    let from = if way > 0 { left - PAST } else { right + PAST };
    let fish = Swim {
        at: Point { x: from * PX + way * gone, y: y * PX },
        facing: Point { x: way * PX, y: 0 },
        beat: (now / 8 % 100) as i32,
        ..Swim::default()
    };
    let mut shape = Canvas::new();
    draw_small(&mut shape, &KINDS[trip as usize / 2 % KINDS.len()], &fish);
    for (x, y) in (left..right).flat_map(|x| (y - 8..=y + 8).map(move |y| (x, y))) {
        if shape.get(x, y) {
            c.put(x, y, false);
        }
    }
}

/// From above: a body with fins, and a tail that beats.
fn draw_small_stand_in(c: &mut Canvas, fish: &Swim) {
    /// How wide it is to each side, from the end of the tail to the nose. All in half pixels.
    const WIDE: [i32; 33] = [
        7, 6, 5, 4, 3, 2, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 6, 7, 8, 8, 5, 5, 5, 5, 5, 4, 4, 4, 3, 3, 2, 1,
    ];
    const TAIL: i32 = -20;
    let len = fish.facing.length().max(1);
    let (ux, uy) = (fish.facing.x * PX / len, fish.facing.y * PX / len);
    let beat = turn_of(fish.beat);
    for (along, wide) in (TAIL..).zip(WIDE) {
        // The nearer the tail, the more it swings.
        let back = (4 - along).max(0);
        let swing = beat * back * back / (24 * 24 * 32);
        for across in -wide..=wide {
            let side = across + swing;
            let x = (fish.at.x + (along * ux - side * uy) / 2).div_euclid(PX);
            let y = (fish.at.y + (along * uy + side * ux) / 2).div_euclid(PX);
            c.set(x, y);
        }
    }
}

/// From the side, facing right.
fn draw_large_stand_in(c: &mut Canvas, cx: i32, cy: i32) {
    // The tail, with a notch in it.
    for i in 0..=16 {
        let (x, tall) = (cx - 18 - i, 3 + i * 3 / 4);
        c.vline(x, cy - tall, 2 * tall + 1);
        let notch = i - 10;
        if notch > 0 {
            c.erase(x, cy - notch, 1, 2 * notch + 1);
        }
        if i > 4 && i % 3 == 0 {
            c.erase(x, cy - tall + 3, 1, 3);
            c.erase(x, cy + tall - 5, 1, 3);
        }
    }
    // Fins on the back and under the belly, swept back.
    for i in 0..=20 {
        c.line(cx + 14 - i, cy - 10, cx + 8 - i, cy - 17 + i / 4);
    }
    for i in 0..=7 {
        c.line(cx + 12 - i, cy + 9, cx + 6 - i, cy + 17 - i / 3);
        c.line(cx - 6 - i, cy + 8, cx - 11 - i, cy + 14 - i / 3);
    }
    c.disc(cx + 6, cy, 28, 13, true);
    // Rows of scales.
    for row in -2..=2_i32 {
        for col in 0..6 {
            let x = cx - 14 + col * 5 + (row & 1) * 2;
            if (-12 + row.abs()..=11).contains(&(x - cx)) {
                c.put(x, cy + row * 4 - 1, false);
                c.put(x + 1, cy + row * 4, false);
                c.put(x, cy + row * 4 + 1, false);
            }
        }
    }
    // The gill, the eye, and the mouth.
    for dy in -9..=9_i32 {
        c.erase(cx + 18 - dy * dy / 14, cy + dy, 1, 1);
    }
    c.disc(cx + 25, cy - 3, 3, 3, false);
    c.disc(cx + 26, cy - 3, 1, 1, true);
    c.erase(cx + 29, cy + 4, 5, 1);
}

/// Ripples on the water. Each one spreads from its middle, drifts right, breaks up, and comes
/// back somewhere else in its own part of the pond, so they never bunch up.
fn draw_waves(c: &mut Canvas, now: u32, fish_x: i32, fish_y: i32) {
    const COLS: i32 = 4;
    const ROWS: i32 = 3;
    const LIFE_MS: u32 = 3600;
    const HALF: i32 = 9;
    /// Open water left around the fish.
    const CLEAR: i32 = 10;
    const CREST: [i32; 6] = [0, -1, -1, 0, 1, 1];
    let (cell_w, cell_h) = (POND_W / COLS, POND_H / ROWS);
    for i in 0..COLS * ROWS {
        let t = now.wrapping_add((i * 7 % 12) as u32 * (LIFE_MS / 12));
        let age = (t % LIFE_MS * 24 / LIFE_MS) as i32;
        let h = (t / LIFE_MS * 12 + i as u32).wrapping_mul(2654435761);
        let cx = i % COLS * cell_w + 8 + ((h >> 16) % (cell_w - 12) as u32) as i32 + age / 4;
        let cy = i / COLS * cell_h + 4 + ((h >> 24) % (cell_h - 7) as u32) as i32;
        let outer = age.min(HALF);
        let inner = (age - 14).max(0);
        for d in -outer..=outer {
            let (x, y) = (cx + d, cy + CREST[((d + HALF) % 6) as usize]);
            let (fx, fy) = (x - fish_x, y - fish_y);
            if d.abs() >= inner && x < POND_W && fx * fx + fy * fy >= CLEAR * CLEAR {
                c.put(x, y, false);
            }
        }
    }
}

/// It turns what is under it light or dark, so it shows on the water and on the bank. When it is on
/// the fish it lights up like a lens, with the fish dark inside it.
fn draw_aim(c: &mut Canvas, cx: i32, cy: i32, fish: Option<&Canvas>) {
    for (dx, dy) in (-AIM_R..=AIM_R).flat_map(|dx| (-AIM_R..=AIM_R).map(move |dy| (dx, dy))) {
        let (x, y, d) = (cx + dx, cy + dy, dx * dx + dy * dy);
        if d > AIM_R * AIM_R {
            continue;
        }
        match fish {
            Some(fish) => c.put(x, y, fish.get(x, y)),
            None if d > (AIM_R - 1) * (AIM_R - 1) => c.invert(x, y, 1, 1),
            None => {}
        }
    }
    let (from, len) = if fish.is_some() { (AIM_R + 1, 3) } else { (AIM_R - 4, 4) };
    let back = 1 - from - len;
    for (x, y, w, h) in [(from, 0, len, 1), (back, 0, len, 1), (0, from, 1, len), (0, back, 1, len)] {
        c.invert(cx + x, cy + y, w, h);
    }
}

/// Slanted blocks that stack up in a frame.
fn draw_gauge(c: &mut Canvas, fill: i32) {
    const LEFT: i32 = POND_W + 2;
    const RIGHT: i32 = WIDTH - 1;
    const BOTTOM: i32 = HEIGHT - 1;
    draw_frame(c, (LEFT, RIGHT), (0, BOTTOM), 2);
    let level = fill * (HEIGHT - 4) / FILL_FULL;
    for up in 0..level {
        for x in LEFT + 2..=RIGHT - 2 {
            if (up + (x - LEFT) / 2) % 6 != 0 {
                c.set(x, BOTTOM - 2 - up);
            }
        }
    }
}

impl Catch {
    /// The fish drops from the top of the screen, and the rest slides in from the sides. `age` is
    /// the time since the bar filled.
    pub fn draw(&self, c: &mut Canvas, age: u32) {
        const FISH_X: i32 = 37;
        const FISH_Y: i32 = 44;
        const LEFT: i32 = 78;
        let left = DROP_MS.saturating_sub(age) as i32;
        // Fast at first, then settling.
        let away = |far: i32| far * left * left / (DROP_MS * DROP_MS) as i32;
        let up = away(HEIGHT);
        match KINDS[self.kind].large {
            Some(p) => c.picture(p, FISH_X - p.width / 2, FISH_Y - p.height / 2 - up),
            None => draw_large_stand_in(c, FISH_X, FISH_Y - up),
        }
        let side = away(WIDTH);
        let mut name = Canvas::new();
        sign::draw(&mut name, &sign::SUCCESS);
        // Over the fish as it falls past.
        for (x, y) in (0..WIDTH - side).flat_map(|x| (0..=sign::BOTTOM).map(move |y| (x, y))) {
            c.put(x, y, name.get(x + side, y));
        }
        let panel = away(WIDTH - LEFT);
        draw_frame(c, (LEFT + panel, WIDTH - 1 + panel), (27, HEIGHT - 1), 5);
        readout(c, WIDTH - 4 + panel, 32, 3, self.weight);
        c.small(WIDTH - 15 + panel, 53, "lb");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hal::{Accel, Knob, Received};
    use crate::games::STEP_MS;

    struct Hands {
        now: u32,
        seed: u32,
        tilt: Point,
        canvas: Canvas,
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
                self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
                *b = (self.seed >> 24) as u8;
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
            Some(Accel { x: -self.tilt.x as i16, y: self.tilt.y as i16, z: 1000, motor: false })
        }
    }

    /// How long someone takes to land the fish, in seconds. They tip the pager toward where they
    /// saw it a while ago.
    fn seconds_to_land(temper: &'static Temper, seed: u32, late_ms: u32) -> f32 {
        let mut hal =
            Hands { now: 0, seed: seed * 7919, tilt: Point::default(), canvas: Canvas::new() };
        let mut pond = Pond::new(temper, &mut hal);
        let mut seen = std::collections::VecDeque::new();
        while hal.now < 120_000 {
            hal.now += STEP_MS;
            let (fish, aim) = (pond.fish.at, pond.aim);
            seen.push_back(Point { x: fish.x - aim.x, y: fish.y - aim.y });
            if seen.len() as u32 > late_ms / STEP_MS {
                seen.pop_front();
            }
            if pond.settle == 0 {
                let off = seen[0];
                let tip = |d: i32| (d * 9 / PX + d.signum() * TILT_DEAD).clamp(-300, 300);
                hal.tilt = Point { x: tip(off.x), y: tip(off.y) };
            }
            if pond.tick(&mut hal).is_some() {
                break;
            }
        }
        hal.now as f32 / 1000.0
    }

    #[test]
    fn a_calm_fish_is_far_easier_than_a_wild_one() {
        const TRIES: usize = 101;
        let usual = |temper| {
            let mut all = [0.0; TRIES];
            for (seed, seconds) in (1..).zip(&mut all) {
                *seconds = seconds_to_land(temper, seed, 300);
            }
            all.sort_by(f32::total_cmp);
            all[TRIES / 2]
        };
        let (calm, wild) = (usual(&CALM), usual(&WILD));
        // The bar alone takes 5.
        assert!((6.0..12.0).contains(&calm), "{calm} s");
        assert!(wild > 2.0 * calm, "{calm} s and {wild} s");
    }
}
