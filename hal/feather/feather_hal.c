#include "feather_hal.h"

#include "feather_board.h"
#include "nmea.h"

#include <string.h>

static uint8_t display[DISPLAY_BUF_LEN];
static uint8_t rng_ctr;
static bool whisper;
static gps_fix_t feather_fix;
static nmea_line_t nmea;
static bool gps_on;
static wall_clock_t feather_clock;

static void display_clear(void *ctx) {
  (void)ctx;
  memset(display, 0, sizeof display);
}

static void display_set_pixel(void *ctx, uint8_t x, uint8_t y, bool on) {
  (void)ctx;
  if (x >= DISPLAY_WIDTH || y >= DISPLAY_HEIGHT) return;
  size_t i = (size_t)(y >> 3) * DISPLAY_WIDTH + x;
  uint8_t bit = (uint8_t)(1u << (y & 7));
  if (on) display[i] |= bit;
  else display[i] &= (uint8_t)~bit;
}

static uint8_t *display_buffer(void *ctx) {
  (void)ctx;
  return display;
}

/* 24 fps. The glass needs time to settle its pixels, so faster updates look muddy. */
#define DISPLAY_FRAME_MS 42u
static uint32_t display_last_ms;
static bool display_dirty;

void feather_display_service(void) {
  if (!display_dirty) return;
  uint32_t now = board_now_ms();
  if ((uint32_t)(now - display_last_ms) < DISPLAY_FRAME_MS) return;
  display_last_ms = now;
  display_dirty = false;
  board_flush(display);
}

static void display_flush(void *ctx) {
  (void)ctx;
  display_dirty = true;
  feather_display_service();
}

static encoder_event_t encoder_poll(void *ctx) {
  (void)ctx;
  return board_encoder_poll();
}

static bool back_poll(void *ctx) {
  (void)ctx;
  return board_back_poll();
}

static void random_fill(void *ctx, uint8_t *buf, size_t len) {
  (void)ctx;
  board_random_fill(buf, len);
}

static void radio_set_whisper(void *ctx, bool on) {
  (void)ctx;
  whisper = on;
}

static void radio_set_continuous(void *ctx, bool on) {
  (void)ctx;
  board_radio_continuous(on);
}

static bool radio_whisper(void *ctx) {
  (void)ctx;
  return whisper;
}

static void radio_send_raw(void *ctx, const uint8_t *bytes, size_t len) {
  (void)ctx;
  if (!bytes || !len) return;
  if (len > RAW_FRAME_MAX) len = RAW_FRAME_MAX;
  board_radio_send(bytes, len, whisper);
}

static bool radio_poll_raw(void *ctx, raw_frame_t *out) {
  (void)ctx;
  return board_radio_poll(out);
}

static size_t nvm_load(void *ctx, uint8_t *out, size_t max) {
  (void)ctx;
  return board_nvm_load(out, max);
}

static bool nvm_save(void *ctx, const uint8_t *bytes, size_t len) {
  (void)ctx;
  return board_nvm_save(bytes, len);
}

static uint32_t now_ms(void *ctx) {
  (void)ctx;
  return board_now_ms();
}

static void clock_fn(void *ctx, wall_clock_t *out) {
  (void)ctx;
  if (!out) return;
  *out = feather_clock;
}

static bool battery_fn(void *ctx, battery_t *out) {
  (void)ctx;
  return board_battery(out);
}

static void vibe(void *ctx, uint16_t ms) {
  (void)ctx;
  board_vibe(ms);
}

static void backlight_fn(void *ctx, bool on) {
  (void)ctx;
  board_backlight(on);
}

static void beep(void *ctx, uint16_t ms) {
  (void)ctx;
  board_beep(ms);
}

static void tone(void *ctx, note_t note, uint16_t ms) {
  (void)ctx;
  board_tone(note, ms);
}

static void glide(void *ctx, note_t from, note_t to, uint16_t slide_ms, uint16_t ms) {
  (void)ctx;
  board_glide(from, to, slide_ms, ms);
}

static bool heading_fn(void *ctx, heading_sample_t *out) {
  (void)ctx;
  return board_heading(out);
}

static bool accel_fn(void *ctx, accel_sample_t *out) {
  (void)ctx;
  return board_accel(out);
}

static void gps_power_fn(void *ctx, bool on) {
  (void)ctx;
  if (on && !gps_on) memset(&feather_fix, 0, sizeof feather_fix);
  gps_on = on;
  board_gps_power(on);
}

