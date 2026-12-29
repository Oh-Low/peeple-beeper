#include "pond.h"

#include "display.h"
#include "util.h"

#include <stdio.h>
#include <string.h>

#define STEP_MS 20u
/* A transmit can hold up a tick. Do not play the lost time back. */
#define STEPS_MAX 5

#define POND_W 117
#define POND_H DISPLAY_HEIGHT
#define AIM_R 12
/* How near the shore the middle of the fish or the crosshair can get. */
#define SHORE 6

/* Tipping. Milli-g from level, so 250 is about 14 degrees. */
#define SETTLE_STEPS 16
#define TILT_DEAD 40
#define TILT_PER_PX 4
#define AIM_MAX 80

/* About 5 seconds on the fish to fill, and 10 off it to empty. */
#define FILL_FULL 500
#define FILL_UP 2
#define FILL_DOWN 1

static int32_t root(int64_t n) {
  int64_t x = n, y = (n + 1) / 2;
  while (y < x) {
    x = y;
    y = (x + n / x) / 2;
  }
  return (int32_t)x;
}

static int32_t clamp(int32_t v, int32_t lo, int32_t hi) { return v < lo ? lo : v > hi ? hi : v; }

static int32_t per_step(int32_t px_per_s) { return px_per_s * POND_PX * (int32_t)STEP_MS / 1000; }

static int32_t any_x(const hal_t *hal) { return (int32_t)(SHORE + hal_roll(hal, POND_W - 2 * SHORE)) * POND_PX; }
static int32_t any_y(const hal_t *hal) { return (int32_t)(SHORE + hal_roll(hal, POND_H - 2 * SHORE)) * POND_PX; }

/* --- Movement patterns --- */

/* Swim for a random spot, but often change its mind on the way, sometimes with a dart at
   half again the speed. A short rest at each spot it does reach. */
static void move_skittish(fish_swim_t *swim, const fish_kind_t *kind, const hal_t *hal) {
  int32_t dx = swim->goal_x - swim->x;
  int32_t dy = swim->goal_y - swim->y;
  int32_t far = root((int64_t)dx * dx + (int64_t)dy * dy);
  int32_t want_x = 0, want_y = 0;
  bool turn = false;
  if (swim->dart > 0) swim->dart--;
  if (swim->timer > 0) {
    turn = --swim->timer == 0;
  } else if (far < 4 * POND_PX) {
    swim->timer = (uint16_t)(3 + hal_roll(hal, 15));
  } else {
    int32_t speed = per_step(kind->speed) * (swim->dart > 0 ? 3 : 2) / 2;
    want_x = (int32_t)((int64_t)dx * speed / far);
    want_y = (int32_t)((int64_t)dy * speed / far);
    /* About once a second. */
    turn = hal_roll(hal, 50) == 0;
  }
  if (turn) {
    swim->goal_x = any_x(hal);
    swim->goal_y = any_y(hal);
    if (hal_roll(hal, 3) == 0) swim->dart = (uint16_t)(10 + hal_roll(hal, 10));
  }
  swim->vx += (want_x - swim->vx) / 5;
  swim->vy += (want_y - swim->vy) / 5;
}

/* --- Fish --- */

static const fish_kind_t KINDS[] = {
    {.move = move_skittish, .speed = 28, .weight_min = 5, .weight_max = 20},
};
#define KIND_N (sizeof KINDS / sizeof KINDS[0])

/* --- Play --- */

void pond_start(pond_t *pond, const hal_t *hal) {
  memset(pond, 0, sizeof *pond);
  pond->kind = (uint8_t)hal_roll(hal, KIND_N);
  pond->at = hal->now_ms(hal->ctx);
  pond->settle = SETTLE_STEPS;
  pond->aim_x = POND_W / 2 * POND_PX;
  pond->aim_y = POND_H / 2 * POND_PX;
  pond->fish.x = any_x(hal);
  pond->fish.y = any_y(hal);
  pond->fish.goal_x = any_x(hal);
  pond->fish.goal_y = any_y(hal);
}

/* Right and down are positive. See accel_sample_t for the axes. */
static void read_tilt(pond_t *pond, const hal_t *hal) {
  accel_sample_t s;
  if (!hal->accel || !hal->accel(hal->ctx, &s) || s.motor) return;
  if (!pond->sampled) {
    pond->sampled = true;
    pond->tilt_x = -s.x;
    pond->tilt_y = s.y;
    pond->level_x = pond->tilt_x;
    pond->level_y = pond->tilt_y;
    return;
  }
  pond->tilt_x += (-s.x - pond->tilt_x) / 3;
  pond->tilt_y += (s.y - pond->tilt_y) / 3;
}

static int32_t aim_speed(int32_t tilt) {
  if (tilt > TILT_DEAD) tilt -= TILT_DEAD;
  else if (tilt < -TILT_DEAD) tilt += TILT_DEAD;
  else return 0;
  return per_step(clamp(tilt / TILT_PER_PX, -AIM_MAX, AIM_MAX));
}

