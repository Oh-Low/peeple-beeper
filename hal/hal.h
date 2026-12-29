#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define DISPLAY_WIDTH 128
#define DISPLAY_HEIGHT 64
#define DISPLAY_PAGES 8
#define DISPLAY_BUF_LEN (DISPLAY_WIDTH * DISPLAY_PAGES)
#define RAW_FRAME_MAX 128
#define NVM_BYTES (100 * 1024)
#define PAGE_FROM_MAX 15
#define PAGE_BODY_MAX 79

typedef enum {
  ENC_NONE = 0,
  ENC_CW,
  ENC_CCW,
  ENC_PRESS,
  ENC_RELEASE,
} encoder_event_t;

/* Lowest pitch first. Firmware names these. The HAL chooses the frequency. */
typedef enum {
  NOTE_F6 = 0,
  NOTE_G6,
  NOTE_A6,
  NOTE_BB6,
  NOTE_B6,
  NOTE_C7,
  NOTE_D7,
  NOTE_EB7,
  NOTE_E7,
  NOTE_F7,
  NOTE_FS7,
  NOTE_G7,
  NOTE_AB7,
  NOTE_A7,
  NOTE_BB7,
  NOTE_B7,
  NOTE_C8,
  NOTE_CS8,
  NOTE_D8,
  NOTE_E8,
  NOTE_FS8,
  NOTE_COUNT
} note_t;

/* from/body are NUL-terminated. Max payload is PAGE_FROM_MAX / PAGE_BODY_MAX. */
typedef struct {
  char from[16];
  char body[80];
  int8_t rssi;
  uint32_t received_ms;
  /* Sender's mascot from the sealed page. BEEPLE_NONE keeps the spider. */
  uint8_t beeple;
} page_t;

typedef struct {
  uint8_t bytes[RAW_FRAME_MAX];
  uint8_t len;
  int8_t rssi;
  uint32_t received_ms;
} raw_frame_t;

/* Signed arcminutes times 10,000. Positive is north and east.
   This is the PA1616S RMC field (ddmm.mmmm / dddmm.mmmm), not decimal degrees. */
typedef struct {
  bool valid;
  int32_t lat_min_e4;
  int32_t lon_min_e4;
} gps_fix_t;

/* LSM303AGR sample. heading_deg is clockwise from north: 0 means the top of
   the device points north. The UI withholds it unless the unit is level and still. */
typedef struct {
  int tilt_deg;
  bool still;
  bool motor;
  int heading_deg;
} heading_sample_t;

/* Accelerometer in milli-g. 1000 on one axis is 1 g. x points at the right edge of the
   screen, y at the top edge, and z out of it, so lying flat reads z 1000, the right edge
   tipped down reads x negative, and the bottom edge tipped down reads y positive. Fishing steers by these signs. motor is set while a vibe
   is running, so a step counter can ignore the motor. */
typedef struct {
  int16_t x;
  int16_t y;
  int16_t z;
  bool motor;
} accel_sample_t;

/* UTC from the latest status-A RMC with a legal time. year is 0 until that
   sentence also carries a legal ddmmyy. The two digits are a year in 2000–2099. */
typedef struct {
  uint8_t hh;
  uint8_t mm;
  uint16_t year;
  uint8_t month;
  uint8_t day;
} wall_clock_t;

/* pct is 0–100. charging is USB power with the cell still below full.
   minutes is the estimate until full, and 0 when charging is false. */
typedef struct {
  uint8_t pct;
  bool charging;
  uint16_t minutes;
} battery_t;

typedef struct hal {
  void *ctx;
  void (*display_clear)(void *ctx);
  void (*display_set_pixel)(void *ctx, uint8_t x, uint8_t y, bool on);
  uint8_t *(*display_buffer)(void *ctx);
  void (*display_flush)(void *ctx);
  encoder_event_t (*encoder_poll)(void *ctx);
  bool (*back_poll)(void *ctx);
  void (*random_fill)(void *ctx, uint8_t *buf, size_t len);
  void (*radio_set_whisper)(void *ctx, bool on);
  bool (*radio_whisper)(void *ctx);
  void (*radio_set_continuous)(void *ctx, bool on);
  void (*radio_send_raw)(void *ctx, const uint8_t *bytes, size_t len);
  bool (*radio_poll_raw)(void *ctx, raw_frame_t *out);
  size_t (*nvm_load)(void *ctx, uint8_t *out, size_t max);
  bool (*nvm_save)(void *ctx, const uint8_t *bytes, size_t len);
  uint32_t (*now_ms)(void *ctx);
  void (*clock)(void *ctx, wall_clock_t *out);
  bool (*battery)(void *ctx, battery_t *out);
  void (*vibe)(void *ctx, uint16_t ms);
  void (*beep)(void *ctx, uint16_t ms);
  void (*tone)(void *ctx, note_t note, uint16_t ms);
  /* Sweep from one note to the next across slide_ms, then hold to for the rest of ms. */
  void (*glide)(void *ctx, note_t from, note_t to, uint16_t slide_ms, uint16_t ms);
  bool (*gps_fix)(void *ctx, gps_fix_t *out);
  void (*gps_power)(void *ctx, bool on);
  bool (*heading)(void *ctx, heading_sample_t *out);
  bool (*accel)(void *ctx, accel_sample_t *out);
  void (*backlight)(void *ctx, bool on);
} hal_t;

/* 0 up to but not including n. */
static inline unsigned hal_roll(const hal_t *hal, unsigned n) {
  uint8_t b[2];
  hal->random_fill(hal->ctx, b, 2);
  return ((unsigned)b[0] | ((unsigned)b[1] << 8)) % n;
}