static bool gps_fix_fn(void *ctx, gps_fix_t *out) {
  (void)ctx;
  if (!out) return false;
  if (!gps_on) {
    memset(out, 0, sizeof *out);
    return false;
  }
  *out = feather_fix;
  return feather_fix.valid;
}

void feather_gps_push_byte(uint8_t byte) {
  gps_fix_t fix;
  if (nmea_push_byte(&nmea, byte, &fix, &feather_clock)) feather_fix = fix;
}

void feather_hal_init(hal_t *out) {
  memset(display, 0, sizeof display);
  rng_ctr = 0;
  whisper = false;
  memset(&nmea, 0, sizeof nmea);
  memset(&feather_fix, 0, sizeof feather_fix);
  memset(&feather_clock, 0, sizeof feather_clock);
  feather_clock.hh = 255;
  feather_clock.mm = 255;
  gps_on = true;
  board_init();
  out->ctx = NULL;
  out->display_clear = display_clear;
  out->display_set_pixel = display_set_pixel;
  out->display_buffer = display_buffer;
  out->display_flush = display_flush;
  out->encoder_poll = encoder_poll;
  out->back_poll = back_poll;
  out->random_fill = random_fill;
  out->radio_set_whisper = radio_set_whisper;
  out->radio_whisper = radio_whisper;
  out->radio_set_continuous = radio_set_continuous;
  out->radio_send_raw = radio_send_raw;
  out->radio_poll_raw = radio_poll_raw;
  out->nvm_load = nvm_load;
  out->nvm_save = nvm_save;
  out->now_ms = now_ms;
  out->clock = clock_fn;
  out->battery = battery_fn;
  out->vibe = vibe;
  out->beep = beep;
  out->tone = tone;
  out->glide = glide;
  out->gps_fix = gps_fix_fn;
  out->gps_power = gps_power_fn;
  out->heading = heading_fn;
  out->accel = accel_fn;
  out->backlight = backlight_fn;
}

__attribute__((weak)) void board_init(void) {}
__attribute__((weak)) void board_pump(void) {}
__attribute__((weak)) void board_flush(const uint8_t *fb) { (void)fb; }
__attribute__((weak)) encoder_event_t board_encoder_poll(void) { return ENC_NONE; }
__attribute__((weak)) bool board_back_poll(void) { return false; }
__attribute__((weak)) void board_random_fill(uint8_t *buf, size_t len) {
  for (size_t i = 0; i < len; i++) buf[i] = rng_ctr++;
}
__attribute__((weak)) uint32_t board_now_ms(void) { return 0; }
__attribute__((weak)) void board_gps_power(bool on) { (void)on; }
__attribute__((weak)) bool board_heading(heading_sample_t *out) {
  if (out) memset(out, 0, sizeof *out);
  return false;
}
__attribute__((weak)) bool board_accel(accel_sample_t *out) {
  if (out) memset(out, 0, sizeof *out);
  return false;
}
__attribute__((weak)) bool board_radio_poll(raw_frame_t *out) {
  (void)out;
  return false;
}
__attribute__((weak)) void board_radio_send(const uint8_t *bytes, size_t len, bool whisper_on) {
  (void)bytes;
  (void)len;
  (void)whisper_on;
}
__attribute__((weak)) void board_radio_continuous(bool on) { (void)on; }
__attribute__((weak)) size_t board_nvm_load(uint8_t *out, size_t max) {
  (void)out;
  (void)max;
  return 0;
}
__attribute__((weak)) bool board_nvm_save(const uint8_t *bytes, size_t len) {
  (void)bytes;
  return len <= NVM_BYTES;
}
__attribute__((weak)) void board_vibe(uint16_t ms) { (void)ms; }
__attribute__((weak)) void board_beep(uint16_t ms) { (void)ms; }
__attribute__((weak)) void board_tone(note_t note, uint16_t ms) {
  (void)note;
  (void)ms;
}
__attribute__((weak)) void board_glide(note_t from, note_t to, uint16_t slide_ms, uint16_t ms) {
  (void)from;
  (void)to;
  (void)slide_ms;
  (void)ms;
}
__attribute__((weak)) bool board_battery(battery_t *out) {
  if (out) memset(out, 0, sizeof *out);
  return false;
}
__attribute__((weak)) void board_backlight(bool on) { (void)on; }
