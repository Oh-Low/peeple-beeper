//! Fly a plane, dodge things, and pick up carrots with a hook.

use super::{per_step, steps_due, PX, STEP_MS};
use crate::canvas::{width, Canvas, WIDTH};
use crate::hal::{between, roll, Hal};
use crate::sketches;
use crate::util::{elapsed, text};

/// The score sits under the ground, so the whole sky is open.
const GROUND_Y: i32 = 54;
const PLANE_X: i32 = 6;
const PLANE_LOW: i32 = GROUND_Y - PLANE.h - 6;
/// One click of the knob, and how far the plane moves toward it each step.
const CLICK_PX: i32 = 4;
const CLIMB_PX: i32 = 3;
const FALL_PX: i32 = 2;
/// A flight starts at the first speed and takes this many steps to reach the second.
const SPEED: i32 = per_step(45);
const SPEED_TOP: i32 = per_step(90);
const RAMP_STEPS: i32 = 90 * 1000 / STEP_MS as i32;

const HOOK_X: i32 = PLANE_X + 7;
const HOOK_MAX: i32 = 20;
const HOOK_REACH: i32 = 4;

/// Room to climb or dive between one group and the next.
const GAP: (i32, i32) = (36, 56);
const CARROT_GAP: i32 = 14;
/// Open sky between two things in one group. The plane is 8 tall and birds bob.
const PASS: i32 = 20;

// The UFO, in steps.
const UFO_FIRST: i32 = 400;
const UFO_AWAY: (i32, i32) = (450, 800);
const UFO_REST: i32 = 35;
/// It lights up this long before a shot.
const UFO_CHARGE: i32 = 22;
const UFO_X: i32 = 112;
const UFO_LOW: i32 = 40;
const SHOT_W: i32 = 6;
const SHOT_H: i32 = 2;
/// On top of the plane's speed.
const SHOT_SPEED: i32 = per_step(55);

/// A press does nothing for this long after the plane lands, so a late hook does not skip the
/// score.
const OVER_MS: u32 = 600;

// --- Pictures ---

/// Part of a picture typed as text.
struct Sprite {
    rows: &'static [&'static str],
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

const fn whole(rows: &'static [&'static str], w: i32) -> Sprite {
    Sprite { rows, x: 0, y: 0, w, h: rows.len() as i32 }
}

const fn from_farm(x: i32, y: i32, w: i32, h: i32) -> Sprite {
    Sprite { rows: &sketches::FARM, x, y, w, h }
}

const PLANE: Sprite = whole(&sketches::PLANE, 15);
static UFO: Sprite = whole(&sketches::UFO, 13);
static BIRD_DOWN: Sprite = whole(&sketches::BIRD_DOWN, 9);
static CARROT: Sprite = whole(&sketches::CARROT, 5);
static HOOK: Sprite = whole(&sketches::HOOK, 5);

impl Sprite {
    /// Rows past the bottom repeat the last two, which carries on a wall, a pole, or a branch.
    fn ink(&self, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 || x >= self.w {
            return false;
        }
        let y = if y >= self.h { self.h - 2 + ((y - self.h) & 1) } else { y };
        let row = self.rows[(self.y + y) as usize].as_bytes();
        row.get((self.x + x) as usize) == Some(&b'#')
    }

    fn draw(&self, c: &mut Canvas, x0: i32, y0: i32, extra: i32) {
        for y in 0..self.h + extra {
            for x in 0..self.w {
                if self.ink(x, y) {
                    c.set(x0 + x, y0 + y);
                }
            }
        }
    }
}

// --- Things in the way ---

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Carrot,
    Building,
    Poles,
    Tree,
    Balloon,
    Bird,
}

