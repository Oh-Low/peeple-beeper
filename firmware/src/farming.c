#include "farming.h"

#include "display.h"
#include "util.h"

#include <stdio.h>
#include <string.h>

#define STEP_MS 20u
/* A transmit can hold up a tick. Do not play the lost time back. */
#define STEPS_MAX 5

/* The score sits under the ground, so the whole sky is open. */
#define GROUND_Y 54
#define PLANE_X 6
#define PLANE_H 8
#define PLANE_LOW (GROUND_Y - PLANE_H - 6)
/* One click of the knob, and how far the plane moves toward it each step. */
#define CLICK_PX 4
#define CLIMB_PX 3
#define FALL_PX 2
/* Pixels a second. A flight starts at SPEED and takes RAMP_S seconds to reach SPEED_TOP. */
#define SPEED 45
#define SPEED_TOP 90
#define RAMP_S 90

#define HOOK_X (PLANE_X + 7)
#define HOOK_MAX 20
#define HOOK_REACH 4

/* Room to climb or dive between one group and the next. */
#define GAP_MIN 36
#define GAP_SPAN 20
#define CARROT_GAP 14
/* Open sky between two things in one group. The plane is 8 tall and birds bob. */
#define PASS 20

/* The UFO, in steps of STEP_MS. */
#define UFO_FIRST 400
#define UFO_AWAY 450
#define UFO_AWAY_SPAN 350
#define UFO_REST 35
/* It lights up this long before a shot. */
#define UFO_CHARGE 22
#define UFO_X 112
#define UFO_LOW 40
#define SHOT_W 6
#define SHOT_H 2
/* Pixels a second, on top of the plane's speed. */
#define SHOT_SPEED 55

const char *const farm_scene[FARM_SCENE_H] = {
    "..###...............................................",
    "..#.##..........########............................",
    "..#..##.......##........#......#....................",
    "..#...##...#####.........#.....#....................",
    "..#....####....#.........####..#....................",
    "..#.............#.......#....#.#....................",
    "..##.............#######.....####...................",
    "...####.........#.......#....#.#....................",
    "......#########..##...##..###..#....................",
    "..............##############...#....................",
    "...............#........#......#....................",
    "...............#........#...........................",
    ".......######################.......................",
    "......##.....................#......................",
    "......####...................#......................",
    "..........######...........##.......................",
    "................###########.........................",
    "",
    "",
    "............................................#..####.",
    "...........................................#.#.#..#.",
    "........................#.................#...##..#.",
    "#.......#.......#......#.#...............#.....#..#.",
    "##.....###.....##.....#...#.............#.......#.#.",
    "#.#...#.#.#...#.#......#.#.............#.........##.",
    "#..###..#..###..#.....#...#...........#...........#.",
    "#.......#.......#....#.....#.........###############",
    "#.......#.......#.....#...#............#.........#..",
    "#.......#.......#....#.....#...........#.........#..",
};

/* Rectangles of the scene, or stand-ins until there is art. */
typedef struct {
  const char *const *rows;
  uint8_t x, y, w, h;
} sprite_t;

static const char *const BALLOON[] = {
    "..#####..", ".#.....#.", "#.......#", "#.......#", "#.......#", "#.......#", ".#.....#.",
    "..#...#..", "...#.#...", "...###...", "...#.#...", "...###...",
};
static const char *const BIRD_UP[] = {"#.......#", ".#.....#.", "..#...#..", "...###...", "....#...."};
static const char *const BIRD_DOWN[] = {".........", "....#....", "..#####..", ".#.....#.", "#.......#"};
static const char *const PLANE_ROWS[] = {
    "##.............", "#.#...####...#.", "#..###.##.##.#.", ".##..#..#...##.",
    "...########..#.", ".....#..#....#.", "..##########...", "...########....",
};
static const char *const UFO_ROWS[] = {
    "....#####....", "...#.....#...", ".###########.", "#.#..#.#..#.#", ".###########.", "...#.....#...",
};
static const char *const CARROT_TOP[] = {"#.#.#", "#.#.#", ".###.", ".###."};
static const char *const CARROT[] = {"#.#.#", ".###.", "#####", "#####", ".###.", ".###.", "..#.."};
static const char *const HOOK[] = {"..#..", "..#.#", "#.#.#", "#...#", ".###."};

