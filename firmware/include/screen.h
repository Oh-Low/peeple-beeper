#pragma once

#include "canned.h"
#include "contacts.h"
#include "display.h"
#include "farming.h"
#include "fishing.h"
#include "music.h"
#include "hal.h"
#include "identity.h"
#include "locate.h"
#include "message.h"
#include "pair.h"
#include "steps.h"
#include "textedit.h"

#include <stdbool.h>
#include <stdint.h>

#define PAGE_KEEP_MAX 256
#define CLOCK_NONE 255
#define RSSI_NONE 127
#define SCREEN_SLIDE_MS 200

typedef enum {
  SCREEN_MENU = 0,
  SCREEN_INBOX,
  SCREEN_READ,
  SCREEN_COMPOSE,
  SCREEN_CANNED,
  SCREEN_ALERT,
  SCREEN_PAIR,
  SCREEN_SETTINGS,
  SCREEN_BEEPLE,
  SCREEN_PEEPLE,
  SCREEN_NAMEEDIT,
  SCREEN_BODYEDIT,
  SCREEN_SENDING,
  SCREEN_SENT,
  SCREEN_FAILED,
  SCREEN_OUTBOX,
  SCREEN_OUTREAD,
  SCREEN_LOCATE,
  SCREEN_LOCATING,
  SCREEN_LOCREAD,
  SCREEN_TRACKASK,
  SCREEN_TRACKED,
  SCREEN_SONGNAME,
  SCREEN_SONGLOAD,
  SCREEN_TRACKS,
} screen_mode_t;

typedef enum {
  OUTBOX_SENDING = 0,
  OUTBOX_SENT,
  OUTBOX_FAILED,
} outbox_status_t;

typedef enum {
  LIGHT_OFF = 0,
  LIGHT_30S,
  LIGHT_1M,
  LIGHT_5M,
  LIGHT_ON,
} light_mode_t;

typedef struct {
  char from[PAGE_FROM_MAX + 1];
  char body[PAGE_BODY_MAX + 1];
  int8_t rssi;
  uint32_t received_ms;
  uint8_t received_hh;
  uint8_t received_mm;
  /* Local date. Month 0 is unknown. */
  uint8_t received_month;
  uint8_t received_mday;
  /* For the alert only. Not saved. */
  uint8_t beeple;
} inbox_row_t;

typedef struct {
  uint8_t dest_id[NODE_ID_LEN];
  char to[PAGE_FROM_MAX + 1];
  char body[PAGE_BODY_MAX + 1];
  outbox_status_t status;
  uint8_t sent_hh;
  uint8_t sent_mm;
  uint8_t acked_hh;
  uint8_t acked_mm;
  uint8_t sent_month;
  uint8_t sent_mday;
  /* How strongly the other pager heard it. RSSI_NONE until it answers. */
  int8_t ack_rssi;
  /* All zero on a row saved before ids were kept. */
  uint8_t msg_id[PAGE_MSG_ID_LEN];
} outbox_item_t;