impl Kind {
    fn sprite(self) -> &'static Sprite {
        static CARROT_TOP: Sprite = whole(&sketches::CARROT_TOP, 5);
        static BUILDING: Sprite = from_farm(37, 19, 15, 10);
        static POLES: Sprite = from_farm(0, 22, 17, 7);
        static TREE: Sprite = from_farm(21, 21, 7, 8);
        static BALLOON: Sprite = whole(&sketches::BALLOON, 9);
        static BIRD: Sprite = whole(&sketches::BIRD_UP, 9);
        match self {
            Kind::Carrot => &CARROT_TOP,
            Kind::Building => &BUILDING,
            Kind::Poles => &POLES,
            Kind::Tree => &TREE,
            Kind::Balloon => &BALLOON,
            Kind::Bird => &BIRD,
        }
    }

    /// For things on the ground: the least and most rows added below the picture, so that they
    /// vary in height. `None` for things in the air.
    fn extra(self) -> Option<(i32, i32)> {
        match self {
            Kind::Carrot => Some((0, 0)),
            Kind::Building => Some((5, 14)),
            Kind::Poles => Some((11, 17)),
            Kind::Tree => Some((4, 11)),
            Kind::Balloon | Kind::Bird => None,
        }
    }

    fn any_flier(hal: &mut dyn Hal) -> Kind {
        if roll(hal, 5) < 2 {
            Kind::Balloon
        } else {
            Kind::Bird
        }
    }
}

#[derive(Clone, Copy)]
struct Thing {
    kind: Kind,
    /// In fractions of a pixel. `y` is in whole pixels.
    x: i32,
    y: i32,
    extra: i32,
}

impl Thing {
    fn left(&self) -> i32 {
        self.x / PX
    }

    fn right(&self) -> i32 {
        self.left() + self.kind.sprite().w
    }

    /// Birds bob as they come.
    fn top(&self) -> i32 {
        const BOB: [i32; 16] = [0, 1, 2, 3, 3, 3, 2, 1, 0, -1, -2, -3, -3, -3, -2, -1];
        match self.kind {
            Kind::Bird => self.y + BOB[(self.left() >> 2 & 15) as usize],
            _ => self.y,
        }
    }

    fn touches_plane(&self, plane_y: i32) -> bool {
        let sprite = self.kind.sprite();
        let (dx, dy) = (PLANE_X - self.left(), plane_y - self.top());
        (0..PLANE.h).any(|y| {
            (0..PLANE.w).any(|x| {
                y + dy < sprite.h + self.extra && sprite.ink(x + dx, y + dy) && PLANE.ink(x, y)
            })
        })
    }
}

// --- Play ---

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Off,
    Fly,
    /// Hit something and falling.
    Fall,
    /// On the ground, with the score up.
    Over {
        since: u32,
    },
}

#[derive(Clone, Copy)]
struct Ufo {
    here: bool,
    x: i32,
    y: i32,
    shots: i32,
    charge: i32,
    /// Until it comes back, or until it may fire again.
    wait: i32,
    tick: bool,
}

#[derive(Clone, Copy)]
struct Shot {
    /// In fractions of a pixel. `y` is in whole pixels.
    x: i32,
    y: i32,
}

pub struct Farming {
    phase: Phase,
    at: u32,
    y: i32,
    goal_y: i32,
    hook: i32,
    hook_down: bool,
    carrying: bool,
    score: u16,
    /// Until the next group comes in at the right edge.
    gap: i32,
    travel: i32,
    steps: i32,
    things: [Option<Thing>; 16],
    ufo: Ufo,
    shot: Option<Shot>,
}

impl Farming {
    pub const fn new() -> Self {
        Farming {
            phase: Phase::Off,
            at: 0,
            y: 20,
            goal_y: 20,
            hook: 0,
            hook_down: false,
            carrying: false,
            score: 0,
            gap: 0,
            travel: 0,
            steps: 0,
            things: [None; 16],
            ufo: Ufo { here: false, x: 0, y: 0, shots: 0, charge: 0, wait: UFO_FIRST, tick: false },
            shot: None,
        }
    }

    pub fn playing(&self) -> bool {
        self.phase != Phase::Off
    }