static const sprite_t PLANE = {PLANE_ROWS, 0, 0, 15, PLANE_H};
static const sprite_t UFO = {UFO_ROWS, 0, 0, 13, 6};
static const sprite_t BIRD_FLAP = {BIRD_DOWN, 0, 0, 9, 5};
static const sprite_t CARROT_WHOLE = {CARROT, 0, 0, 5, 7};
static const sprite_t HOOK_END = {HOOK, 0, 0, 5, 5};

enum { THING_NONE, THING_CARROT, THING_BUILDING, THING_POLES, THING_TREE, THING_BALLOON, THING_BIRD, THING_N };

typedef struct {
  sprite_t sprite;
  /* On the ground: rows added below the picture, and up to this many more at random. */
  uint8_t base, vary;
  bool air;
} thing_kind_t;

static const thing_kind_t KINDS[THING_N] = {
    [THING_CARROT] = {{CARROT_TOP, 0, 0, 5, 4}, 0, 0, false},
    [THING_BUILDING] = {{farm_scene, 37, 19, 15, 10}, 5, 9, false},
    [THING_POLES] = {{farm_scene, 0, 22, 17, 7}, 11, 6, false},
    [THING_TREE] = {{farm_scene, 21, 21, 7, 8}, 4, 7, false},
    [THING_BALLOON] = {{BALLOON, 0, 0, 9, 12}, 0, 0, true},
    [THING_BIRD] = {{BIRD_UP, 0, 0, 9, 5}, 0, 0, true},
};

/* Rows past the bottom repeat the last two, which carries on a wall, a pole, or a branch. */
static bool ink(const sprite_t *s, int x, int y) {
  if (x < 0 || y < 0 || x >= s->w) return false;
  if (y >= s->h) y = s->h - 2 + ((y - s->h) & 1);
  const char *row = s->rows[s->y + y];
  return (size_t)(s->x + x) < strlen(row) && row[s->x + x] == '#';
}

static void draw_sprite(uint8_t *buf, const sprite_t *s, int x0, int y0, int extra) {
  for (int y = 0; y < s->h + extra; y++) {
    for (int x = 0; x < s->w; x++) {
      if (ink(s, x, y)) display_set_pixel(buf, x0 + x, y0 + y, true);
    }
  }
}

static int32_t per_step(int32_t px_per_s) { return px_per_s * FARM_PX * (int32_t)STEP_MS / 1000; }

/* How far the ground moves in a step. */
static int32_t pace(const farming_t *farm) {
  const int32_t ramp = RAMP_S * 1000 / (int32_t)STEP_MS;
  int32_t t = farm->steps < (uint32_t)ramp ? (int32_t)farm->steps : ramp;
  return per_step(SPEED) + (per_step(SPEED_TOP) - per_step(SPEED)) * t / ramp;
}

static int left(const farm_thing_t *t) { return (int)(t->x / FARM_PX); }

/* Birds bob as they come. */
static int top(const farm_thing_t *t) {
  static const int8_t bob[16] = {0, 1, 2, 3, 3, 3, 2, 1, 0, -1, -2, -3, -3, -3, -2, -1};
  return t->y + (t->kind == THING_BIRD ? bob[(left(t) >> 2) & 15] : 0);
}

/* --- Play --- */

bool farming_playing(const farming_t *farm) { return farm && farm->phase != FARM_OFF; }

void farming_start(farming_t *farm, const hal_t *hal) {
  memset(farm, 0, sizeof *farm);
  farm->phase = FARM_FLY;
  farm->at = hal->now_ms(hal->ctx);
  farm->y = farm->goal_y = 20;
  farm->ufo_wait = UFO_FIRST;
}

void farming_stop(farming_t *farm, const hal_t *hal) {
  farm->phase = FARM_OFF;
  hal->vibe(hal->ctx, 0);
}

void farming_dismiss(farming_t *farm) { farm->phase = FARM_OFF; }

/* Clockwise is down, as in the lists. */
void farming_turn(farming_t *farm, int dir) {
  if (farm->phase != FARM_FLY) return;
  int y = farm->goal_y + dir * CLICK_PX;
  farm->goal_y = (int16_t)(y < 0 ? 0 : y > PLANE_LOW ? PLANE_LOW : y);
}

void farming_press(farming_t *farm, const hal_t *hal) {
  if (farm->phase == FARM_FLY && farm->hook == 0) farm->hook_down = true;
  if (farm->phase == FARM_OVER && elapsed_u32(hal->now_ms(hal->ctx), farm->since) >= FARM_OVER_MS) {
    farming_start(farm, hal);
  }
}