static void keep_in(int32_t *x, int32_t *y) {
  *x = clamp(*x, SHORE * POND_PX, (POND_W - 1 - SHORE) * POND_PX);
  *y = clamp(*y, SHORE * POND_PX, (POND_H - 1 - SHORE) * POND_PX);
}

static void step(pond_t *pond, const hal_t *hal) {
  const fish_kind_t *kind = &KINDS[pond->kind];
  if (pond->settle > 0) {
    pond->settle--;
    pond->level_x = pond->tilt_x;
    pond->level_y = pond->tilt_y;
    return;
  }
  pond->aim_x += aim_speed(pond->tilt_x - pond->level_x);
  pond->aim_y += aim_speed(pond->tilt_y - pond->level_y);
  keep_in(&pond->aim_x, &pond->aim_y);

  kind->move(&pond->fish, kind, hal);
  pond->fish.x += pond->fish.vx;
  pond->fish.y += pond->fish.vy;
  keep_in(&pond->fish.x, &pond->fish.y);

  int64_t dx = pond->fish.x - pond->aim_x;
  int64_t dy = pond->fish.y - pond->aim_y;
  int64_t reach = AIM_R * POND_PX;
  pond->on_fish = dx * dx + dy * dy <= reach * reach;
  int32_t fill = pond->fill + (pond->on_fish ? FILL_UP : -FILL_DOWN);
  pond->fill = (uint16_t)clamp(fill, 0, FILL_FULL);
}

bool pond_poll(pond_t *pond, const hal_t *hal) {
  uint32_t now = hal->now_ms(hal->ctx);
  uint32_t steps = elapsed_u32(now, pond->at) / STEP_MS;
  if (steps == 0) return false;
  pond->at += steps * STEP_MS;
  if (steps > STEPS_MAX) steps = STEPS_MAX;
  read_tilt(pond, hal);
  while (steps-- > 0) {
    step(pond, hal);
    if (pond->fill >= FILL_FULL) return true;
  }
  return false;
}

/* The average of four rolls. Near the middle is common, and near either end is rare. */
uint16_t pond_weigh(const pond_t *pond, const hal_t *hal) {
  const fish_kind_t *kind = &KINDS[pond->kind];
  unsigned span = (unsigned)(kind->weight_max - kind->weight_min) * 10u;
  unsigned sum = 0;
  for (int i = 0; i < 4; i++) sum += hal_roll(hal, span + 1);
  return (uint16_t)(kind->weight_min * 10u + (sum + 2) / 4);
}

/* --- Drawing --- */

static void draw_art(uint8_t *buf, const fish_art_t *art, int cx, int cy, bool flip) {
  int x0 = cx - art->w / 2, y0 = cy - art->h / 2;
  for (int y = 0; y < art->h; y++) {
    for (int x = 0; x < art->w; x++) {
      int sx = flip ? art->w - 1 - x : x;
      if (art->bits[(y >> 3) * art->w + sx] & (1u << (y & 7))) display_set_pixel(buf, x0 + x, y0 + y, true);
    }
  }
}

static void disc(uint8_t *buf, int cx, int cy, int rx, int ry, bool on) {
  for (int y = -ry; y <= ry; y++) {
    for (int x = -rx; x <= rx; x++) {
      if (x * x * ry * ry + y * y * rx * rx <= rx * rx * ry * ry) display_set_pixel(buf, cx + x, cy + y, on);
    }
  }
}

/* Stand-in: a body and a tail, pointing the way it swims. */
static void draw_small_stand_in(uint8_t *buf, const fish_swim_t *fish, int x, int y) {
  int32_t len = root((int64_t)fish->vx * fish->vx + (int64_t)fish->vy * fish->vy);
  int ux = len ? (int)(fish->vx * 16 / len) : 16;
  int uy = len ? (int)(fish->vy * 16 / len) : 0;
  for (int i = -3; i <= 3; i++) disc(buf, x + ux * i / 16, y + uy * i / 16, i == 3 ? 1 : 2, i == 3 ? 1 : 2, true);
  for (int i = -3; i <= 3; i++) {
    display_draw_line(buf, x - ux * 4 / 16, y - uy * 4 / 16, x - ux * 7 / 16 - uy * i / 16,
                      y - uy * 7 / 16 + ux * i / 16);
  }
}

static void draw_large_stand_in(uint8_t *buf, int cx, int cy) {
  disc(buf, cx + 5, cy, 25, 13, true);
  for (int i = -11; i <= 11; i++) display_draw_line(buf, cx - 18, cy + i / 4, cx - 34, cy + i);
  disc(buf, cx + 19, cy - 4, 2, 2, false);
}

/* Ripples on the water. Each one spreads from its middle, drifts right, breaks up, and
   comes back somewhere else in its own part of the pond, so they never bunch up. */
#define WAVE_COLS 4
#define WAVE_ROWS 3
#define WAVE_MS 3600u
#define WAVE_HALF 9
/* Open water left around the fish. */
#define WAVE_CLEAR 10