    pub fn flying(&self) -> bool {
        self.phase == Phase::Fly
    }

    /// Hooked in this flight.
    pub fn carrots(&self) -> u16 {
        self.score
    }

    pub fn start(&mut self, now: u32) {
        *self = Farming { phase: Phase::Fly, at: now, ..Farming::new() };
    }

    pub fn stop(&mut self, hal: &mut dyn Hal) {
        self.dismiss();
        hal.vibe(0);
    }

    /// Leaves the motor alone, for when a notice has just started it.
    pub fn dismiss(&mut self) {
        self.phase = Phase::Off;
    }

    /// Clockwise is down, as in the lists.
    pub fn turn(&mut self, dir: i32) {
        if self.flying() {
            self.goal_y = (self.goal_y + dir * CLICK_PX).clamp(0, PLANE_LOW);
        }
    }

    pub fn press(&mut self, now: u32) {
        match self.phase {
            Phase::Fly if self.hook == 0 => self.hook_down = true,
            Phase::Over { since } if elapsed(now, since) >= OVER_MS => self.start(now),
            _ => {}
        }
    }

    pub fn tick(&mut self, hal: &mut dyn Hal) {
        if !self.playing() {
            return;
        }
        let now = hal.now();
        for _ in 0..steps_due(&mut self.at, now) {
            match self.phase {
                Phase::Fly => self.fly(hal),
                Phase::Fall => self.fall(now),
                _ => return,
            }
        }
    }

    /// How far the ground moves in a step.
    fn pace(&self) -> i32 {
        SPEED + (SPEED_TOP - SPEED) * self.steps.min(RAMP_STEPS) / RAMP_STEPS
    }

    fn fall(&mut self, now: u32) {
        self.y += FALL_PX;
        if self.y >= GROUND_Y - PLANE.h {
            self.y = GROUND_Y - PLANE.h;
            self.phase = Phase::Over { since: now };
        }
    }

    fn fly(&mut self, hal: &mut dyn Hal) {
        let moved = self.pace();
        self.steps += 1;
        self.travel = self.travel.wrapping_add(moved);
        self.gap -= moved;
        if self.gap <= 0 {
            self.spawn(hal);
        }
        self.y += (self.goal_y - self.y).clamp(-CLIMB_PX, CLIMB_PX);
        self.move_hook();
        self.move_ufo(hal);
        if self.shot.is_some_and(|s| self.hit_by(s)) {
            self.crash(hal);
            return;
        }
        for i in 0..self.things.len() {
            let Some(thing) = &mut self.things[i] else { continue };
            thing.x -= moved;
            let thing = *thing;
            if thing.right() <= 0 {
                self.things[i] = None;
            } else if thing.kind == Kind::Carrot {
                if self.hooks(&thing) {
                    self.things[i] = None;
                    self.carrying = true;
                    self.score = self.score.saturating_add(1);
                    hal.vibe(40);
                }
            } else if thing.touches_plane(self.y) {
                self.crash(hal);
                return;
            }
        }
    }

    fn crash(&mut self, hal: &mut dyn Hal) {
        self.phase = Phase::Fall;
        self.hook = 0;
        self.carrying = false;
        hal.vibe(250);
    }

    // --- Hook ---

    fn hook_tip(&self) -> i32 {
        self.y + PLANE.h + self.hook
    }

    fn move_hook(&mut self) {
        if self.hook_down {
            self.hook += 1;
            self.hook_down = self.hook < HOOK_MAX && self.hook_tip() < GROUND_Y;
        } else if self.hook > 0 {
            self.hook -= 1;
            self.carrying &= self.hook > 0;
        }
    }

    fn hooks(&self, carrot: &Thing) -> bool {
        let off = carrot.left() + carrot.kind.sprite().w / 2 - HOOK_X;
        self.hook > 0 && self.hook_tip() >= carrot.y && off.abs() <= HOOK_REACH
    }

    // --- What comes next ---

