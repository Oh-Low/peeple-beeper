#include "farming.h"

#include "display.h"
#include "util.h"

#include <stdio.h>
#include <string.h>

#define STEP_MS 20u
/* A transmit can hold up a tick. Do not play the lost time back. */
#define STEPS_MAX 5

#define GROUND_Y 60
#define PLANE_X 6
#define PLANE_H 17
#define PLANE_LOW (GROUND_Y - PLANE_H - 7)
/* One click of the knob, and how far the plane moves toward it each step. */
#define CLICK_PX 3
#define CLIMB_PX 2
/* Pixels a second. */
#define SPEED 45

#define HOOK_X (PLANE_X + 14)
#define HOOK_MAX 20
#define HOOK_REACH 4

/* Room to climb or dive between one thing and the next. */
#define GAP_MIN 52
#define GAP_SPAN 28
#define CARROT_GAP 14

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
static const char *const CARROT_TOP[] = {"#.#.#", "#.#.#", ".###.", ".###."};
static const char *const CARROT[] = {"#.#.#", ".###.", "#####", "#####", ".###.", ".###.", "..#.."};
static const char *const HOOK[] = {"..#..", "..#.#", "#.#.#", "#...#", ".###."};

static const sprite_t PLANE = {farm_scene, 2, 0, 30, PLANE_H};
static const sprite_t BIRD_FLAP = {BIRD_DOWN, 0, 0, 9, 5};
static const sprite_t CARROT_WHOLE = {CARROT, 0, 0, 5, 7};
static const sprite_t HOOK_END = {HOOK, 0, 0, 5, 5};

enum { THING_NONE, THING_CARROT, THING_BUILDING, THING_POLES, THING_TREE, THING_BALLOON, THING_BIRD, THING_N };

typedef struct {
  sprite_t sprite;
  /* On the ground: rows added below the picture. In the air: the highest row it flies at. */
  uint8_t base;
  /* Up to this many more, at random. */
  uint8_t vary;
  bool air;
} thing_kind_t;