static void draw_waves(uint8_t *buf, uint32_t now, int fish_x, int fish_y) {
  static const int8_t crest[6] = {0, -1, -1, 0, 1, 1};
  const int cell_w = POND_W / WAVE_COLS, cell_h = POND_H / WAVE_ROWS;
  for (int i = 0; i < WAVE_COLS * WAVE_ROWS; i++) {
    uint32_t t = now + (uint32_t)(i * 7 % 12) * (WAVE_MS / 12);
    int age = (int)(t % WAVE_MS * 24 / WAVE_MS);
    uint32_t h = (t / WAVE_MS * 12 + (uint32_t)i) * 2654435761u;
    int cx = i % WAVE_COLS * cell_w + 8 + (int)((h >> 16) % (unsigned)(cell_w - 12)) + age / 4;
    int cy = i / WAVE_COLS * cell_h + 4 + (int)((h >> 24) % (unsigned)(cell_h - 7));
    int outer = age < WAVE_HALF ? age : WAVE_HALF;
    int inner = age > 14 ? age - 14 : 0;
    for (int d = -outer; d <= outer; d++) {
      int x = cx + d, y = cy + crest[(d + WAVE_HALF) % 6];
      int fx = x - fish_x, fy = y - fish_y;
      if ((d < 0 ? -d : d) < inner || x >= POND_W) continue;
      if (fx * fx + fy * fy < WAVE_CLEAR * WAVE_CLEAR) continue;
      display_set_pixel(buf, x, y, true);
    }
  }
}

static void draw_aim(uint8_t *buf, int cx, int cy, bool on_fish) {
  int inner = on_fish ? AIM_R - 2 : AIM_R - 1;
  for (int y = -AIM_R; y <= AIM_R; y++) {
    for (int x = -AIM_R; x <= AIM_R; x++) {
      int d = x * x + y * y;
      if (d <= AIM_R * AIM_R && d > inner * inner) display_set_pixel(buf, cx + x, cy + y, true);
    }
  }
  for (int i = AIM_R - 4; i <= AIM_R + 3; i++) {
    display_set_pixel(buf, cx + i, cy, true);
    display_set_pixel(buf, cx - i, cy, true);
    display_set_pixel(buf, cx, cy + i, true);
    display_set_pixel(buf, cx, cy - i, true);
  }
}

static void frame(uint8_t *buf, int x, int y, int w, int h) {
  display_hline(buf, x, y, w);
  display_hline(buf, x, y + h - 1, w);
  display_draw_line(buf, x, y, x, y + h - 1);
  display_draw_line(buf, x + w - 1, y, x + w - 1, y + h - 1);
}

void pond_draw(const pond_t *pond, uint8_t *buf) {
  const fish_kind_t *kind = &KINDS[pond->kind];
  int x = (int)(pond->fish.x / POND_PX), y = (int)(pond->fish.y / POND_PX);
  draw_waves(buf, pond->at, x, y);
  if (kind->small.bits) draw_art(buf, &kind->small, x, y, pond->fish.vx < 0);
  else draw_small_stand_in(buf, &pond->fish, x, y);
  draw_aim(buf, (int)(pond->aim_x / POND_PX), (int)(pond->aim_y / POND_PX), pond->on_fish);

  /* The crosshair can hang over the shore, but not over the bar. */
  for (int row = 0; row < DISPLAY_HEIGHT; row++) {
    for (int col = POND_W; col < DISPLAY_WIDTH; col++) display_set_pixel(buf, col, row, false);
  }
  frame(buf, 0, 0, POND_W, POND_H);
  frame(buf, POND_W + 2, 0, DISPLAY_WIDTH - POND_W - 2, POND_H);
  int full = POND_H - 4;
  int level = pond->fill * full / FILL_FULL;
  for (int i = 0; i < level; i++) {
    display_hline(buf, POND_W + 4, POND_H - 3 - i, DISPLAY_WIDTH - POND_W - 6);
  }
}

void pond_draw_catch(const pond_t *pond, uint16_t weight, uint32_t age_ms, uint8_t *buf) {
  const fish_kind_t *kind = &KINDS[pond->kind];
  int left = age_ms < POND_DROP_MS ? (int)(POND_DROP_MS - age_ms) : 0;
  /* Fast at first, then settling. */
  int up = (int)((int64_t)DISPLAY_HEIGHT * left * left / ((int64_t)POND_DROP_MS * POND_DROP_MS));
  const char *title = "SUCCESS";
  char line[16];
  display_draw_text(buf, (DISPLAY_WIDTH - display_text_width(title)) / 2, 2 - up, title);
  if (kind->large.bits) draw_art(buf, &kind->large, DISPLAY_WIDTH / 2, 32 - up, false);
  else draw_large_stand_in(buf, DISPLAY_WIDTH / 2, 32 - up);
  snprintf(line, sizeof line, "%u.%u lb", (unsigned)(weight / 10), (unsigned)(weight % 10));
  display_draw_text(buf, (DISPLAY_WIDTH - display_text_width(line)) / 2, 54 - up, line);
}