    /// `y` is for things in the air. Returns the top row.
    fn add(&mut self, hal: &mut dyn Hal, kind: Kind, x: i32, y: i32) -> i32 {
        let Some(slot) = self.things.iter_mut().find(|t| t.is_none()) else { return GROUND_Y };
        let extra = kind.extra().map(|(least, most)| between(hal, least, most));
        let y = extra.map_or(y, |extra| GROUND_Y - kind.sprite().h - extra);
        *slot = Some(Thing { kind, x: x * PX, y, extra: extra.unwrap_or(0) });
        y
    }

    /// One group: something on the ground with a flier over it, two fliers, or carrots with a
    /// flier over them. [`PASS`] keeps a way through each.
    fn spawn(&mut self, hal: &mut dyn Hal) {
        let x = WIDTH;
        let pick = roll(hal, 20);
        let flier = Kind::any_flier(hal);
        let h = flier.sprite().h;
        let wide = if pick < 5 {
            let low = [Kind::Building, Kind::Poles, Kind::Tree][roll(hal, 3) as usize];
            let room = self.add(hal, low, x, 0) - PASS - h;
            if room >= 3 {
                let dx = between(hal, 0, 10);
                let y = between(hal, 3, room);
                self.add(hal, flier, x + dx, y);
            }
            low.sprite().w
        } else if pick < 12 {
            let second = Kind::any_flier(hal);
            let y = between(hal, 3, 9);
            let lowest = GROUND_Y - 4 - second.sprite().h;
            let y2 = y + h + PASS;
            self.add(hal, flier, x, y);
            let dx = between(hal, 0, 12);
            let y2 = if y2 < lowest { between(hal, y2, lowest) } else { lowest };
            self.add(hal, second, x + dx, y2);
            21
        } else {
            let n = between(hal, 1, 3);
            for i in 0..n {
                self.add(hal, Kind::Carrot, x + 2 + i * CARROT_GAP, 0);
            }
            let wide = n * CARROT_GAP;
            if roll(hal, 4) > 0 {
                let dx = between(hal, 0, wide - 9);
                let y = between(hal, 3, PLANE_LOW - 6 - h);
                self.add(hal, flier, x + dx, y);
            }
            wide
        };
        // Half as wide again at twice the speed: less time to react, but not half.
        let mut gap = between(hal, GAP.0, GAP.1) * (self.pace() + SPEED) / (2 * SPEED);
        // Thinner traffic while there are shots to dodge too.
        if self.ufo.here {
            gap = gap * 5 / 2;
        }
        self.gap = (wide + gap) * PX;
    }

    // --- UFO ---

    fn hit_by(&self, shot: Shot) -> bool {
        let (dx, dy) = (shot.x / PX - PLANE_X, shot.y - self.y);
        (0..SHOT_H)
            .any(|y| (0..SHOT_W).any(|x| y + dy < PLANE.h && PLANE.ink(x + dx, y + dy)))
    }

    /// Whether nothing else would reach the plane along with a shot fired now.
    fn clear_shot(&self) -> bool {
        let far = 24 + self.pace() * 80 / PX;
        let mut in_the_way = self.things.iter().flatten().filter(|t| t.kind != Kind::Carrot);
        !in_the_way.any(|t| t.left() < far && t.right() > 24)
    }