static int between(const hal_t *hal, int lo, int hi) { return lo + (int)hal_roll(hal, (unsigned)(hi - lo) + 1u); }

/* y is for things in the air. Returns the top row. */
static int add(farming_t *farm, const hal_t *hal, int kind, int x, int y) {
  const thing_kind_t *k = &KINDS[kind];
  for (int i = 0; i < FARM_THING_N; i++) {
    farm_thing_t *t = &farm->things[i];
    if (t->kind != THING_NONE) continue;
    t->kind = (uint8_t)kind;
    t->x = x * FARM_PX;
    t->extra = k->air ? 0 : (uint8_t)between(hal, k->base, k->base + k->vary);
    t->y = (int16_t)(k->air ? y : GROUND_Y - k->sprite.h - t->extra);
    return t->y;
  }
  return GROUND_Y;
}

static int flier(const hal_t *hal) { return hal_roll(hal, 5) < 2 ? THING_BALLOON : THING_BIRD; }

/* One group: something on the ground with a flier over it, two fliers, or carrots with a
   flier over them. PASS keeps a way through each. */
static void spawn(farming_t *farm, const hal_t *hal) {
  static const uint8_t ground[] = {THING_BUILDING, THING_POLES, THING_TREE};
  const int x = DISPLAY_WIDTH;
  unsigned pick = hal_roll(hal, 20);
  int kind = flier(hal);
  int h = KINDS[kind].sprite.h;
  int wide;
  if (pick < 5) {
    int low = ground[hal_roll(hal, sizeof ground)];
    int room = add(farm, hal, low, x, 0) - PASS - h;
    wide = KINDS[low].sprite.w;
    if (room >= 3) add(farm, hal, kind, x + between(hal, 0, 10), between(hal, 3, room));
  } else if (pick < 12) {
    int second = flier(hal);
    int y = between(hal, 3, 9);
    int lowest = GROUND_Y - 4 - KINDS[second].sprite.h;
    int y2 = y + h + PASS;
    add(farm, hal, kind, x, y);
    add(farm, hal, second, x + between(hal, 0, 12), y2 < lowest ? between(hal, y2, lowest) : lowest);
    wide = 21;
  } else {
    int n = between(hal, 1, 3);
    for (int i = 0; i < n; i++) add(farm, hal, THING_CARROT, x + 2 + i * CARROT_GAP, 0);
    wide = n * CARROT_GAP;
    if (hal_roll(hal, 4) > 0) add(farm, hal, kind, x + between(hal, 0, wide - 9), between(hal, 3, PLANE_LOW - 6 - h));
  }
  int gap = between(hal, GAP_MIN, GAP_MIN + GAP_SPAN);
  /* Half as wide again at twice the speed: less time to react, but not half. */
  gap = (int)(gap * (pace(farm) + per_step(SPEED)) / (2 * per_step(SPEED)));
  /* Thinner traffic while there are shots to dodge too. */
  if (farm->ufo_on) gap = gap * 5 / 2;
  farm->gap = (wide + gap) * FARM_PX;
}

static bool hits(const farming_t *farm, const farm_thing_t *t) {
  const sprite_t *s = &KINDS[t->kind].sprite;
  for (int y = 0; y < PLANE.h; y++) {
    for (int x = 0; x < PLANE.w; x++) {
      int tx = PLANE_X + x - left(t), ty = farm->y + y - top(t);
      if (ty < s->h + t->extra && ink(s, tx, ty) && ink(&PLANE, x, y)) return true;
    }
  }
  return false;
}

static bool shot_hits(const farming_t *farm) {
  for (int y = 0; y < SHOT_H; y++) {
    for (int x = 0; x < SHOT_W; x++) {
      int px = (int)(farm->shot_x / FARM_PX) + x - PLANE_X, py = farm->shot_y + y - farm->y;
      if (py < PLANE_H && ink(&PLANE, px, py)) return true;
    }
  }
  return false;
}

/* Hold fire when an obstacle would reach the plane along with the shot. */
static bool clear_shot(const farming_t *farm) {
  int far = 24 + (int)(pace(farm) * 80 / FARM_PX);
  for (int i = 0; i < FARM_THING_N; i++) {
    const farm_thing_t *t = &farm->things[i];
    if (t->kind > THING_CARROT && left(t) < far && left(t) + KINDS[t->kind].sprite.w > 24) return false;
  }
  return true;
}

