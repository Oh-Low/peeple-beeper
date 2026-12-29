//! The fight after a hook: a pond seen from above, a fish, and a crosshair moved by tipping the
//! pager.

use super::{per_step, steps_due, PX};
use crate::canvas::{Canvas, Picture, HEIGHT, WIDTH};
use crate::hal::{roll, Hal};
use crate::util::{isqrt, text};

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

/// One row for each fish. To add one, write how it swims and give it a row.
struct Kind {
    /// Runs every step and sets the fish's speed. The pond moves it and keeps it inside.
    swim: fn(&mut Swim, &Kind, &mut dyn Hal),
    /// Pixels a second.
    speed: i32,
    /// Pounds.
    weight: (u32, u32),
    /// Facing right. `None` draws a stand-in shape.
    small: Option<&'static Picture>,
    large: Option<&'static Picture>,
}

static KINDS: [Kind; 1] =
    [Kind { swim: skittish, speed: 28, weight: (5, 20), small: None, large: None }];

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
}

/// Swims for a random spot, but often changes its mind on the way, sometimes with a dart at half
/// again the speed. Rests a little at each spot it does reach.
fn skittish(fish: &mut Swim, kind: &Kind, hal: &mut dyn Hal) {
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
        let speed = per_step(kind.speed) * if fish.dart > 0 { 3 } else { 2 } / 2;
        want.x = (to.x as i64 * speed as i64 / far as i64) as i32;
        want.y = (to.y as i64 * speed as i64 / far as i64) as i32;
        // About once a second.
        turn = roll(hal, 50) == 0;
    }
    if turn {
        fish.goal = Point::anywhere(hal);
        if roll(hal, 3) == 0 {
            fish.dart = 10 + roll(hal, 10);
        }
    }
    fish.speed.x += (want.x - fish.speed.x) / 5;
    fish.speed.y += (want.y - fish.speed.y) / 5;
}

// --- Play ---

pub struct Pond {
    kind: usize,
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
    pub fn new(hal: &mut dyn Hal) -> Pond {
        let kind = roll(hal, KINDS.len() as u32) as usize;
        let (at, goal) = (Point::anywhere(hal), Point::anywhere(hal));
        Pond {
            kind,
            at: hal.now(),
            settle: SETTLE_STEPS,
            level: Point::default(),
            tilt: None,
            aim: Point { x: POND_W / 2 * PX, y: POND_H / 2 * PX },
            fish: Swim { at, goal, ..Swim::default() },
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

        let kind = &KINDS[self.kind];
        (kind.swim)(&mut self.fish, kind, hal);
        self.fish.at.x += self.fish.speed.x;
        self.fish.at.y += self.fish.speed.y;
        self.fish.at.keep_in();

        let dx = (self.fish.at.x - self.aim.x) as i64;
        let dy = (self.fish.at.y - self.aim.y) as i64;
        let reach = (AIM_R * PX) as i64;
        self.on_fish = dx * dx + dy * dy <= reach * reach;
        let change = if self.on_fish { FILL_UP } else { -FILL_DOWN };
        self.fill = (self.fill + change).clamp(0, FILL_FULL);
    }

    pub fn draw(&self, c: &mut Canvas) {
        let (x, y) = self.fish.at.pixel();
        draw_waves(c, self.at, x, y);
        match KINDS[self.kind].small {
            Some(p) => {
                let flip = self.fish.speed.x < 0;
                c.picture_flipped(p, x - p.width / 2, y - p.height / 2, flip, false)
            }
            None => draw_small_stand_in(c, self.fish.speed, x, y),
        }
        let (ax, ay) = self.aim.pixel();
        draw_aim(c, ax, ay, self.on_fish);

        // The crosshair can hang over the shore, but not over the bar.
        c.erase(POND_W, 0, WIDTH - POND_W, HEIGHT);
        c.frame(0, 0, POND_W, POND_H);
        c.frame(POND_W + 2, 0, WIDTH - POND_W - 2, POND_H);
        let level = self.fill * (POND_H - 4) / FILL_FULL;
        for i in 0..level {
            c.hline(POND_W + 4, POND_H - 3 - i, WIDTH - POND_W - 6);
        }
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

/// A body and a tail, pointing the way it swims.
fn draw_small_stand_in(c: &mut Canvas, speed: Point, x: i32, y: i32) {
    let (ux, uy) = match speed.length() {
        0 => (16, 0),
        len => (speed.x * 16 / len, speed.y * 16 / len),
    };
    for i in -3..=3 {
        let r = if i == 3 { 1 } else { 2 };
        c.disc(x + ux * i / 16, y + uy * i / 16, r, r, true);
    }
    for i in -3..=3 {
        c.line(
            x - ux * 4 / 16,
            y - uy * 4 / 16,
            x - ux * 7 / 16 - uy * i / 16,
            y - uy * 7 / 16 + ux * i / 16,
        );
    }
}

fn draw_large_stand_in(c: &mut Canvas, cx: i32, cy: i32) {
    c.disc(cx + 5, cy, 25, 13, true);
    for i in -11..=11 {
        c.line(cx - 18, cy + i / 4, cx - 34, cy + i);
    }
    c.disc(cx + 19, cy - 4, 2, 2, false);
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
                c.set(x, y);
            }
        }
    }
}

/// Thicker while it is on the fish.
fn draw_aim(c: &mut Canvas, cx: i32, cy: i32, on_fish: bool) {
    let inner = if on_fish { AIM_R - 2 } else { AIM_R - 1 };
    for y in -AIM_R..=AIM_R {
        for x in -AIM_R..=AIM_R {
            let d = x * x + y * y;
            if d <= AIM_R * AIM_R && d > inner * inner {
                c.set(cx + x, cy + y);
            }
        }
    }
    for i in AIM_R - 4..=AIM_R + 3 {
        c.set(cx + i, cy);
        c.set(cx - i, cy);
        c.set(cx, cy + i);
        c.set(cx, cy - i);
    }
}

impl Catch {
    /// The fish drops from the top of the screen. `age` is the time since the bar filled.
    pub fn draw(&self, c: &mut Canvas, age: u32) {
        let left = DROP_MS.saturating_sub(age) as i32;
        // Fast at first, then settling.
        let up = HEIGHT * left * left / (DROP_MS * DROP_MS) as i32;
        c.tall_centered(2 - up, "SUCCESS");
        match KINDS[self.kind].large {
            Some(p) => c.picture(p, WIDTH / 2 - p.width / 2, 32 - p.height / 2 - up),
            None => draw_large_stand_in(c, WIDTH / 2, 32 - up),
        }
        c.tall_centered(54 - up, text!("{}.{} lb", self.weight / 10, self.weight % 10));
    }
}
