#pragma once

#include "hal.h"

#include <stdbool.h>
#include <stdint.h>

typedef enum {
  FARM_OFF = 0,
  FARM_FLY,
  /* Hit something and falling. */
  FARM_FALL,
  /* On the ground, with the score up. */
  FARM_OVER,
} farm_phase_t;

#define FARM_THING_N 16
/* Positions are 1/256 of a pixel. */
#define FARM_PX 256

typedef struct {
  /* 0 is an empty slot. */
  uint8_t kind;
  /* Rows added to the bottom, so buildings and trees vary in height. */
  uint8_t extra;
  int16_t y;
  int32_t x;
} farm_thing_t;

typedef struct {
  farm_phase_t phase;
  uint32_t at;
  uint32_t since;
  int16_t y, goal_y;
  int16_t hook;
  bool hook_down;
  bool carrying;
  uint16_t score;
  /* Until the next thing comes in at the right edge. */
  int32_t gap;
  int32_t travel;
  /* Flown so far. The speed builds up with it. */
  uint32_t steps;
  farm_thing_t things[FARM_THING_N];
  bool ufo_on, ufo_tick;
  uint8_t ufo_shots, ufo_charge;
  /* Steps until it comes back, or until it may fire again. */
  uint16_t ufo_wait;
  int16_t ufo_x, ufo_y;
  bool shot_on;
  int16_t shot_y;
  int32_t shot_x;
} farming_t;

/* The picture on the Games page. The poles, tree, and building in the game are cut from it. */
#define FARM_SCENE_H 29
extern const char *const farm_scene[FARM_SCENE_H];

/* A press does nothing for this long after the plane lands, so a late hook does not skip the score. */
#define FARM_OVER_MS 600u

bool farming_playing(const farming_t *farm);
void farming_start(farming_t *farm, const hal_t *hal);
void farming_stop(farming_t *farm, const hal_t *hal);
/* Leaves the motor alone, for when a notice has just started it. */
void farming_dismiss(farming_t *farm);
void farming_turn(farming_t *farm, int dir);
void farming_press(farming_t *farm, const hal_t *hal);
void farming_poll(farming_t *farm, const hal_t *hal);
void farming_draw(const farming_t *farm, uint8_t *buf);
