#pragma once

#include "hal.h"

#include <stdbool.h>
#include <stdint.h>

/* The fight after a hook: an overhead pond, a fish, and a crosshair moved by tipping the unit.
   Positions are 1/256 of a pixel. */
#define POND_PX 256

typedef struct {
  int32_t x, y;
  int32_t vx, vy;
  /* For the movement pattern. What they mean is up to it. */
  int32_t goal_x, goal_y;
  uint16_t timer, dart;
} fish_swim_t;

typedef struct fish_kind fish_kind_t;

/* Runs every POND_STEP_MS and sets vx and vy. The pond moves the fish and keeps it inside. */
typedef void (*fish_move_fn)(fish_swim_t *swim, const fish_kind_t *kind, const hal_t *hal);

/* Art in the art.h format, facing right. NULL draws a stand-in shape. */
typedef struct {
  const uint8_t *bits;
  uint8_t w, h;
} fish_art_t;

/* One row per fish. */
struct fish_kind {
  fish_move_fn move;
  /* Pixels a second. */
  uint8_t speed;
  uint8_t weight_min, weight_max;
  fish_art_t small;
  fish_art_t large;
};

typedef struct {
  uint8_t kind;
  uint32_t at;
  /* The way the unit is held at the hook counts as level. */
  uint8_t settle;
  bool sampled;
  int32_t level_x, level_y;
  int32_t tilt_x, tilt_y;
  int32_t aim_x, aim_y;
  fish_swim_t fish;
  uint16_t fill;
  bool on_fish;
} pond_t;

void pond_start(pond_t *pond, const hal_t *hal);
/* True once the bar is full. */
bool pond_poll(pond_t *pond, const hal_t *hal);
void pond_draw(const pond_t *pond, uint8_t *buf);
/* Tenths, on a bell curve across the kind's range. */
uint16_t pond_weigh(const pond_t *pond, const hal_t *hal);
/* age_ms is the time since the bar filled. */
void pond_draw_catch(const pond_t *pond, uint16_t weight, uint32_t age_ms, uint8_t *buf);
#define POND_DROP_MS 600u