static const thing_kind_t KINDS[THING_N] = {
    [THING_CARROT] = {{CARROT_TOP, 0, 0, 5, 4}, 0, 0, false},
    [THING_BUILDING] = {{farm_scene, 37, 19, 15, 10}, 5, 9, false},
    [THING_POLES] = {{farm_scene, 0, 22, 17, 7}, 11, 6, false},
    [THING_TREE] = {{farm_scene, 21, 21, 7, 8}, 4, 7, false},
    [THING_BALLOON] = {{BALLOON, 0, 0, 9, 12}, 10, 10, true},
    [THING_BIRD] = {{BIRD_UP, 0, 0, 9, 5}, 10, 16, true},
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

static int left(const farm_thing_t *t) { return (int)(t->x / FARM_PX); }

/* --- Play --- */

bool farming_playing(const farming_t *farm) { return farm && farm->phase != FARM_OFF; }

void farming_start(farming_t *farm, const hal_t *hal) {
  memset(farm, 0, sizeof *farm);
  farm->phase = FARM_FLY;
  farm->at = hal->now_ms(hal->ctx);
  farm->y = farm->goal_y = 20;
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

static void add(farming_t *farm, const hal_t *hal, int kind, int x) {
  const thing_kind_t *k = &KINDS[kind];
  for (int i = 0; i < FARM_THING_N; i++) {
    farm_thing_t *t = &farm->things[i];
    if (t->kind != THING_NONE) continue;
    int n = k->base + (int)hal_roll(hal, k->vary + 1u);
    t->kind = (uint8_t)kind;
    t->x = x * FARM_PX;
    t->extra = k->air ? 0 : (uint8_t)n;
    t->y = (int16_t)(k->air ? n : GROUND_Y - k->sprite.h - n);
    return;
  }
}

/* One obstacle at a time, so there is always a way past. Carrots come in the open or under
   something in the air. */
static void spawn(farming_t *farm, const hal_t *hal) {
  static const uint8_t ground[] = {THING_BUILDING, THING_POLES, THING_TREE};
  unsigned pick = hal_roll(hal, 20);
  int wide = 0;
  int carrots = 0;
  if (pick < 7) {
    int kind = ground[hal_roll(hal, sizeof ground)];
    add(farm, hal, kind, DISPLAY_WIDTH);
    wide = KINDS[kind].sprite.w;
  } else {
    if (pick < 13) {
      int kind = hal_roll(hal, 2) ? THING_BALLOON : THING_BIRD;
      add(farm, hal, kind, DISPLAY_WIDTH);
      wide = KINDS[kind].sprite.w;
      carrots = (int)hal_roll(hal, 2);
    } else {
      carrots = 1 + (int)hal_roll(hal, 3);
    }
    for (int i = 0; i < carrots; i++) add(farm, hal, THING_CARROT, DISPLAY_WIDTH + 2 + i * CARROT_GAP);
    if (carrots * CARROT_GAP > wide) wide = carrots * CARROT_GAP;
  }
  farm->gap = (wide + GAP_MIN + (int)hal_roll(hal, GAP_SPAN)) * FARM_PX;
}

static bool hits(const farming_t *farm, const farm_thing_t *t) {
  const sprite_t *s = &KINDS[t->kind].sprite;
  for (int y = 0; y < PLANE.h; y++) {
    for (int x = 0; x < PLANE.w; x++) {
      int tx = PLANE_X + x - left(t), ty = farm->y + y - t->y;
      if (ty < s->h + t->extra && ink(s, tx, ty) && ink(&PLANE, x, y)) return true;
    }
  }
  return false;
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
    farm->y += CLIMB_PX;
    if (farm->y >= GROUND_Y - PLANE_H) {
      farm->y = GROUND_Y - PLANE_H;
      farm->phase = FARM_OVER;
      farm->since = now;
    }
    return;
  }
  const int32_t moved = SPEED * FARM_PX * (int32_t)STEP_MS / 1000;
  farm->travel += moved;
  farm->gap -= moved;
  if (farm->gap <= 0) spawn(farm, hal);

  int away = farm->goal_y - farm->y;
  farm->y = (int16_t)(farm->y + (away > CLIMB_PX ? CLIMB_PX : away < -CLIMB_PX ? -CLIMB_PX : away));
  move_hook(farm);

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
      farm->phase = FARM_FALL;
      farm->hook = 0;
      farm->carrying = false;
      hal->vibe(hal->ctx, 250);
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
  display_draw_text(buf, x + 8, y, n);
}

void farming_draw(const farming_t *farm, uint8_t *buf) {
  char n[8];
  int travel = (int)(farm->travel / FARM_PX);
  display_hline(buf, 0, GROUND_Y, DISPLAY_WIDTH);
  for (int x = 0; x < DISPLAY_WIDTH; x++) {
    if ((x + travel) % 16 < 5) display_set_pixel(buf, x, GROUND_Y + 2, true);
  }

  for (int i = 0; i < FARM_THING_N; i++) {
    const farm_thing_t *t = &farm->things[i];
    if (t->kind == THING_NONE) continue;
    const sprite_t *s = &KINDS[t->kind].sprite;
    if (t->kind == THING_BIRD && travel / 8 % 2) s = &BIRD_FLAP;
    draw_sprite(buf, s, left(t), t->y, t->extra);
  }

  draw_sprite(buf, &PLANE, PLANE_X, farm->y, 0);
  if (farm->hook > 0) {
    int tip = hook_tip(farm);
    int top = tip - HOOK_END.h;
    for (int y = farm->y + PLANE_H; y < top; y++) display_set_pixel(buf, HOOK_X, y, true);
    if (farm->carrying) draw_sprite(buf, &CARROT_WHOLE, HOOK_X - 2, top, 0);
    else draw_sprite(buf, &HOOK_END, HOOK_X - 2, top, 0);
  }

  snprintf(n, sizeof n, "%u", (unsigned)farm->score);
  int w = 8 + display_text_width(n);
  if (farm->phase != FARM_OVER) {
    clear_box(buf, DISPLAY_WIDTH - w - 3, 0, w + 3, 10);
    draw_score(buf, DISPLAY_WIDTH - w - 1, 1, n);
    return;
  }
  int bw = w + 14, bh = 17;
  int bx = (DISPLAY_WIDTH - bw) / 2, by = 18;
  clear_box(buf, bx - 1, by - 1, bw + 2, bh + 2);
  display_invert_rect(buf, bx, by, bw, bh);
  clear_box(buf, bx + 1, by + 1, bw - 2, bh - 2);
  draw_score(buf, bx + 7, by + 5, n);
}