/* It comes in at the right, follows the plane up and down, fires a few shots, and leaves. */
static void move_ufo(farming_t *farm, const hal_t *hal) {
  if (farm->shot_on) {
    farm->shot_x -= pace(farm) + per_step(SHOT_SPEED);
    if (farm->shot_x <= -SHOT_W * FARM_PX) farm->shot_on = false;
  }
  if (farm->ufo_wait > 0) farm->ufo_wait--;
  if (!farm->ufo_on) {
    if (farm->ufo_wait > 0) return;
    farm->ufo_on = true;
    farm->ufo_x = DISPLAY_WIDTH;
    farm->ufo_y = (int16_t)between(hal, 4, UFO_LOW);
    farm->ufo_shots = (uint8_t)between(hal, 3, 5);
    farm->ufo_wait = UFO_REST;
    return;
  }
  if (farm->ufo_shots == 0) {
    if (farm->ufo_x < DISPLAY_WIDTH) {
      farm->ufo_x++;
    } else {
      farm->ufo_on = false;
      farm->ufo_wait = (uint16_t)between(hal, UFO_AWAY, UFO_AWAY + UFO_AWAY_SPAN);
    }
    return;
  }
  if (farm->ufo_x > UFO_X) farm->ufo_x--;
  if (farm->ufo_charge > 0) {
    if (--farm->ufo_charge > 0) return;
    farm->shot_on = true;
    farm->shot_x = (farm->ufo_x - SHOT_W) * FARM_PX;
    farm->shot_y = (int16_t)(farm->ufo_y + 2);
    farm->ufo_shots--;
    farm->ufo_wait = UFO_REST;
    return;
  }
  /* Half the steps, so it can be outrun. */
  farm->ufo_tick = !farm->ufo_tick;
  int away = farm->y + 1 - farm->ufo_y;
  if (farm->ufo_tick && away != 0) farm->ufo_y += away > 0 ? 1 : -1;
  if (farm->ufo_y > UFO_LOW) farm->ufo_y = UFO_LOW;
  if (farm->ufo_wait == 0 && farm->ufo_x == UFO_X && !farm->shot_on && clear_shot(farm)) {
    farm->ufo_charge = UFO_CHARGE;
  }
}

static void crash(farming_t *farm, const hal_t *hal) {
  farm->phase = FARM_FALL;
  farm->hook = 0;
  farm->carrying = false;
  hal->vibe(hal->ctx, 250);
}

static int hook_tip(const farming_t *farm) { return farm->y + PLANE_H + farm->hook; }

static void move_hook(farming_t *farm) {
  if (farm->hook_down) {
    farm->hook++;
    if (farm->hook >= HOOK_MAX || hook_tip(farm) >= GROUND_Y) farm->hook_down = false;
  } else if (farm->hook > 0) {
    farm->hook--;
    if (farm->hook == 0) farm->carrying = false;
  }
}

static void step(farming_t *farm, const hal_t *hal, uint32_t now) {
  if (farm->phase == FARM_FALL) {
    farm->y += FALL_PX;
    if (farm->y >= GROUND_Y - PLANE_H) {
      farm->y = GROUND_Y - PLANE_H;
      farm->phase = FARM_OVER;
      farm->since = now;
    }
    return;
  }
  const int32_t moved = pace(farm);
  farm->steps++;
  farm->travel += moved;
  farm->gap -= moved;
  if (farm->gap <= 0) spawn(farm, hal);

  int away = farm->goal_y - farm->y;
  farm->y = (int16_t)(farm->y + (away > CLIMB_PX ? CLIMB_PX : away < -CLIMB_PX ? -CLIMB_PX : away));
  move_hook(farm);
  move_ufo(farm, hal);
  if (farm->shot_on && shot_hits(farm)) {
    crash(farm, hal);
    return;
  }

  for (int i = 0; i < FARM_THING_N; i++) {
    farm_thing_t *t = &farm->things[i];
    if (t->kind == THING_NONE) continue;
    t->x -= moved;
    if (left(t) + KINDS[t->kind].sprite.w <= 0) {
      t->kind = THING_NONE;
    } else if (t->kind == THING_CARROT) {
      int off = left(t) + KINDS[THING_CARROT].sprite.w / 2 - HOOK_X;
      if (farm->hook > 0 && hook_tip(farm) >= t->y && off >= -HOOK_REACH && off <= HOOK_REACH) {
        t->kind = THING_NONE;
        farm->carrying = true;
        if (farm->score < UINT16_MAX) farm->score++;
        hal->vibe(hal->ctx, 40);
      }
    } else if (hits(farm, t)) {
      crash(farm, hal);
      return;
    }
  }
}