    /// It comes in at the right, follows the plane up and down, fires a few shots, and leaves.
    fn move_ufo(&mut self, hal: &mut dyn Hal) {
        let pace = self.pace();
        self.shot = self
            .shot
            .map(|s| Shot { x: s.x - pace - SHOT_SPEED, ..s })
            .filter(|s| s.x > -SHOT_W * PX);

        let clear = self.clear_shot();
        let ufo = &mut self.ufo;
        ufo.wait = (ufo.wait - 1).max(0);
        if !ufo.here {
            if ufo.wait == 0 {
                let y = between(hal, 4, UFO_LOW);
                let shots = between(hal, 3, 5);
                *ufo = Ufo { here: true, x: WIDTH, y, shots, wait: UFO_REST, ..*ufo };
            }
            return;
        }
        if ufo.shots == 0 {
            if ufo.x < WIDTH {
                ufo.x += 1;
            } else {
                ufo.here = false;
                ufo.wait = between(hal, UFO_AWAY.0, UFO_AWAY.1);
            }
            return;
        }
        if ufo.x > UFO_X {
            ufo.x -= 1;
        }
        if ufo.charge > 0 {
            ufo.charge -= 1;
            if ufo.charge == 0 {
                self.shot = Some(Shot { x: (ufo.x - SHOT_W) * PX, y: ufo.y + 2 });
                ufo.shots -= 1;
                ufo.wait = UFO_REST;
            }
            return;
        }
        // It moves on half the steps, so it can be outrun.
        ufo.tick = !ufo.tick;
        if ufo.tick {
            ufo.y += (self.y + 1 - ufo.y).signum();
        }
        ufo.y = ufo.y.min(UFO_LOW);
        if ufo.wait == 0 && ufo.x == UFO_X && self.shot.is_none() && clear {
            ufo.charge = UFO_CHARGE;
        }
    }

    // --- Drawing ---

    pub fn draw(&self, c: &mut Canvas) {
        let travel = self.travel / PX;
        c.hline(0, GROUND_Y, WIDTH);
        (0..WIDTH).filter(|x| (x + travel) % 16 < 5).for_each(|x| c.set(x, GROUND_Y + 4));

        for thing in self.things.iter().flatten() {
            let flap = thing.kind == Kind::Bird && travel / 8 % 2 != 0;
            let sprite = if flap { &BIRD_DOWN } else { thing.kind.sprite() };
            sprite.draw(c, thing.left(), thing.top(), thing.extra);
        }
        self.draw_ufo(c);
        self.draw_plane(c);

        let n = text!("{}", self.score);
        let w = 8 + width(n);
        if !matches!(self.phase, Phase::Over { .. }) {
            c.erase(WIDTH - w - 3, GROUND_Y + 2, w + 3, 7);
            draw_score(c, WIDTH - w - 1, GROUND_Y + 2, n.as_bytes());
            return;
        }
        let (bw, bh) = (w + 14, 17);
        let (bx, by) = ((WIDTH - bw) / 2, 18);
        c.erase(bx - 1, by - 1, bw + 2, bh + 2);
        c.frame(bx, by, bw, bh);
        draw_score(c, bx + 7, by + 5, n.as_bytes());
    }

    fn draw_plane(&self, c: &mut Canvas) {
        PLANE.draw(c, PLANE_X, self.y, 0);
        if self.hook > 0 {
            let end = self.hook_tip() - HOOK.h;
            let rope = self.y + PLANE.h;
            c.vline(HOOK_X, rope, end - rope);
            let held = if self.carrying { &CARROT } else { &HOOK };
            held.draw(c, HOOK_X - 2, end, 0);
        }
    }

    fn draw_ufo(&self, c: &mut Canvas) {
        let ufo = &self.ufo;
        if ufo.here {
            UFO.draw(c, ufo.x, ufo.y, 0);
            // The warning: a light that grows at the front.
            let glow = if ufo.charge > 0 { 1 + (UFO_CHARGE - ufo.charge) / 6 } else { 0 };
            for i in 0..glow {
                c.line(ufo.x - 2 - i, ufo.y + 3 - i, ufo.x - 2 - i, ufo.y + 2 + i);
            }
        }
        if let Some(shot) = self.shot {
            (0..SHOT_H).for_each(|i| c.hline(shot.x / PX, shot.y + i, SHOT_W));
        }
    }
}

/// A carrot and how many. `x` is the left edge.
fn draw_score(c: &mut Canvas, x: i32, y: i32, n: &[u8]) {
    CARROT.draw(c, x, y, 0);
    c.small(x + 8, y, n);
}

