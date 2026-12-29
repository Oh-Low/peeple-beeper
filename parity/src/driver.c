/* Lets the comparison drive several C pagers. */

#include "beeper.h"
#include "emu_hal.h"
#include "gps.h"
#include "mesh.h"
#include "seed.h"

#include <string.h>

#define UNITS 4

static struct {
  emu_hal_t ram;
  hal_t hal;
  beeper_t beeper;
  int east, north;
  char name[2];
} U[UNITS];
static mesh_t mesh;
static int count;

void c_start(int n) {
  mesh_clear(&mesh);
  memset(U, 0, sizeof U);
  count = n;
  for (int i = 0; i < n; i++) {
    emu_hal_init(&U[i].ram, &U[i].hal);
    U[i].ram.rng = (uint32_t)(i + 1) * 2654435761u + 1;
    U[i].name[0] = (char)('A' + i);
    beeper_init(&U[i].beeper);
    mesh_add(&mesh, &U[i].ram, &U[i].east, &U[i].north);
  }
  mesh_link(&mesh);
}

void c_introduce(void) {
  emu_unit_t units[UNITS];
  memset(units, 0, sizeof units);
  for (int i = 0; i < count; i++) {
    units[i].beeper = &U[i].beeper;
    units[i].hal = &U[i].hal;
    strcpy(units[i].name, U[i].name);
  }
  seed_emulator_directory(units, count);
}

void c_place(int i, int east, int north, bool sky) {
  U[i].east = east;
  U[i].north = north;
  gps_fix_t fix;
  gps_from_feet(east, north, &fix);
  emu_hal_set_gps(&U[i].ram, sky ? &fix : NULL);
}

void c_hold(int i, int tilt, bool still, int heading) { emu_hal_set_heading(&U[i].ram, tilt, still, heading); }

void c_accel(int i, bool set, int x, int y, int z) {
  emu_hal_set_accel(&U[i].ram, x, y, z);
  U[i].ram.accel_set = set;
}

void c_knob(int i, int event) { emu_hal_push_encoder(&U[i].ram, (encoder_event_t)event); }
void c_back(int i) { emu_hal_push_back(&U[i].ram); }
void c_key(int i, const char *key) { beeper_debug_key(&U[i].beeper, key); }

void c_tick(int i, uint32_t now, int hh, int mm, int year, int month, int day) {
  emu_hal_t *r = &U[i].ram;
  r->now_ms = now;
  r->hh = (uint8_t)hh;
  r->mm = (uint8_t)mm;
  r->year = (uint16_t)year;
  r->month = (uint8_t)month;
  r->day = (uint8_t)day;
  beeper_tick(&U[i].beeper, &U[i].hal);
}

const uint8_t *c_display(int i) { return U[i].ram.display; }
const uint8_t *c_saved(int i, size_t *len) {
  *len = U[i].ram.nvm_len;
  return U[i].ram.nvm;
}
void c_load(int i, const uint8_t *bytes, size_t len) {
  memcpy(U[i].ram.nvm, bytes, len);
  U[i].ram.nvm_len = len;
}

/* Everything else a machine can feel. */
void c_outputs(int i, uint32_t out[8]) {
  const emu_hal_t *r = &U[i].ram;
  bool sounding = r->tone_hz && (int32_t)(r->tone_until - r->now_ms) > 0;
  out[0] = r->rng;
  out[1] = r->whisper;
  out[2] = r->gps_on;
  out[3] = r->backlight_on;
  out[4] = r->vibe_ms != 0 && (int32_t)(r->vibe_until - r->now_ms) > 0;
  out[5] = !sounding ? 0 : r->glide_ms ? r->glide_from_hz : r->tone_hz;
  out[6] = sounding ? r->tone_hz : 0;
  out[7] = (uint32_t)U[i].beeper.screen.mode;
}

/* The fishing phase, and which way the fish is from the crosshair. */
void c_fish(int i, int out[4]) {
  const fishing_t *f = &U[i].beeper.screen.fish;
  out[0] = f->phase;
  out[1] = f->pond.fish.x - f->pond.aim_x;
  out[2] = f->pond.fish.y - f->pond.aim_y;
  out[3] = f->weight;
}