void farming_poll(farming_t *farm, const hal_t *hal) {
  uint32_t now = hal->now_ms(hal->ctx);
  uint32_t steps = elapsed_u32(now, farm->at) / STEP_MS;
  if (farm->phase == FARM_OFF || steps == 0) return;
  farm->at += steps * STEP_MS;
  if (steps > STEPS_MAX) steps = STEPS_MAX;
  while (steps-- > 0 && farm->phase != FARM_OVER) step(farm, hal, now);
}

/* --- Drawing --- */

static void clear_box(uint8_t *buf, int x, int y, int w, int h) {
  for (int row = 0; row < h; row++) {
    for (int col = 0; col < w; col++) display_set_pixel(buf, x + col, y + row, false);
  }
}

/* A carrot and how many. x is the left edge. */
static void draw_score(uint8_t *buf, int x, int y, const char *n) {
  draw_sprite(buf, &CARROT_WHOLE, x, y, 0);
  display_draw_text_small(buf, x + 8, y, n);
}

void farming_draw(const farming_t *farm, uint8_t *buf) {
  char n[8];
  int travel = (int)(farm->travel / FARM_PX);
  display_hline(buf, 0, GROUND_Y, DISPLAY_WIDTH);
  for (int x = 0; x < DISPLAY_WIDTH; x++) {
    if ((x + travel) % 16 < 5) display_set_pixel(buf, x, GROUND_Y + 4, true);
  }

  for (int i = 0; i < FARM_THING_N; i++) {
    const farm_thing_t *t = &farm->things[i];
    if (t->kind == THING_NONE) continue;
    const sprite_t *s = &KINDS[t->kind].sprite;
    if (t->kind == THING_BIRD && travel / 8 % 2) s = &BIRD_FLAP;
    draw_sprite(buf, s, left(t), top(t), t->extra);
  }

  if (farm->ufo_on) {
    draw_sprite(buf, &UFO, farm->ufo_x, farm->ufo_y, 0);
    /* The warning: a light that grows at the front. */
    int glow = farm->ufo_charge > 0 ? 1 + (UFO_CHARGE - farm->ufo_charge) / 6 : 0;
    for (int i = 0; i < glow; i++) {
      display_draw_line(buf, farm->ufo_x - 2 - i, farm->ufo_y + 3 - i, farm->ufo_x - 2 - i, farm->ufo_y + 2 + i);
    }
  }
  if (farm->shot_on) {
    for (int i = 0; i < SHOT_H; i++) display_hline(buf, (int)(farm->shot_x / FARM_PX), farm->shot_y + i, SHOT_W);
  }

  draw_sprite(buf, &PLANE, PLANE_X, farm->y, 0);
  if (farm->hook > 0) {
    int tip = hook_tip(farm);
    int end = tip - HOOK_END.h;
    for (int y = farm->y + PLANE_H; y < end; y++) display_set_pixel(buf, HOOK_X, y, true);
    if (farm->carrying) draw_sprite(buf, &CARROT_WHOLE, HOOK_X - 2, end, 0);
    else draw_sprite(buf, &HOOK_END, HOOK_X - 2, end, 0);
  }

  snprintf(n, sizeof n, "%u", (unsigned)farm->score);
  int w = 8 + display_text_width_small(n);
  if (farm->phase != FARM_OVER) {
    clear_box(buf, DISPLAY_WIDTH - w - 3, GROUND_Y + 2, w + 3, 7);
    draw_score(buf, DISPLAY_WIDTH - w - 1, GROUND_Y + 2, n);
    return;
  }
  int bw = w + 14, bh = 17;
  int bx = (DISPLAY_WIDTH - bw) / 2, by = 18;
  clear_box(buf, bx - 1, by - 1, bw + 2, bh + 2);
  display_invert_rect(buf, bx, by, bw, bh);
  clear_box(buf, bx + 1, by + 1, bw - 2, bh - 2);
  draw_score(buf, bx + 7, by + 5, n);
}