typedef struct {
  identity_store_t *identity;
  contact_book_t *contacts;
  pair_session_t *pair;
  message_session_t *radio;
  locate_radio_t *locate;
  screen_mode_t mode;
  int sel;
  /* First visible settings row. */
  int settings_scroll;
  inbox_row_t inbox[PAGE_KEEP_MAX];
  int inbox_n;
  outbox_item_t outbox[PAGE_KEEP_MAX];
  int outbox_n;
  int reading;
  /* Messages not cleared yet: the newest alert_n inbox rows, shown oldest first. */
  int alert_n;
  /* Cleared since the first of them came up. */
  int alert_done;
  /* A message or tracking notice is over this place, and clearing the last one returns to it. */
  bool held;
  screen_mode_t held_mode;
  int held_sel;
  int held_reading;
  uint32_t flash_start;
  uint32_t flash_ms;
  uint8_t buf[DISPLAY_BUF_LEN];
  uint8_t compose_dest[NODE_ID_LEN];
  bool has_compose_dest;
  text_edit_t edit;
  canned_book_t canned;
  bool vibe_test;
  uint32_t vibe_since;
  bool beep_test;
  /* Saved. On draws the clock and battery above side-menu labels. */
  bool show_clock_bat;
  /* Saved. 0 is GMT. */
  int8_t tz_hours;
  bool tz_edit;
  /* Saved. Inverts the finished frame. */
  bool dark_mode;
  /* Saved. */
  uint8_t light_mode;
  bool light_edit;
  bool light_lit;
  uint32_t light_since;
  /* Saved. Index 0 is Voidfarer. */
  int beeple;
  /* Right 64×64 of a side menu. NULL leaves it blank. */
  const uint8_t *menu_art;
  int menu_art_w;
  int menu_art_h;
  char sent_to[PAGE_FROM_MAX + 1];
  char sent_body[PAGE_BODY_MAX + 1];
  int8_t ack_rssi;
  bool ack_rssi_known;
  char loc_name[PAGE_FROM_MAX + 1];
  bool loc_busy;
  bool loc_holding;
  uint32_t loc_hold_since;
  bool loc_need_refresh;
  bool loc_capture_wait;
  char track_name[PAGE_FROM_MAX + 1];
  uint8_t slide_from[DISPLAY_BUF_LEN];
  uint32_t slide_start;
  screen_mode_t slide_mode;
  int8_t slide_dir;
  int8_t beeple_page;
  int8_t beeple_focus;
  int8_t beeple_slide_dir;
  int8_t beeple_slide_from;
  uint32_t beeple_slide_start;
  /* Live counts. steps_saved is what the store writes, and it trails these. */
  uint32_t steps[BEEPLE_N];
  uint32_t steps_saved[BEEPLE_N];
  uint32_t steps_saved_ms;
  uint32_t steps_last_ms;
  uint32_t steps_hold_ms;
  bool steps_holding;
  bool step_sampled;
  uint32_t step_sample_ms;
  step_det_t step_det;
  uint32_t steps_today[BEEPLE_N];
  uint32_t steps_today_saved[BEEPLE_N];
  /* Local day the today-count belongs to. year 0 means no GPS date yet. */
  uint16_t steps_day_year;
  uint8_t steps_day_month;
  uint8_t steps_day_mday;
  uint16_t steps_day_min;
  int8_t steps_day_tz;
  bool steps_day_known;
  uint16_t steps_day_year_saved;
  uint8_t steps_day_month_saved;
  uint8_t steps_day_mday_saved;
  uint16_t steps_day_min_saved;
  int8_t steps_day_tz_saved;
  bool steps_day_known_saved;
  /* 0 is today, 1 is all time. The row under Stats. */
  int8_t beeple_span;
  int8_t beeple_game;
  fishing_t fish;
  farming_t farm;
  music_t music;
  song_book_t songs;
} screen_t;

void screen_init(screen_t *screen, identity_store_t *identity, contact_book_t *contacts,
                pair_session_t *pair, message_session_t *radio, locate_radio_t *locate);
/* Out of range selects Voidfarer. */
void screen_set_beeple(screen_t *screen, int id);
void screen_poll_locate(screen_t *screen);
void screen_poll_pose(screen_t *screen, const hal_t *hal);
void screen_poll_steps(screen_t *screen, const hal_t *hal);
void screen_poll_fish(screen_t *screen, const hal_t *hal);
void screen_poll_farm(screen_t *screen, const hal_t *hal);
void screen_poll_fish_end(screen_t *screen, const hal_t *hal);
void screen_poll_music(screen_t *screen, const hal_t *hal);
/* Returns true when a tracking prompt or warning just took the screen. */
bool screen_poll_track(screen_t *screen, const hal_t *hal);
void screen_on_page(screen_t *screen, const hal_t *hal, const page_t *page);
void screen_go_menu(screen_t *screen);
/* Opens the Peeple menu on Add. */
void screen_finish_pair(screen_t *screen);
void screen_input(screen_t *screen, const hal_t *hal);
void screen_render(screen_t *screen, const hal_t *hal);
bool screen_handle_text(screen_t *screen, const char *key);
void screen_poll_send(screen_t *screen, const hal_t *hal);
void screen_reset(screen_t *screen);
void screen_light_apply(screen_t *screen, const hal_t *hal);
