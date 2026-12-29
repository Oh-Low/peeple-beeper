#include "beeper.h"
#include "emu_hal.h"
#include "util.h"

#include <stdio.h>
#include <string.h>

static int g_pass, g_fail;

#define CHECK(cond, msg)           \
  do {                             \
    if (!(cond)) {                 \
      printf("not ok  %s\n", msg); \
      g_fail++;                    \
      return;                      \
    }                              \
  } while (0)

static void pass(const char *name) {
  g_pass++;
  printf("ok  %s\n", name);
}

static void fill_page(page_t *page) {
  memset(page, 0, sizeof *page);
  str_copy_max(page->from, sizeof page->from, "Bob", sizeof page->from - 1);
  str_copy_max(page->body, sizeof page->body, "hi", sizeof page->body - 1);
}

static void test_backlight_timer(void) {
  beeper_t b;
  emu_hal_t ram;
  hal_t hal;
  page_t page;
  beeper_init(&b);
  emu_hal_init(&ram, &hal);

  b.screen.light_mode = LIGHT_30S;
  screen_light_apply(&b.screen, &hal);
  CHECK(ram.backlight_on, "30s starts lit");
  ram.now_ms = 29999;
  screen_render(&b.screen, &hal);
  CHECK(ram.backlight_on, "still lit inside 30s");
  ram.now_ms = 30000;
  screen_render(&b.screen, &hal);
  CHECK(!ram.backlight_on, "30s turns the light off");

  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(ram.backlight_on, "a press turns it back on");
  ram.now_ms += 30000;
  screen_render(&b.screen, &hal);
  CHECK(!ram.backlight_on, "the new window also ends");

  fill_page(&page);
  screen_on_page(&b.screen, &hal, &page);
  CHECK(ram.backlight_on, "a page turns it back on");

  b.screen.light_mode = LIGHT_OFF;
  screen_light_apply(&b.screen, &hal);
  CHECK(!ram.backlight_on, "off stays dark");
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(!ram.backlight_on, "a press leaves off dark");

  ram.backlight_on = true;
  b.screen.light_mode = LIGHT_OFF;
  screen_light_apply(&b.screen, &hal);
  CHECK(!ram.backlight_on, "saved off drives a lit lamp down");
  screen_render(&b.screen, &hal);
  CHECK(!ram.backlight_on, "a later frame leaves off dark");

  b.screen.light_mode = LIGHT_ON;
  screen_light_apply(&b.screen, &hal);
  ram.now_ms += 400000;
  screen_render(&b.screen, &hal);
  CHECK(ram.backlight_on, "on stays lit");
  pass("backlight timer");
}

static void grab(screen_t *screen) {
  screen->mode = SCREEN_SETTINGS;
  screen->tz_edit = true;
  screen->light_edit = true;
}

static void test_settings_release(void) {
  beeper_t b;
  emu_hal_t ram;
  hal_t hal;
  page_t page;
  beeper_init(&b);
  emu_hal_init(&ram, &hal);

  grab(&b.screen);
  fill_page(&page);
  screen_on_page(&b.screen, &hal, &page);
  CHECK(!b.screen.tz_edit && !b.screen.light_edit, "a page drops a grabbed value");

  grab(&b.screen);
  b.locate.ask_n = 1;
  b.locate.ask_alert_ready = true;
  screen_poll_track(&b.screen, &hal);
  CHECK(!b.screen.tz_edit && !b.screen.light_edit, "a locate prompt drops a grabbed value");

  grab(&b.screen);
  b.locate.ask_n = 0;
  b.locate.ask_alert_ready = false;
  b.locate.tracked_note = true;
  screen_poll_track(&b.screen, &hal);
  CHECK(!b.screen.tz_edit && !b.screen.light_edit, "a tracked warning drops a grabbed value");

  b.screen.mode = SCREEN_MENU;
  b.screen.sel = 5;
  b.screen.tz_edit = true;
  b.screen.light_edit = true;
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_SETTINGS, "settings opens");
  CHECK(b.screen.sel == 1, "name is selected");
  CHECK(!b.screen.tz_edit && !b.screen.light_edit, "opening settings drops a grabbed value");
  pass("settings release");
}

static void test_beep_test(void) {
  beeper_t b;
  emu_hal_t ram;
  hal_t hal;
  beeper_init(&b);
  emu_hal_init(&ram, &hal);

  b.screen.mode = SCREEN_SETTINGS;
  b.screen.sel = 8;
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.beep_test, "press arms the beep");
  screen_render(&b.screen, &hal);
  CHECK(ram.beep_ms == 65535, "settings plays the tone");
  ram.beep_ms = 0;
  screen_render(&b.screen, &hal);
  CHECK(ram.beep_ms == 65535, "settings keeps the tone armed");

  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  CHECK(!b.screen.beep_test, "back clears the beep");
  CHECK(ram.beep_ms == 0, "back stops the tone");
  pass("beep test");
}

static void test_alert_keeps_chirp(void) {
  beeper_t b;
  emu_hal_t ram;
  hal_t hal;
  page_t page;
  beeper_init(&b);
  emu_hal_init(&ram, &hal);

  b.screen.mode = SCREEN_SETTINGS;
  b.screen.vibe_test = true;
  b.screen.beep_test = true;
  fill_page(&page);
  screen_on_page(&b.screen, &hal, &page);
  screen_render(&b.screen, &hal);
  CHECK(!b.screen.vibe_test && !b.screen.beep_test, "a page drops both tests");
  CHECK(ram.vibe_ms == 250 && ram.beep_ms == 80, "a page keeps its chirp");

  screen_go_menu(&b.screen);
  b.screen.mode = SCREEN_SETTINGS;
  b.screen.vibe_test = true;
  b.screen.beep_test = true;
  ram.vibe_ms = 0;
  ram.beep_ms = 0;
  b.locate.ask_n = 1;
  b.locate.ask_alert_ready = true;
  screen_poll_track(&b.screen, &hal);
  screen_render(&b.screen, &hal);
  CHECK(!b.screen.vibe_test && !b.screen.beep_test, "a locate prompt drops both tests");
  CHECK(ram.vibe_ms == 250 && ram.beep_ms == 80, "a locate prompt keeps its chirp");

  screen_go_menu(&b.screen);
  b.screen.mode = SCREEN_SETTINGS;
  b.screen.vibe_test = true;
  b.screen.beep_test = true;
  ram.vibe_ms = 250;
  ram.beep_ms = 250;
  b.message.status = MESSAGE_DELIVERED;
  b.message.ack_rssi = -42;
  b.message.ack_rssi_ok = true;
  screen_poll_send(&b.screen, &hal);
  screen_render(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_SENT, "a delivery leaves settings");
  CHECK(b.screen.ack_rssi_known && b.screen.ack_rssi == -42, "success shows the heard strength");
  CHECK(!b.screen.vibe_test && !b.screen.beep_test, "a delivery drops both tests");
  CHECK(ram.vibe_ms == 0 && ram.beep_ms == 0, "a delivery stops the tests");
  pass("alert keeps chirp");
}

static void test_vibe_pulse(void) {
  beeper_t b;
  emu_hal_t ram;
  hal_t hal;
  beeper_init(&b);
  emu_hal_init(&ram, &hal);

  b.screen.mode = SCREEN_SETTINGS;
  b.screen.sel = 7;
  ram.now_ms = 1000;
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  screen_render(&b.screen, &hal);
  CHECK(b.screen.vibe_test, "press arms the vibe");
  CHECK(ram.vibe_ms == 250, "the pulse starts on");

  ram.now_ms = 1249;
  screen_render(&b.screen, &hal);
  CHECK(ram.vibe_ms == 1, "still on at the end of the quarter");

  ram.now_ms = 1250;
  screen_render(&b.screen, &hal);
  CHECK(ram.vibe_ms == 0, "off for the next quarter");

  ram.now_ms = 1500;
  screen_render(&b.screen, &hal);
  CHECK(ram.vibe_ms == 250, "on again after a half second");
  pass("vibe pulse");
}

static bool cols_eq(const uint8_t *a, int ax, const uint8_t *b, int bx, int n) {
  for (int x = 0; x < n; x++) {
    for (int page = 0; page < DISPLAY_PAGES; page++) {
      if (a[page * DISPLAY_WIDTH + ax + x] != b[page * DISPLAY_WIDTH + bx + x]) return false;
    }
  }
  return true;
}

static void test_slide(void) {
  beeper_t b;
  emu_hal_t ram;
  hal_t hal;
  uint8_t menu[DISPLAY_BUF_LEN];
  uint8_t settings[DISPLAY_BUF_LEN];
  uint8_t mid[DISPLAY_BUF_LEN];
  uint8_t settled[DISPLAY_BUF_LEN];
  beeper_init(&b);
  emu_hal_init(&ram, &hal);

  ram.now_ms = 1000;
  screen_render(&b.screen, &hal);
  memcpy(menu, ram.display, DISPLAY_BUF_LEN);

  b.screen.sel = 5;
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_SETTINGS, "press opens settings");
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_SETTINGS && b.screen.sel == 1, "a press during the slide is dropped");

  screen_render(&b.screen, &hal);
  CHECK(memcmp(ram.display, menu, DISPLAY_BUF_LEN) == 0, "a slide starts on the old page");

  ram.now_ms = 1000 + SCREEN_SLIDE_MS / 2;
  screen_render(&b.screen, &hal);
  memcpy(mid, ram.display, DISPLAY_BUF_LEN);
  ram.now_ms = 1000 + SCREEN_SLIDE_MS;
  screen_render(&b.screen, &hal);
  memcpy(settings, ram.display, DISPLAY_BUF_LEN);
  CHECK(memcmp(settings, menu, DISPLAY_BUF_LEN) != 0, "settings is a different page");
  CHECK(cols_eq(mid, 0, menu, DISPLAY_WIDTH / 2, DISPLAY_WIDTH / 2), "the old page leaves to the left");
  CHECK(cols_eq(mid, DISPLAY_WIDTH / 2, settings, 0, DISPLAY_WIDTH / 2), "the new page comes in from the right");

  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_MENU, "back returns to the menu");
  screen_render(&b.screen, &hal);
  CHECK(memcmp(ram.display, settings, DISPLAY_BUF_LEN) == 0, "back starts on settings");
  ram.now_ms = 1000 + SCREEN_SLIDE_MS + SCREEN_SLIDE_MS / 2;
  screen_render(&b.screen, &hal);
  memcpy(mid, ram.display, DISPLAY_BUF_LEN);
  ram.now_ms = 1000 + SCREEN_SLIDE_MS + SCREEN_SLIDE_MS;
  screen_render(&b.screen, &hal);
  memcpy(settled, ram.display, DISPLAY_BUF_LEN);
  CHECK(cols_eq(mid, 0, settled, DISPLAY_WIDTH / 2, DISPLAY_WIDTH / 2), "back brings the menu in from the left");
  CHECK(cols_eq(mid, DISPLAY_WIDTH / 2, settings, 0, DISPLAY_WIDTH / 2), "back takes settings off to the right");

  ram.now_ms = 5000;
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  {
    page_t page;
    fill_page(&page);
    screen_on_page(&b.screen, &hal, &page);
  }
  screen_render(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_ALERT, "a page takes the screen");
  CHECK(b.screen.slide_dir == 0, "an alert cancels the slide");
  memcpy(settled, ram.display, DISPLAY_BUF_LEN);
  CHECK(memcmp(settled, menu, DISPLAY_BUF_LEN) != 0, "an alert is not the page it interrupted");
  screen_render(&b.screen, &hal);
  CHECK(memcmp(ram.display, settled, DISPLAY_BUF_LEN) == 0, "an alert does not slide");

  b.screen.mode = SCREEN_MENU;
  b.screen.sel = 0;
  b.screen.dark_mode = true;
  ram.now_ms = 8000;
  screen_render(&b.screen, &hal);
  memcpy(menu, ram.display, DISPLAY_BUF_LEN);
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  ram.now_ms = 8000 + SCREEN_SLIDE_MS / 2;
  screen_render(&b.screen, &hal);
  memcpy(mid, ram.display, DISPLAY_BUF_LEN);
  ram.now_ms = 8000 + SCREEN_SLIDE_MS;
  screen_render(&b.screen, &hal);
  memcpy(settled, ram.display, DISPLAY_BUF_LEN);
  CHECK(cols_eq(mid, 0, menu, DISPLAY_WIDTH / 2, DISPLAY_WIDTH / 2), "a dark slide keeps the old half");
  CHECK(cols_eq(mid, DISPLAY_WIDTH / 2, settled, 0, DISPLAY_WIDTH / 2), "a dark slide keeps the new half");

  b.screen.mode = SCREEN_MENU;
  b.screen.sel = 5;
  b.screen.dark_mode = false;
  b.screen.slide_dir = 0;
  ram.now_ms = 9000;
  screen_render(&b.screen, &hal);
  emu_hal_push_encoder(&ram, ENC_PRESS);
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_SETTINGS, "the first press opens settings");
  ram.now_ms = 9000 + SCREEN_SLIDE_MS;
  screen_render(&b.screen, &hal);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_SETTINGS, "a second press in the same turn is not left queued");

  b.screen.mode = SCREEN_PAIR;
  b.screen.slide_dir = 1;
  b.screen.slide_mode = SCREEN_PAIR;
  b.screen.slide_start = ram.now_ms;
  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_PEEPLE, "back during a slide aborts pairing");

  b.screen.mode = SCREEN_LOCATING;
  b.screen.slide_dir = 1;
  b.screen.slide_mode = SCREEN_LOCATING;
  b.screen.slide_start = ram.now_ms;
  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_LOCATE, "back during a slide aborts a locate");
  pass("slide");
}

static void test_stay_press(void) {
  beeper_t b;
  emu_hal_t ram;
  hal_t hal;
  contact_t ada, bea;
  beeper_init(&b);
  emu_hal_init(&ram, &hal);
  memset(&ada, 0, sizeof ada);
  memset(&bea, 0, sizeof bea);
  ada.node_id[0] = 1;
  bea.node_id[0] = 2;
  str_copy_max(ada.name, sizeof ada.name, "Ada", PAGE_FROM_MAX);
  str_copy_max(bea.name, sizeof bea.name, "Bea", PAGE_FROM_MAX);
  contacts_upsert(&b.contacts, &ada);
  contacts_upsert(&b.contacts, &bea);

  b.screen.mode = SCREEN_COMPOSE;
  b.screen.sel = 0;
  ram.now_ms = 1000;
  emu_hal_push_encoder(&ram, ENC_PRESS);
  emu_hal_push_encoder(&ram, ENC_CW);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_CANNED && b.screen.sel == 0 && b.screen.slide_dir == 0,
        "a contact press opens canned without sliding or turning");

  emu_hal_push_back(&ram);
  emu_hal_push_encoder(&ram, ENC_CW);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_COMPOSE && b.screen.slide_dir == 0 && b.screen.sel == 0,
        "back from canned does not slide or turn");

  b.screen.mode = SCREEN_BEEPLE;
  b.screen.beeple_page = 0;
  b.screen.beeple_focus = 0;
  b.screen.beeple_slide_dir = 0;
  screen_set_beeple(&b.screen, 0);
  emu_hal_push_encoder(&ram, ENC_PRESS);
  emu_hal_push_encoder(&ram, ENC_CW);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.beeple_focus == 1 && b.screen.beeple == 0,
        "a beeple press does not also change the mascot");
  pass("stay press");
}

static bool pixel(const uint8_t *buf, int x, int y) {
  return display_get_pixel(buf, x, y);
}

static void test_beeple_windows(void) {
  beeper_t b;
  emu_hal_t ram;
  hal_t hal;
  uint8_t spooder[DISPLAY_BUF_LEN];
  uint8_t teef[DISPLAY_BUF_LEN];
  beeper_init(&b);
  emu_hal_init(&ram, &hal);
  ram.now_ms = 1000;

  b.screen.mode = SCREEN_BEEPLE;
  b.screen.beeple_page = 0;
  b.screen.beeple_focus = 1;
  screen_set_beeple(&b.screen, 10);
  screen_render(&b.screen, &hal);
  memcpy(spooder, ram.display, DISPLAY_BUF_LEN);

  screen_set_beeple(&b.screen, 11);
  screen_render(&b.screen, &hal);
  memcpy(teef, ram.display, DISPLAY_BUF_LEN);

  bool art_differs = false;
  for (int y = 16; y < DISPLAY_HEIGHT && !art_differs; y++) {
    for (int x = 64; x < DISPLAY_WIDTH; x++) {
      if (pixel(spooder, x, y) != pixel(teef, x, y)) art_differs = true;
    }
  }
  CHECK(art_differs, "spooder and teef are different pictures");

  screen_set_beeple(&b.screen, 10);
  emu_hal_push_encoder(&ram, ENC_CW);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.beeple == 11 && b.screen.beeple_slide_from == 10 && b.screen.beeple_slide_dir == 1,
        "a name turn slides from the previous beeple");

  ram.now_ms = 1000 + SCREEN_SLIDE_MS / 2;
  screen_render(&b.screen, &hal);
  const int half = 64;
  const int shift = half / 2;
  bool art_ok = true;
  bool flavor_ok = true;
  bool name_ok = true;
  for (int y = 16; y < DISPLAY_HEIGHT; y++) {
    for (int x = 0; x < half; x++) {
      int sx = x < half - shift ? 64 + x + shift : 64 + x - (half - shift);
      const uint8_t *src = x < half - shift ? spooder : teef;
      if (pixel(ram.display, 64 + x, y) != pixel(src, sx, y)) art_ok = false;
    }
  }
  for (int y = 32; y < DISPLAY_HEIGHT; y++) {
    for (int x = 0; x < half; x++) {
      int sx = x < half - shift ? x + shift : x - (half - shift);
      if (pixel(ram.display, x, y) != pixel(teef, sx, y)) flavor_ok = false;
    }
  }
  for (int y = 22; y < 29; y++) {
    for (int x = 0; x < half; x++) {
      if (pixel(ram.display, x, y) != pixel(teef, x, y)) name_ok = false;
    }
  }
  CHECK(art_ok, "the mascot slides in the right 64");
  CHECK(flavor_ok, "the flavor slides in the left 64");
  CHECK(name_ok, "the name stays with the beeple just chosen");
  pass("beeple windows");
}


static char g_px[64];

static bool left_row(const uint8_t *buf, int y, const char *row) {
  for (int x = 0; x < 64; x++) {
    if (pixel(buf, x, y) != (row[x] == '#')) {
      snprintf(g_px, sizeof g_px, "scene pixel %d,%d", x, y);
      return false;
    }
  }
  return true;
}

static bool left_rows(const uint8_t *buf, int y0, const char *const *rows, int n) {
  for (int i = 0; i < n; i++) {
    if (!left_row(buf, y0 + i, rows[i])) return false;
  }
  return true;
}

static void test_beeple_games(void) {
  beeper_t b;
  emu_hal_t ram;
  hal_t hal;
  uint8_t mascot[DISPLAY_BUF_LEN];
  beeper_init(&b);
  emu_hal_init(&ram, &hal);
  ram.now_ms = 1000;

  b.screen.mode = SCREEN_BEEPLE;
  b.screen.beeple_page = 0;
  b.screen.beeple_focus = 0;
  b.screen.beeple_game = 0;
  screen_set_beeple(&b.screen, 0);

  emu_hal_push_encoder(&ram, ENC_CW);
  screen_input(&b.screen, &hal);
  ram.now_ms += SCREEN_SLIDE_MS;
  emu_hal_push_encoder(&ram, ENC_CW);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.beeple_page == 2 && b.screen.beeple_focus == 0 && b.screen.beeple_game == 0,
        "two turns from Select land on Games");

  ram.now_ms += SCREEN_SLIDE_MS;
  screen_render(&b.screen, &hal);
  static const char *fishing[] = {
      "..........................#.........#...........................",
      ".....................####.......#...............................",
      ".....................#....#..##.##..#.##...##...................",
      ".....................###..#.##..#.#.#.#.#.#.#...................",
      ".....................#....#...#.#.#.#.#.#.#.#...................",
      ".....................#....#.##..#.#.#.#.#..##...................",
      "..........................................##....................",
      "................................................................",
      "................................................................",
      "................................................................",
      "................................................................",
      "................................................................",
      "........................................#.......................",
      "........................................#.......................",
      "........................................#.......................",
      "........................................#.......................",
      "........................................#.......................",
      "........................................#.......................",
      "........................................#.......................",
      "........................................#.......................",
      ".......................................###......................",
      "......................................#.#.#.....................",
      ".......................................###......................",
      "........................................#.......................",
      "......................##########........#.......................",
      ".............##.....######.....#........#.......................",
      "............#..######..........###...#..#.......................",
      "............#....##.....###....#.#....##........................",
      "...........#..#.##.....#####..#..#..............................",
      "..........#....##.....####..#....#..............................",
      "..........#..#.#......####..#....#..............................",
      "..........#...##......#######...##..............................",
      "..........#..###.......#####....#...............................",
      "..........#...#.........###.....#...............................",
      ".........#..###.......#........##...............................",
      ".........#...#........##......##................................",
      ".........#..##..........#.....#.................................",
      "..........#..#...........#...##.................................",
      "..........#.##............####..................................",
      "..........####....####......#...................................",
      "...........###...#....#.....#...................................",
      "............#...#.....#....#....................................",
      "............#...#.....#....#....................................",
  };
  CHECK(left_rows(ram.display, 21, fishing, 43), g_px);

  memcpy(mascot, ram.display, DISPLAY_BUF_LEN);
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.beeple_focus == 1 && b.screen.beeple_game == 0, "a Games press highlights Fishing");

  emu_hal_push_encoder(&ram, ENC_CW);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.beeple_game == 1 && b.screen.beeple_slide_from == 0 && b.screen.beeple_slide_dir == 1,
        "a game turn slides from Fishing");
  ram.now_ms += SCREEN_SLIDE_MS / 2;
  screen_render(&b.screen, &hal);
  bool mascot_ok = true;
  for (int y = 0; y < DISPLAY_HEIGHT && mascot_ok; y++) {
    for (int x = 64; x < DISPLAY_WIDTH; x++) {
      if (pixel(ram.display, x, y) != pixel(mascot, x, y)) mascot_ok = false;
    }
  }
  CHECK(mascot_ok, "the mascot stays while the game scene slides");

  ram.now_ms += SCREEN_SLIDE_MS;
  screen_render(&b.screen, &hal);
  static const char *farming[] = {
      ".....................................#..........................",
      "...................####.........................................",
      "...................#.....##.##.####..#.##...##..................",
      "...................###..#.#.#..#.#.#.#.#.#.#.#..................",
      "...................#....#.#.#..#.#.#.#.#.#.#.#..................",
      "...................#.....##.#..#.#.#.#.#.#..##..................",
      "...........................................##...................",
      "................................................................",
      "................................................................",
      "................................................................",
      "................................................................",
      "................................................................",
      "................................................................",
      "................................................................",
      "....###.........................................................",
      "....#.##..........########......................................",
      "....#..##.......##........#......#..............................",
      "....#...##...#####.........#.....#..............................",
      "....#....####....#.........####..#..............................",
      "....#.............#.......#....#.#..............................",
      "....##.............#######.....####.............................",
      ".....####.........#.......#....#.#..............................",
      "........#########..##...##..###..#..............................",
      "................##############...#..............................",
      ".................#........#......#..............................",
      ".................#........#.....................................",
      ".........######################.................................",
      "........##.....................#................................",
      "........####...................#................................",
      "............######...........##.................................",
      "..................###########...................................",
      "................................................................",
      "................................................................",
      "..............................................#..####...........",
      ".............................................#.#.#..#...........",
      "..........................#.................#...##..#...........",
      "..#.......#.......#......#.#...............#.....#..#...........",
      "..##.....###.....##.....#...#.............#.......#.#...........",
      "..#.#...#.#.#...#.#......#.#.............#.........##...........",
      "..#..###..#..###..#.....#...#...........#...........#...........",
      "..#.......#.......#....#.....#.........###############..........",
      "..#.......#.......#.....#...#............#.........#............",
      "..#.......#.......#....#.....#...........#.........#............",
  };
  CHECK(left_rows(ram.display, 33, farming + 12, 31), g_px);

  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.beeple_focus == 0 && b.screen.beeple_slide_dir == 0 && b.screen.beeple_game == 1 &&
            b.screen.beeple_page == 2,
        "back returns to the Games title and keeps Farming");
  screen_render(&b.screen, &hal);
  CHECK(left_rows(ram.display, 21, farming, 43), g_px);

  emu_hal_push_encoder(&ram, ENC_CW);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.beeple_page == 0 && b.screen.beeple_game == 1, "Games wraps to Select and keeps the scene");
  pass("beeple games");
}

static void pond_run(pond_t *pond, emu_hal_t *ram, const hal_t *hal, int ms) {
  for (int t = 0; t < ms; t += 20) {
    ram->now_ms += 20;
    pond_poll(pond, hal);
  }
}

static void test_pond(void) {
  emu_hal_t ram;
  hal_t hal;
  pond_t pond;
  beeper_t b;
  int32_t x, y;
  int middle = 0, ends = 0;
  emu_hal_init(&ram, &hal);
  ram.now_ms = 10000;

  /* Held at a slant from the start: that is level. */
  emu_hal_set_accel(&ram, 100, 400, 900);
  pond_start(&pond, &hal);
  x = pond.aim_x;
  y = pond.aim_y;
  pond_run(&pond, &ram, &hal, 1000);
  CHECK(pond.aim_x == x && pond.aim_y == y, "the angle at the hook is level");
  emu_hal_set_accel(&ram, -150, 400, 900);
  pond_run(&pond, &ram, &hal, 500);
  CHECK(pond.aim_x > x && pond.aim_y == y, "right edge down moves the crosshair right");
  emu_hal_set_accel(&ram, 100, 400, 900);
  pond_run(&pond, &ram, &hal, 500);
  x = pond.aim_x;
  emu_hal_set_accel(&ram, 100, 650, 900);
  pond_run(&pond, &ram, &hal, 500);
  CHECK(pond.aim_x == x && pond.aim_y > y, "bottom edge down moves it down");
  emu_hal_set_accel(&ram, 1000, -1000, 0);
  pond_run(&pond, &ram, &hal, 10000);
  CHECK(pond.aim_x >= 0 && pond.aim_y >= 0, "the crosshair stays in the pond");

  /* A sensor that only answers late still takes its first reading as level. */
  pond_start(&pond, &hal);
  emu_hal_set_accel(&ram, 300, 300, 900);
  ram.vibe_until = ram.now_ms + 1000;
  pond_run(&pond, &ram, &hal, 2000);
  CHECK(pond.aim_x == 58 * POND_PX && pond.aim_y == 32 * POND_PX, "a late reading does not pull");

  pond_start(&pond, &hal);
  for (int i = 0; i < 3000; i++) {
    pond_run(&pond, &ram, &hal, 20);
    CHECK(pond.fish.x >= 0 && pond.fish.x < 117 * POND_PX && pond.fish.y >= 0 &&
              pond.fish.y < DISPLAY_HEIGHT * POND_PX,
          "the fish stays in the pond");
  }

  /* Sit on the fish, then off it. */
  pond_start(&pond, &hal);
  pond_run(&pond, &ram, &hal, 320);
  for (int i = 0; i < 100; i++) {
    pond.aim_x = pond.fish.x;
    pond.aim_y = pond.fish.y;
    pond_run(&pond, &ram, &hal, 20);
  }
  CHECK(pond.on_fish && pond.fill == 200, "the bar fills on the fish");
  for (int i = 0; i < 50; i++) {
    pond.aim_x = pond.fish.x < 58 * POND_PX ? 110 * POND_PX : 6 * POND_PX;
    pond_run(&pond, &ram, &hal, 20);
  }
  CHECK(!pond.on_fish && pond.fill == 150, "the bar drains off the fish");

  beeper_init(&b);
  b.screen.mode = SCREEN_BEEPLE;
  b.screen.fish.phase = FISH_POND;
  pond_start(&b.screen.fish.pond, &hal);
  for (int i = 0; i < 400 && b.screen.fish.phase == FISH_POND; i++) {
    b.screen.fish.pond.aim_x = b.screen.fish.pond.fish.x;
    b.screen.fish.pond.aim_y = b.screen.fish.pond.fish.y;
    ram.now_ms += 20;
    screen_poll_fish(&b.screen, &hal);
  }
  CHECK(b.screen.fish.phase == FISH_CAUGHT, "a full bar lands the fish");
  CHECK(b.screen.fish.weight >= 50 && b.screen.fish.weight <= 200, "it has a weight");

  for (int i = 0; i < 10000; i++) {
    int w = pond_weigh(&pond, &hal);
    CHECK(w >= 50 && w <= 200, "the weight is from 5 to 20");
    if (w >= 100 && w <= 150) middle++;
    if (w < 70 || w > 180) ends++;
  }
  snprintf(g_px, sizeof g_px, "weights: %d middle, %d ends", middle, ends);
  CHECK(middle > 6500 && ends < 500 && ends > 0, g_px);
  pass("pond");
}

static void farm_run(farming_t *farm, emu_hal_t *ram, const hal_t *hal, int ms) {
  for (int t = 0; t < ms; t += 20) {
    ram->now_ms += 20;
    farming_poll(farm, hal);
  }
}

/* An empty sky: nothing else comes in for a long while. */
static void farm_open(farming_t *farm, const hal_t *hal) {
  farming_start(farm, hal);
  farm->gap = 30000 * FARM_PX;
  farm->ufo_wait = 60000;
}

static void test_farming(void) {
  emu_hal_t ram;
  hal_t hal;
  farming_t farm;
  beeper_t b;
  page_t page;
  int y;
  emu_hal_init(&ram, &hal);
  ram.now_ms = 10000;

  farm_open(&farm, &hal);
  y = farm.y;
  farming_turn(&farm, 1);
  farm_run(&farm, &ram, &hal, 200);
  CHECK(farm.y > y, "clockwise flies lower");
  farming_turn(&farm, -1);
  farming_turn(&farm, -1);
  farm_run(&farm, &ram, &hal, 200);
  CHECK(farm.y < y, "the other way flies higher");
  for (int i = 0; i < 50; i++) farming_turn(&farm, -1);
  farm_run(&farm, &ram, &hal, 1000);
  CHECK(farm.y == 0, "the top is the limit");
  for (int i = 0; i < 50; i++) farming_turn(&farm, 1);
  farm_run(&farm, &ram, &hal, 1000);
  CHECK(farm.phase == FARM_FLY && farm.y > 30, "the plane does not fly into the ground");

  /* A carrot top about to pass under the hook. Kind 1 is a carrot. */
  farm.things[0] = (farm_thing_t){.kind = 1, .y = 50, .x = 16 * FARM_PX};
  farm_run(&farm, &ram, &hal, 1000);
  CHECK(farm.score == 0, "flying over a carrot is not enough");
  farm.things[0] = (farm_thing_t){.kind = 1, .y = 50, .x = 16 * FARM_PX};
  farming_press(&farm, &hal);
  farm_run(&farm, &ram, &hal, 200);
  CHECK(farm.score == 1 && farm.carrying, "the hook picks up a carrot");
  farm_run(&farm, &ram, &hal, 1000);
  CHECK(farm.hook == 0 && !farm.carrying && farm.score == 1, "the hook comes back up");

  farm_open(&farm, &hal);
  farm.y = farm.goal_y = 0;
  farm.things[0] = (farm_thing_t){.kind = 1, .y = 50, .x = 16 * FARM_PX};
  farming_press(&farm, &hal);
  farm_run(&farm, &ram, &hal, 1000);
  CHECK(farm.score == 0, "the hook does not reach the ground from the top");

  /* Kind 2 is a building. */
  farm_open(&farm, &hal);
  farm.y = farm.goal_y = 36;
  farm.score = 7;
  farm.things[0] = (farm_thing_t){.kind = 2, .extra = 10, .y = 34, .x = 45 * FARM_PX};
  farm_run(&farm, &ram, &hal, 3000);
  CHECK(farm.phase == FARM_OVER && farm.score == 7, "a building ends the flight and keeps the score");
  farm.since = ram.now_ms;
  farming_press(&farm, &hal);
  CHECK(farm.phase == FARM_OVER, "a late press does not skip the score");
  ram.now_ms += FARM_OVER_MS;
  farming_press(&farm, &hal);
  CHECK(farm.phase == FARM_FLY && farm.score == 0, "a press flies again");

  farm_open(&farm, &hal);
  farm_run(&farm, &ram, &hal, 1000);
  int32_t slow = farm.travel;
  farm_run(&farm, &ram, &hal, 90000);
  int32_t mark = farm.travel;
  farm_run(&farm, &ram, &hal, 1000);
  int32_t fast = farm.travel - mark;
  CHECK(fast > slow * 19 / 10 && fast < slow * 21 / 10, "a long flight gets to twice the speed");
  farm_run(&farm, &ram, &hal, 20000);
  mark = farm.travel;
  farm_run(&farm, &ram, &hal, 1000);
  CHECK(farm.travel - mark == fast, "and no faster");
  farming_start(&farm, &hal);
  CHECK(farm.steps == 0, "the next flight starts slow again");

  /* The UFO: it warns, then shoots where the plane was. */
  farm_open(&farm, &hal);
  farm.ufo_wait = 1;
  for (int i = 0; i < 500 && farm.ufo_charge == 0; i++) farm_run(&farm, &ram, &hal, 20);
  CHECK(farm.ufo_on && farm.ufo_charge > 0 && !farm.shot_on, "the UFO lights up before it shoots");
  farm_run(&farm, &ram, &hal, 3000);
  CHECK(farm.phase == FARM_OVER, "a shot brings the plane down");
  farm_open(&farm, &hal);
  farm.ufo_wait = 1;
  for (int i = 0; i < 3000 && (i < 10 || farm.ufo_on); i++) {
    if (farm.shot_on && farm.shot_x > 100 * FARM_PX) farm.goal_y = farm.shot_y > 24 ? 4 : 38;
    farm_run(&farm, &ram, &hal, 20);
  }
  CHECK(farm.phase == FARM_FLY && !farm.ufo_on && farm.ufo_wait > 0, "dodge its shots and the UFO leaves");

  beeper_init(&b);
  fill_page(&page);
  b.screen.mode = SCREEN_BEEPLE;
  farming_start(&b.screen.farm, &hal);
  screen_on_page(&b.screen, &hal, &page);
  screen_poll_farm(&b.screen, &hal);
  CHECK(b.screen.farm.phase == FARM_OFF && ram.vibe_ms == 250 && b.screen.mode == SCREEN_ALERT,
        "a page ends the flight and keeps its buzz");
  pass("farming");
}

static void test_fishing(void) {
  beeper_t b;
  emu_hal_t ram;
  hal_t hal;
  uint8_t calm_buf[DISPLAY_BUF_LEN];
  uint8_t bite_buf[DISPLAY_BUF_LEN];
  uint32_t wait;
  int y, x;
  bool differ;
  page_t page;
  beeper_init(&b);
  emu_hal_init(&ram, &hal);

  b.screen.mode = SCREEN_BEEPLE;
  b.screen.beeple_page = 2;
  b.screen.beeple_focus = 1;
  b.screen.beeple_game = 1;
  ram.now_ms = 10000;
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.fish.phase == 0 && b.screen.farm.phase == FARM_FLY, "clicking Farming starts the plane");
  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.farm.phase == FARM_OFF && b.screen.mode == SCREEN_BEEPLE && b.screen.beeple_focus == 1,
        "back leaves Farming for the games menu");

  b.screen.beeple_game = 0;
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.fish.phase == 1, "clicking Fishing starts the calm water");
  wait = b.screen.fish.next - ram.now_ms;
  CHECK(wait >= 3000 && wait <= 15000, "the bite waits between 3 and 15 seconds");

  ram.now_ms = b.screen.fish.next - 1;
  screen_poll_fish(&b.screen, &hal);
  CHECK(b.screen.fish.phase == 1 && ram.vibe_ms == 0, "the bite has not started yet");

  ram.now_ms = b.screen.fish.next;
  screen_poll_fish(&b.screen, &hal);
  CHECK(b.screen.fish.phase == 2 && ram.vibe_ms == 350, "the bite vibrates for 0.35 seconds");

  screen_render(&b.screen, &hal);
  memcpy(bite_buf, ram.display, DISPLAY_BUF_LEN);
  b.screen.fish.phase = 1;
  screen_render(&b.screen, &hal);
  memcpy(calm_buf, ram.display, DISPLAY_BUF_LEN);
  b.screen.fish.phase = 2;
  differ = false;
  for (y = 40; y < DISPLAY_HEIGHT && !differ; y++) {
    for (x = 0; x < DISPLAY_WIDTH; x++) {
      if (pixel(calm_buf, x, y) != pixel(bite_buf, x, y)) differ = true;
    }
  }
  CHECK(differ, "the bite waves are noisier than the calm rings");

  emu_hal_push_encoder(&ram, ENC_CW);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.fish.phase == 2 && b.screen.beeple_page == 2, "the wheel does nothing during a bite");

  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.fish.phase == FISH_POND && ram.vibe_ms == 0, "a click during the bite hooks it");
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.fish.phase == FISH_POND, "a click does nothing in the fight");
  b.screen.fish.phase = FISH_CAUGHT;
  b.screen.fish.since = ram.now_ms;
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.fish.phase == FISH_CAUGHT, "a click does not skip the fish dropping in");
  ram.now_ms += POND_DROP_MS;

  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.fish.phase == 1, "another click returns to calm");
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.fish.phase == 1, "a click in calm water does not catch");
  wait = b.screen.fish.next - ram.now_ms;
  CHECK(wait >= 3000 && wait <= 15000, "the next bite waits between 3 and 15 seconds");

  ram.now_ms = b.screen.fish.next;
  screen_poll_fish(&b.screen, &hal);
  CHECK(b.screen.fish.phase == 2, "the next bite starts");
  ram.now_ms = b.screen.fish.since + 350;
  screen_poll_fish_end(&b.screen, &hal);
  CHECK(b.screen.fish.phase == 1, "a missed bite returns to calm");

  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.fish.phase == 0 && b.screen.mode == SCREEN_BEEPLE && b.screen.beeple_page == 2 &&
            b.screen.beeple_focus == 1,
        "back returns to the games menu");

  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  ram.now_ms = b.screen.fish.next;
  screen_poll_fish(&b.screen, &hal);
  emu_hal_push_encoder(&ram, ENC_PRESS);
  ram.now_ms = b.screen.fish.since + 400;
  beeper_tick(&b, &hal);
  CHECK(b.screen.fish.phase == FISH_POND, "a click during the bite still hooks when the tick is late");

  fill_page(&page);
  b.screen.mode = SCREEN_BEEPLE;
  b.screen.fish.phase = FISH_BITE;
  screen_on_page(&b.screen, &hal, &page);
  screen_poll_fish(&b.screen, &hal);
  CHECK(b.screen.fish.phase == 0 && ram.vibe_ms == 250 && b.screen.mode == SCREEN_ALERT,
        "a page keeps its buzz");
  pass("fishing");
}

static void turn(emu_hal_t *ram, screen_t *screen, const hal_t *hal, encoder_event_t ev, int n) {
  for (int i = 0; i < n; i++) {
    emu_hal_push_encoder(ram, ev);
    screen_input(screen, hal);
  }
}

static void test_music(void) {
  beeper_t b;
  emu_hal_t ram;
  hal_t hal;
  page_t page;
  beeper_init(&b);
  emu_hal_init(&ram, &hal);
  ram.now_ms = 10000;

  b.screen.mode = SCREEN_BEEPLE;
  b.screen.beeple_page = 2;
  b.screen.beeple_focus = 1;
  b.screen.beeple_game = 1;
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(!b.screen.music.open, "farming does not open the sequencer");
  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);

  b.screen.beeple_game = 2;
  screen_render(&b.screen, &hal);
  CHECK(pixel(ram.display, 23, 34), "the music card shows the notes");

  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.music.open && b.screen.music.row == 0 && b.screen.music.col == 0,
        "clicking Music opens the roll at the top left");
  screen_render(&b.screen, &hal);
  CHECK(pixel(ram.display, 11, 3) && !pixel(ram.display, 12, 7), "Write a song! sits in the slanted block");
  CHECK(pixel(ram.display, 43, 14) && pixel(ram.display, 123, 59), "the piano roll grid is on the right");
  CHECK(pixel(ram.display, 63, 16) && pixel(ram.display, 48, 15) && !pixel(ram.display, 48, 16),
        "bar lines run through the cell and beat lines only tick the rules");
  CHECK(pixel(ram.display, 44, 15) && !pixel(ram.display, 44, 20), "the cursor starts in the top-left cell");
  CHECK(pixel(ram.display, 45, 60), "the playhead marks the first beat");

  turn(&ram, &b.screen, &hal, ENC_CW, 9);
  CHECK(b.screen.music.row == 0 && b.screen.music.col == 1 && b.screen.beeple_game == 2,
        "nine turns move down the pitches and into the next beat");
  turn(&ram, &b.screen, &hal, ENC_CCW, 9);
  CHECK(b.screen.music.row == 0 && b.screen.music.col == 0, "turning back lands on the top left");

  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK((b.screen.music.steps[0] & 1u) && b.screen.music.col == 1 && b.screen.music.row == 0,
        "a click fills the cell and steps to the next beat");
  CHECK(ram.tone_note == NOTE_D8 && ram.tone_hz == 4699 && ram.beep_ms == 120,
        "placing the top note auditions D8");
  screen_render(&b.screen, &hal);
  CHECK(pixel(ram.display, 45, 16) && pixel(ram.display, 46, 17) && !pixel(ram.display, 44, 15),
        "the filled cell is a square");
  CHECK(pixel(ram.display, 49, 15), "the cursor is on the next beat");

  turn(&ram, &b.screen, &hal, ENC_CCW, 9);
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.music.steps[0] == 0 && b.screen.music.col == 1, "a click on a filled cell clears it");

  b.screen.music.row = 0;
  b.screen.music.col = 0;
  turn(&ram, &b.screen, &hal, ENC_CCW, 1);
  CHECK(b.screen.music.row == 8 && b.screen.music.col == 15,
        "turning up from the top left wraps to the bottom of the last beat");
  turn(&ram, &b.screen, &hal, ENC_CW, 1);
  CHECK(b.screen.music.row == 0 && b.screen.music.col == 0, "turning down from the last cell wraps to the top left");

  turn(&ram, &b.screen, &hal, ENC_CW, 8);
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK((b.screen.music.steps[0] & (1u << 8)) && ram.tone_note == NOTE_C7 && ram.tone_hz == 2093,
        "the bottom row is C7");

  screen_poll_music(&b.screen, &hal);
  CHECK(b.screen.music.play_col == 0 && ram.tone_note == NOTE_C7 && ram.tone_hz == 2093 &&
            ram.beep_ms == 710,
        "the loop plays the first beat");
  ram.now_ms += 749;
  screen_poll_music(&b.screen, &hal);
  CHECK(b.screen.music.play_col == 0 && ram.beep_ms == 710, "the beat holds for 750 ms");
  ram.now_ms += 1;
  beeper_tick(&b, &hal);
  CHECK(b.screen.music.play_col == 1 && ram.beep_ms == 0, "the next beat is a rest");

  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.music.open && b.screen.music.row == 8 && b.screen.music.col == 0 &&
            (b.screen.music.steps[0] & (1u << 8)),
        "back steps to the previous beat");

  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  screen_render(&b.screen, &hal);
  CHECK(b.screen.music.open && b.screen.music.picking && b.screen.music.pick == MUSIC_PICK_PLAY &&
            !b.screen.music.paused,
        "back on the first beat highlights Pause");
  CHECK(pixel(ram.display, 106, 3) && pixel(ram.display, 107, 8) && !pixel(ram.display, 44, 55),
        "Pause is marked at the top right and the roll cursor is hidden");

  {
    uint8_t held = b.screen.music.play_col;
    emu_hal_push_encoder(&ram, ENC_PRESS);
    screen_input(&b.screen, &hal);
    screen_render(&b.screen, &hal);
    CHECK(b.screen.music.paused && b.screen.music.play_col == held && ram.beep_ms == 0 &&
              !pixel(ram.display, 107, 8),
          "Pause stops the playhead and the label says Sing");
    ram.now_ms += 5000;
    screen_poll_music(&b.screen, &hal);
    CHECK(b.screen.music.paused && b.screen.music.play_col == held && ram.beep_ms == 0,
          "a paused playhead stays put");
    emu_hal_push_encoder(&ram, ENC_PRESS);
    screen_input(&b.screen, &hal);
    screen_render(&b.screen, &hal);
    CHECK(!b.screen.music.paused && pixel(ram.display, 107, 8), "Sing starts the playhead and the label says Pause");
    screen_poll_music(&b.screen, &hal);
    CHECK(b.screen.music.play_col == held, "resume plays the beat the playhead was on");
    ram.now_ms = b.screen.music.play_at;
    screen_poll_music(&b.screen, &hal);
    CHECK(b.screen.music.play_col == (uint8_t)((held + 1) % 16), "the playhead moves again");
  }

  turn(&ram, &b.screen, &hal, ENC_CCW, 1);
  CHECK(b.screen.music.pick == MUSIC_PICK_LOAD, "turning up from Pause wraps to Load");
  turn(&ram, &b.screen, &hal, ENC_CW, 3);
  CHECK(b.screen.music.pick == MUSIC_PICK_SLIDE && b.screen.music.slide == MUSIC_SLIDE_OFF,
        "Slide sits under Edit");
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.music.slide == MUSIC_SLIDE_SHORT, "a click selects a short slide");
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.music.slide == MUSIC_SLIDE_LONG, "the next click selects a long slide");
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.music.slide == MUSIC_SLIDE_OFF, "the next click turns the slide off");
  turn(&ram, &b.screen, &hal, ENC_CW, 1);
  CHECK(b.screen.music.pick == MUSIC_PICK_BPM, "turning down reaches BPM");
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.music.bpm == 90 && b.screen.music.picking, "a click raises the tempo by 10");
  turn(&ram, &b.screen, &hal, ENC_CW, 1);
  screen_render(&b.screen, &hal);
  CHECK(pixel(ram.display, 22, 35), "the label shows 90");
  turn(&ram, &b.screen, &hal, ENC_CCW, 1);
  for (int bpm = 100; bpm <= 140; bpm += 10) {
    emu_hal_push_encoder(&ram, ENC_PRESS);
    screen_input(&b.screen, &hal);
    CHECK(b.screen.music.bpm == bpm, "tempo keeps stepping by 10");
  }
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.music.bpm == 80, "140 wraps to 80");

  turn(&ram, &b.screen, &hal, ENC_CW, 1);
  {
    static const uint8_t keys[] = {MUSIC_KEY_C,  MUSIC_KEY_AM, MUSIC_KEY_G,    MUSIC_KEY_D,
                                   MUSIC_KEY_EM, MUSIC_KEY_F,  MUSIC_KEY_FLYD, MUSIC_KEY_CM};
    for (int i = 0; i < 8; i++) {
      emu_hal_push_encoder(&ram, ENC_PRESS);
      screen_input(&b.screen, &hal);
      CHECK(b.screen.music.picking && b.screen.music.pick == MUSIC_PICK_KEY &&
                b.screen.music.key == keys[i],
            "Key steps through the eight keys and wraps");
    }
  }
  for (int i = 0; i < 7; i++) {
    emu_hal_push_encoder(&ram, ENC_PRESS);
    screen_input(&b.screen, &hal);
  }
  CHECK(b.screen.music.key == MUSIC_KEY_FLYD, "the list lands on F Lydian");
  turn(&ram, &b.screen, &hal, ENC_CCW, 3);
  screen_render(&b.screen, &hal);
  CHECK(b.screen.music.pick == MUSIC_PICK_EDIT && pixel(ram.display, 2, 14), "Edit is the top label");
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(!b.screen.music.picking && b.screen.music.col == 0 && b.screen.music.row == 8 &&
            b.screen.music.key == MUSIC_KEY_FLYD,
        "a click on Edit returns to the first beat");
  turn(&ram, &b.screen, &hal, ENC_CCW, 3);
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(ram.tone_note == NOTE_B6 && ram.tone_hz == 1976, "F Lydian plays B instead of B flat");

  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  CHECK(!b.screen.music.open && b.screen.music.steps[0] != 0 && b.screen.music.bpm == 80 &&
            ram.beep_ms == 0 && b.screen.mode == SCREEN_BEEPLE && b.screen.beeple_focus == 1,
        "back from the labels leaves Music and keeps the tune");

  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.music.open && !b.screen.music.picking && b.screen.music.row == 0 &&
            b.screen.music.col == 0 && b.screen.music.bpm == 80 && (b.screen.music.steps[0] & (1u << 8)),
        "opening Music again keeps the notes and the tempo");

  ram.now_ms = b.screen.music.play_at;
  screen_poll_music(&b.screen, &hal);
  CHECK(ram.beep_ms == 710, "the loop is sounding");
  b.screen.music.slide = MUSIC_SLIDE_LONG;
  b.screen.music.steps[1] = 1u;
  ram.now_ms = b.screen.music.play_at;
  screen_poll_music(&b.screen, &hal);
  CHECK(ram.tone_note == NOTE_G7 && ram.glide_from_hz == 1976 && ram.glide_to_hz == 3136 &&
            ram.glide_ms == 375 && ram.beep_ms == 750,
        "a long slide blends the previous note into the next for half a beat");
  fill_page(&page);
  screen_on_page(&b.screen, &hal, &page);
  screen_poll_music(&b.screen, &hal);
  CHECK(ram.beep_ms == 80 && b.screen.mode == SCREEN_ALERT, "a page keeps its chirp");
  ram.now_ms += 5000;
  screen_poll_music(&b.screen, &hal);
  CHECK(ram.beep_ms == 80, "the loop is silent under a page");
  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_BEEPLE && b.screen.music.open, "clearing it returns to the music");
  screen_poll_music(&b.screen, &hal);
  CHECK(ram.beep_ms != 80, "and the loop plays on");
  pass("music");
}

static void test_songs(void) {
  beeper_t b;
  emu_hal_t ram;
  hal_t hal;
  beeper_init(&b);
  emu_hal_init(&ram, &hal);
  ram.now_ms = 10000;

  b.screen.mode = SCREEN_BEEPLE;
  b.screen.beeple_page = 2;
  b.screen.beeple_focus = 1;
  b.screen.beeple_game = 2;
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.music.steps[0] & 1u, "a note is on the roll");

  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.music.picking && b.screen.music.pick == MUSIC_PICK_PLAY, "back opens the labels");

  turn(&ram, &b.screen, &hal, ENC_CCW, 1);
  CHECK(b.screen.music.pick == MUSIC_PICK_LOAD, "Load is the bottom label");
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_SONGLOAD && b.screen.music.open, "load lists songs without closing the roll");
  ram.now_ms += SCREEN_SLIDE_MS;
  screen_render(&b.screen, &hal);
  CHECK(pixel(ram.display, 11, 3) && !pixel(ram.display, 11, 4), "Pick song! sits in the slanted block");
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_SONGLOAD && b.screen.songs.n == 0, "an empty list stays put");

  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_BEEPLE && b.screen.music.picking && b.screen.music.pick == MUSIC_PICK_LOAD,
        "back from the list returns to Load");
  ram.now_ms += SCREEN_SLIDE_MS;

  turn(&ram, &b.screen, &hal, ENC_CCW, 1);
  CHECK(b.screen.music.pick == MUSIC_PICK_SAVE, "save is beside load");
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_SONGNAME && ram.beep_ms == 0, "save opens the keyboard and quiets the piezo");
  ram.now_ms += SCREEN_SLIDE_MS;
  screen_render(&b.screen, &hal);
  CHECK(pixel(ram.display, 11, 3) && !pixel(ram.display, 12, 5), "Name song! sits in the keyboard block");
  CHECK(screen_handle_text(&b.screen, "R") && screen_handle_text(&b.screen, "a") &&
            screen_handle_text(&b.screen, "i") && screen_handle_text(&b.screen, "n"),
        "the name is typed");
  b.screen.edit.sel = 0;
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_BEEPLE && b.screen.songs.n == 1, "ok stores the song and returns");
  CHECK(strcmp(b.screen.songs.rows[0].name, "Rain") == 0, "the song is named Rain");
  CHECK(b.screen.songs.rows[0].steps[0] == 1 && b.screen.songs.rows[0].bpm == 80, "the tune is stored");
  ram.now_ms += SCREEN_SLIDE_MS;

  b.screen.music.steps[0] = 0;
  b.screen.music.bpm = 120;
  turn(&ram, &b.screen, &hal, ENC_CW, 1);
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_SONGLOAD, "load opens the list");
  ram.now_ms += SCREEN_SLIDE_MS;
  screen_render(&b.screen, &hal);
  CHECK(pixel(ram.display, 2, 15), "the first song is highlighted");
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_BEEPLE && !b.screen.music.picking, "picking a song returns to the roll");
  CHECK(b.screen.music.steps[0] == 1 && b.screen.music.bpm == 80 && b.screen.music.play_col == 0,
        "the saved tune replaces the roll");
  screen_poll_music(&b.screen, &hal);
  CHECK(ram.tone_note == NOTE_D8, "the loaded song starts singing");
  ram.now_ms += SCREEN_SLIDE_MS;

  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  ram.now_ms += SCREEN_SLIDE_MS;
  turn(&ram, &b.screen, &hal, ENC_CCW, 2);
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  ram.now_ms += SCREEN_SLIDE_MS;
  CHECK(screen_handle_text(&b.screen, "N"), "a second name");
  emu_hal_push_back(&ram);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.mode == SCREEN_BEEPLE && b.screen.songs.n == 1, "back cancels the name");
  ram.now_ms += SCREEN_SLIDE_MS;

  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  ram.now_ms += SCREEN_SLIDE_MS;
  b.screen.edit.sel = 0;
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.songs.n == 1, "a blank name is not stored");
  ram.now_ms += SCREEN_SLIDE_MS;

  b.screen.music.steps[1] = 2;
  b.screen.music.bpm = 100;
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  ram.now_ms += SCREEN_SLIDE_MS;
  CHECK(screen_handle_text(&b.screen, "R") && screen_handle_text(&b.screen, "a") &&
            screen_handle_text(&b.screen, "i") && screen_handle_text(&b.screen, "n"),
        "the same name again");
  b.screen.edit.sel = 0;
  emu_hal_push_encoder(&ram, ENC_PRESS);
  screen_input(&b.screen, &hal);
  CHECK(b.screen.songs.n == 1 && b.screen.songs.rows[0].steps[1] == 2 && b.screen.songs.rows[0].bpm == 100,
        "saving the same name replaces that song");
  pass("songs");
}

/* Two pagers in range. `lose` drops what the second one sends back. */
typedef struct {
  beeper_t b;
  emu_hal_t ram;
  hal_t hal;
  uint8_t frame[RAW_FRAME_MAX];
  size_t len;
  int sent;
} rig_t;

static void rig_tx(void *user, const uint8_t *bytes, size_t len) {
  rig_t *r = user;
  if (len > sizeof r->frame) return;
  memcpy(r->frame, bytes, len);
  r->len = len;
  r->sent++;
}

static void rig_init(rig_t *r, uint8_t id) {
  memset(r, 0, sizeof *r);
  beeper_init(&r->b);
  emu_hal_init(&r->ram, &r->hal);
  r->ram.on_tx_raw = rig_tx;
  r->ram.on_tx_user = r;
  memset(r->b.identity.node_id, id, NODE_ID_LEN);
  r->b.identity.has_id = true;
  r->b.nvm_ready = true;
}

static void rig_know(rig_t *r, uint8_t id, const char *name) {
  contact_t c;
  memset(&c, 0, sizeof c);
  memset(c.node_id, id, NODE_ID_LEN);
  memset(c.session_key, 9, sizeof c.session_key);
  str_copy_max(c.name, sizeof c.name, name, PAGE_FROM_MAX);
  contacts_upsert(&r->b.contacts, &c);
}

static void rig_step(rig_t *a, rig_t *b, uint32_t ms, bool lose) {
  a->ram.now_ms += ms;
  b->ram.now_ms = a->ram.now_ms;
  a->len = 0;
  b->len = 0;
  beeper_tick(&a->b, &a->hal);
  if (a->len) emu_hal_push_raw(&b->ram, a->frame, a->len, -30);
  beeper_tick(&b->b, &b->hal);
  if (b->len && !lose) emu_hal_push_raw(&a->ram, b->frame, b->len, -30);
}

/* Pick the contact and the first stock line, as a person would. */
static void rig_compose(rig_t *a, rig_t *b, int contact, bool lose) {
  a->b.screen.mode = SCREEN_COMPOSE;
  a->b.screen.sel = contact;
  emu_hal_push_encoder(&a->ram, ENC_PRESS);
  rig_step(a, b, 500, lose);
  emu_hal_push_encoder(&a->ram, ENC_PRESS);
  rig_step(a, b, 500, lose);
}

static int rig_row(const rig_t *r, const char *to) {
  for (int i = 0; i < r->b.screen.outbox_n; i++) {
    if (strcmp(r->b.screen.outbox[i].to, to) == 0) return i;
  }
  return -1;
}

static void rig_press(rig_t *a, rig_t *b, screen_mode_t mode, int row, bool lose) {
  a->b.screen.mode = mode;
  a->b.screen.sel = row;
  a->b.screen.reading = row;
  a->b.screen.slide_dir = 0;
  emu_hal_push_encoder(&a->ram, ENC_PRESS);
  rig_step(a, b, 500, lose);
}

static void test_send_takes_over(void) {
  static rig_t a, b;
  rig_init(&a, 1);
  rig_init(&b, 2);
  rig_know(&a, 3, "Cat");
  rig_know(&a, 2, "Bob");
  rig_know(&b, 1, "Ann");
  int bob = strcmp(a.b.contacts.rows[0].name, "Bob") == 0 ? 0 : 1;

  rig_compose(&a, &b, 1 - bob, false);
  CHECK(message_busy(&a.b.message), "the first message is sending");
  CHECK(a.b.screen.outbox_n == 1, "one row");
  for (int i = 0; i < 12; i++) rig_step(&a, &b, 1000, false);
  CHECK(message_busy(&a.b.message), "nobody answered, so it is retrying");

  rig_compose(&a, &b, bob, false);
  CHECK(a.b.screen.outbox_n == 2, "a second message is accepted while the first retries");
  CHECK(strcmp(a.b.screen.outbox[0].to, "Bob") == 0, "the new message is on top");
  CHECK(a.b.screen.outbox[1].status == OUTBOX_FAILED, "the interrupted one can be resent");
  for (int i = 0; i < 4; i++) rig_step(&a, &b, 500, false);
  CHECK(b.b.screen.inbox_n == 1, "the second message arrives");
  CHECK(a.b.screen.outbox[0].status == OUTBOX_SENT, "and is marked sent");
  CHECK(a.b.screen.outbox[1].status == OUTBOX_FAILED, "the first one is left alone");

  /* Resending a failed row also takes over from a send in progress. */
  rig_compose(&a, &b, 1 - bob, false);
  CHECK(a.b.screen.outbox_n == 3 && message_busy(&a.b.message), "a third message is sending");
  rig_press(&a, &b, SCREEN_OUTBOX, 2, false);
  CHECK(a.b.screen.mode == SCREEN_SENDING, "the old row is sending again");
  int sending = 0;
  for (int i = 0; i < a.b.screen.outbox_n; i++) sending += a.b.screen.outbox[i].status == OUTBOX_SENDING;
  CHECK(sending == 1 && a.b.screen.outbox[0].status == OUTBOX_SENDING, "only one row is sending");
  pass("a new send takes over from a retry");
}

static void test_send_cancel(void) {
  static rig_t a, b;
  rig_init(&a, 1);
  rig_init(&b, 9);
  rig_know(&a, 2, "Bob");
  rig_compose(&a, &b, 0, false);
  for (int i = 0; i < 12; i++) rig_step(&a, &b, 1000, false);
  CHECK(message_busy(&a.b.message), "still retrying");
  rig_press(&a, &b, SCREEN_OUTBOX, 0, false);
  CHECK(a.b.screen.mode == SCREEN_OUTREAD, "a sending row opens");
  CHECK(message_busy(&a.b.message), "opening it does not stop it");
  rig_press(&a, &b, SCREEN_OUTREAD, 0, false);
  CHECK(!message_busy(&a.b.message), "a press stops it");
  CHECK(a.b.screen.outbox[0].status == OUTBOX_FAILED, "it can be resent later");
  CHECK(a.b.screen.mode == SCREEN_OUTREAD, "the message stays open");
  int sent = a.sent;
  for (int i = 0; i < 400; i++) rig_step(&a, &b, 1000, false);
  CHECK(a.sent == sent, "nothing more goes out");
  rig_press(&a, &b, SCREEN_OUTREAD, 0, false);
  CHECK(message_busy(&a.b.message), "another press sends it again");
  pass("a send can be cancelled");
}

static void test_resend_is_same_message(void) {
  static rig_t a, b;
  rig_init(&a, 1);
  rig_init(&b, 2);
  rig_know(&a, 2, "Bob");
  rig_know(&b, 1, "Ann");
  rig_compose(&a, &b, 0, true);
  for (int i = 0; i < 400; i++) rig_step(&a, &b, 1000, true);
  CHECK(a.b.screen.outbox[0].status == OUTBOX_FAILED, "every receipt was lost");
  CHECK(b.b.screen.inbox_n == 1, "but Bob has it");
  rig_press(&a, &b, SCREEN_OUTBOX, rig_row(&a, "Bob"), false);
  for (int i = 0; i < 4; i++) rig_step(&a, &b, 500, false);
  CHECK(b.b.screen.inbox_n == 1, "resending does not give Bob a second copy");
  CHECK(a.b.screen.outbox[0].status == OUTBOX_SENT, "and now it is marked sent");

  rig_compose(&a, &b, 0, false);
  for (int i = 0; i < 4; i++) rig_step(&a, &b, 500, false);
  CHECK(b.b.screen.inbox_n == 2, "the same words sent on purpose still arrive");
  pass("a resend is the same message");
}

typedef struct {
  beeper_t b;
  emu_hal_t ram;
  hal_t hal;
} solo_t;

static screen_t *solo_init(solo_t *s) {
  memset(s, 0, sizeof *s);
  beeper_init(&s->b);
  emu_hal_init(&s->ram, &s->hal);
  s->ram.now_ms = 10000;
  s->b.nvm_ready = true;
  return &s->b.screen;
}

static void solo_page(solo_t *s, const char *body) {
  page_t page;
  fill_page(&page);
  str_copy_max(page.body, sizeof page.body, body, sizeof page.body - 1);
  screen_on_page(&s->b.screen, &s->hal, &page);
}

static void solo_know(solo_t *s, uint8_t id, const char *name) {
  contact_t c;
  memset(&c, 0, sizeof c);
  memset(c.node_id, id, NODE_ID_LEN);
  str_copy_max(c.name, sizeof c.name, name, PAGE_FROM_MAX);
  contacts_upsert(&s->b.contacts, &c);
}

/* One tick far enough on that no slide is playing. */
static void solo_tick(solo_t *s) {
  s->ram.now_ms += 1000;
  beeper_tick(&s->b, &s->hal);
}

static void solo_press(solo_t *s) {
  emu_hal_push_encoder(&s->ram, ENC_PRESS);
  solo_tick(s);
}

static void solo_back(solo_t *s) {
  emu_hal_push_back(&s->ram);
  solo_tick(s);
}

static bool solo_reads(const solo_t *s, const char *body) {
  const screen_t *p = &s->b.screen;
  return p->mode == SCREEN_READ && p->reading >= 0 && p->reading < p->inbox_n &&
         strcmp(p->inbox[p->reading].body, body) == 0;
}

static void test_alert_returns(void) {
  static solo_t s;
  screen_t *p = solo_init(&s);
  solo_know(&s, 1, "Ann");
  solo_know(&s, 2, "Bob");

  p->mode = SCREEN_SETTINGS;
  p->sel = 6;
  p->settings_scroll = 3;
  solo_page(&s, "one");
  CHECK(p->mode == SCREEN_ALERT, "a message takes the screen");
  solo_back(&s);
  CHECK(p->mode == SCREEN_SETTINGS && p->sel == 6 && p->settings_scroll == 3,
        "back from a message returns to the same setting");

  /* Half a message, written by hand. */
  p->mode = SCREEN_COMPOSE;
  p->sel = 1;
  solo_press(&s);
  uint8_t dest[NODE_ID_LEN];
  memcpy(dest, p->compose_dest, NODE_ID_LEN);
  p->sel = CANNED_DEFAULT_N;
  solo_press(&s);
  CHECK(p->mode == SCREEN_BODYEDIT, "writing a message");
  screen_handle_text(p, "h");
  screen_handle_text(p, "e");
  char before[PAGE_BODY_MAX + 1], after[PAGE_BODY_MAX + 1];
  text_edit_draft(&p->edit, before, sizeof before);
  CHECK(strlen(before) == 2, "two letters in");
  solo_page(&s, "two");
  solo_press(&s);
  CHECK(solo_reads(&s, "two"), "a press opens the whole message");
  solo_press(&s);
  text_edit_draft(&p->edit, after, sizeof after);
  CHECK(p->mode == SCREEN_BODYEDIT && strcmp(before, after) == 0, "the half-written message is still there");
  CHECK(p->has_compose_dest && memcmp(dest, p->compose_dest, NODE_ID_LEN) == 0, "and still goes to the same person");

  /* The inbox grew by one above the open row. */
  p->mode = SCREEN_INBOX;
  p->sel = 1;
  solo_page(&s, "three");
  solo_back(&s);
  CHECK(p->mode == SCREEN_INBOX && strcmp(p->inbox[p->sel].body, "one") == 0,
        "the same inbox row stays selected");
  solo_press(&s);
  CHECK(solo_reads(&s, "one"), "reading an old message");
  solo_page(&s, "four");
  solo_press(&s);
  CHECK(solo_reads(&s, "four"), "the new one opens");
  solo_back(&s);
  CHECK(solo_reads(&s, "one"), "then the old one is back");
  solo_press(&s);
  CHECK(p->mode == SCREEN_INBOX && strcmp(p->inbox[p->sel].body, "one") == 0,
        "leaving it goes to the inbox as usual");
  pass("a message returns to where you were");
}

static void test_alert_queue(void) {
  static solo_t s;
  screen_t *p = solo_init(&s);
  p->mode = SCREEN_PEEPLE;
  p->sel = 1;
  solo_page(&s, "one");
  uint8_t first[DISPLAY_BUF_LEN];
  solo_tick(&s);
  memcpy(first, s.ram.display, DISPLAY_BUF_LEN);
  solo_page(&s, "two");
  solo_page(&s, "three");
  solo_tick(&s);
  CHECK(memcmp(first, s.ram.display, DISPLAY_BUF_LEN) != 0, "the count shows");
  /* Under the bar it is still the first message. */
  CHECK(memcmp(first + 2 * DISPLAY_WIDTH, s.ram.display + 2 * DISPLAY_WIDTH,
               DISPLAY_BUF_LEN - 2 * DISPLAY_WIDTH) == 0,
        "the first message stays up");
  solo_press(&s);
  CHECK(solo_reads(&s, "one"), "oldest first");
  solo_page(&s, "four");
  solo_tick(&s);
  CHECK(solo_reads(&s, "one"), "a new one does not replace the one being read");
  solo_back(&s);
  CHECK(p->mode == SCREEN_ALERT, "the next one is up");
  solo_back(&s);
  CHECK(p->mode == SCREEN_ALERT, "clearing it shows another");
  solo_press(&s);
  CHECK(solo_reads(&s, "three"), "in order");
  solo_press(&s);
  solo_press(&s);
  CHECK(solo_reads(&s, "four"), "the last one");
  solo_press(&s);
  CHECK(p->mode == SCREEN_PEEPLE && p->sel == 1, "then back to where you were");
  CHECK(p->inbox_n == 4, "all of them are in the inbox");

  for (int i = 0; i < PAGE_KEEP_MAX + 5; i++) solo_page(&s, "many");
  for (int i = 0; i < PAGE_KEEP_MAX; i++) {
    CHECK(p->mode == SCREEN_ALERT, "a full inbox of messages");
    solo_back(&s);
  }
  CHECK(p->mode == SCREEN_PEEPLE && p->sel == 1, "clears back to where you were");
  pass("messages queue");
}

static void test_alert_and_other_notices(void) {
  static solo_t s;
  screen_t *p = solo_init(&s);
  solo_know(&s, 2, "Bob");

  /* A message during a tracking question waits for the answer. */
  p->mode = SCREEN_SETTINGS;
  p->sel = 4;
  memset(s.b.locate.ask[0].id, 2, NODE_ID_LEN);
  s.b.locate.ask_n = 1;
  s.b.locate.ask_alert_ready = true;
  solo_tick(&s);
  CHECK(p->mode == SCREEN_TRACKASK, "a tracking question");
  p->sel = 0;
  solo_page(&s, "one");
  solo_tick(&s);
  CHECK(p->mode == SCREEN_TRACKASK && p->sel == 0, "a message does not move the answer");
  p->sel = 1;
  solo_press(&s);
  CHECK(p->mode == SCREEN_ALERT, "then the message");
  solo_back(&s);
  CHECK(p->mode == SCREEN_SETTINGS && p->sel == 4, "then back to where you were");

  /* A question over an open message gives the message back. */
  solo_page(&s, "two");
  solo_press(&s);
  CHECK(solo_reads(&s, "two"), "reading");
  s.b.locate.ask_n = 1;
  s.b.locate.ask_alert_ready = true;
  solo_tick(&s);
  CHECK(p->mode == SCREEN_TRACKASK, "a question interrupts");
  solo_back(&s);
  CHECK(p->mode == SCREEN_ALERT, "the message is not lost");
  solo_back(&s);
  CHECK(p->mode == SCREEN_SETTINGS && p->sel == 4, "and the place is kept");

  /* A send that finishes under a message. */
  p->mode = SCREEN_FAILED;
  solo_page(&s, "three");
  s.b.message.status = MESSAGE_DELIVERED;
  solo_tick(&s);
  CHECK(p->mode == SCREEN_ALERT, "a delivery leaves the message up");
  solo_press(&s);
  s.b.message.status = MESSAGE_DELIVERED;
  solo_tick(&s);
  CHECK(solo_reads(&s, "three"), "open or not");
  solo_back(&s);
  CHECK(p->mode == SCREEN_SENT, "the send screen catches up");
  solo_press(&s);
  CHECK(p->mode == SCREEN_OUTBOX, "and ends in the outbox");

  /* A message during a send waits, however the send screen is left. */
  p->mode = SCREEN_SENDING;
  solo_page(&s, "four");
  CHECK(p->mode == SCREEN_SENDING, "sending stays up");
  solo_back(&s);
  CHECK(p->mode == SCREEN_ALERT, "back from sending shows it");
  solo_back(&s);
  CHECK(p->mode == SCREEN_OUTBOX, "and then the outbox");
  pass("messages and other notices");
}

/* Bob asks before he answers, and has a stored position. */
static void rig_track(rig_t *a, rig_t *b) {
  rig_init(a, 1);
  rig_init(b, 2);
  rig_know(a, 2, "Bob");
  rig_know(b, 1, "Ann");
  b->b.locate.track_open = false;
  b->b.locate.saved_fix = true;
  b->b.locate.saved_lat = 1000;
}

/* Ann picks Bob, and Bob allows it. */
static void rig_allow(rig_t *a, rig_t *b) {
  a->b.screen.mode = SCREEN_LOCATE;
  a->b.screen.sel = 1;
  emu_hal_push_encoder(&a->ram, ENC_PRESS);
  for (int i = 0; i < 20 && b->b.screen.mode != SCREEN_TRACKASK; i++) rig_step(a, b, 500, false);
  b->b.screen.sel = 0;
  emu_hal_push_encoder(&b->ram, ENC_PRESS);
  for (int i = 0; i < 4; i++) rig_step(a, b, 500, false);
}

static void test_tracking_stays(void) {
  static rig_t a, b;
  rig_track(&a, &b);
  rig_allow(&a, &b);
  CHECK(a.b.screen.mode == SCREEN_LOCREAD && a.b.locate.status == LOCATE_FOUND, "Ann sees Bob");
  int sent = a.sent;
  b.b.locate.saved_lat = 2000;
  emu_hal_push_encoder(&a.ram, ENC_PRESS);
  for (int i = 0; i < 4; i++) rig_step(&a, &b, 500, false);
  CHECK(a.b.screen.mode == SCREEN_LOCREAD, "a press does not leave tracking");
  CHECK(a.sent > sent && a.b.locate.their_lat == 2000, "it asks for the position again");
  CHECK(b.b.screen.mode != SCREEN_TRACKASK, "Bob is not asked twice");

  a.b.locate.status = LOCATE_DENIED;
  emu_hal_push_encoder(&a.ram, ENC_PRESS);
  rig_step(&a, &b, 500, true);
  CHECK(a.b.screen.mode == SCREEN_LOCATING, "a press after a refusal asks again");
  for (int i = 0; i < 40; i++) rig_step(&a, &b, 500, false);
  CHECK(a.b.screen.mode == SCREEN_LOCREAD, "and the answer opens");
  emu_hal_push_back(&a.ram);
  rig_step(&a, &b, 500, false);
  CHECK(a.b.screen.mode == SCREEN_LOCATE, "Back leaves");
  pass("tracking stays until Back");
}

static void test_tracks_list(void) {
  static rig_t a, b;
  rig_track(&a, &b);
  rig_allow(&a, &b);
  locate_grant_t grants[TRACK_GRANT_MAX];
  CHECK(locate_grants(&b.b.locate, grants) == 1, "Ann is allowed");
  screen_t *p = &b.b.screen;
  p->mode = SCREEN_PEEPLE;
  p->sel = 2;
  emu_hal_push_encoder(&b.ram, ENC_PRESS);
  rig_step(&a, &b, 500, false);
  CHECK(p->mode == SCREEN_TRACKS, "Tracks opens from Peeple");
  rig_step(&a, &b, 500, false);
  emu_hal_push_encoder(&b.ram, ENC_PRESS);
  rig_step(&a, &b, 500, false);
  CHECK(locate_grants(&b.b.locate, grants) == 0 && p->mode == SCREEN_TRACKS, "a press stops Ann");
  emu_hal_push_encoder(&b.ram, ENC_PRESS);
  emu_hal_push_encoder(&b.ram, ENC_CW);
  rig_step(&a, &b, 500, false);
  CHECK(p->mode == SCREEN_TRACKS && p->sel == 0, "an empty list takes a press and a turn");

  /* Ann asks again, from the tracking screen. */
  emu_hal_push_encoder(&a.ram, ENC_PRESS);
  for (int i = 0; i < 20 && p->mode != SCREEN_TRACKASK; i++) rig_step(&a, &b, 500, false);
  CHECK(p->mode == SCREEN_TRACKASK, "Bob is asked again");
  p->sel = 0;
  emu_hal_push_encoder(&b.ram, ENC_PRESS);
  rig_step(&a, &b, 500, false);
  CHECK(p->mode == SCREEN_TRACKS && locate_grants(&b.b.locate, grants) == 1,
        "the answer returns to the list, with Ann on it");
  rig_step(&a, &b, 500, false);
  emu_hal_push_back(&b.ram);
  rig_step(&a, &b, 500, false);
  CHECK(p->mode == SCREEN_PEEPLE && p->sel == 2, "Back goes to Tracks on Peeple");

  rig_step(&a, &b, TRACK_ALLOW_MS, false);
  CHECK(locate_grants(&b.b.locate, grants) == 0, "it ends after 30 minutes");
  rig_step(&a, &b, 0x7fffffffu, false);
  rig_step(&a, &b, 1000, false);
  CHECK(locate_grants(&b.b.locate, grants) == 0, "and stays ended when the clock is half way round");
  pass("the Tracks list");
}

static void test_message_facts(void) {
  static rig_t a, b;
  rig_init(&a, 1);
  rig_init(&b, 2);
  rig_know(&a, 2, "Bob");
  rig_know(&b, 1, "Ann");
  /* Late on New Year's Eve at GMT-4, which is already January in GMT. */
  a.ram.hh = b.ram.hh = 2;
  a.ram.year = b.ram.year = 2027;
  a.ram.month = b.ram.month = 1;
  a.ram.day = b.ram.day = 1;
  a.b.screen.tz_hours = -4;
  rig_compose(&a, &b, 0, true);
  const outbox_item_t *out = &a.b.screen.outbox[0];
  CHECK(out->sent_month == 12 && out->sent_mday == 31 && out->sent_hh == 22, "sent on the local day");
  CHECK(out->ack_rssi == RSSI_NONE, "no strength before an answer");
  for (int i = 0; i < 30; i++) rig_step(&a, &b, 1000, false);
  CHECK(out->status == OUTBOX_SENT && out->ack_rssi == -30, "the strength at the other end is kept");
  const inbox_row_t *in = &b.b.screen.inbox[0];
  CHECK(in->received_month == 1 && in->received_mday == 1, "received on that pager's day");
  a.ram.year = 0;
  rig_compose(&a, &b, 0, true);
  CHECK(a.b.screen.outbox[0].sent_month == 0, "no date before the clock has one");
  pass("messages keep their date and strength");
}

static void solo_turn(solo_t *s, encoder_event_t ev) {
  emu_hal_push_encoder(&s->ram, ev);
  solo_tick(s);
}

static void test_flip_messages(void) {
  static solo_t s;
  screen_t *p = solo_init(&s);
  solo_page(&s, "one");
  solo_page(&s, "two");
  solo_page(&s, "three");
  screen_go_menu(p);
  p->mode = SCREEN_INBOX;
  p->sel = 0;
  solo_press(&s);
  CHECK(solo_reads(&s, "three"), "the newest is open");
  solo_turn(&s, ENC_CW);
  CHECK(solo_reads(&s, "two"), "a turn opens the next one down");
  solo_turn(&s, ENC_CCW);
  CHECK(solo_reads(&s, "three"), "and the other way goes back");
  solo_turn(&s, ENC_CCW);
  CHECK(solo_reads(&s, "one"), "the ends meet, as in the list");
  solo_press(&s);
  CHECK(p->mode == SCREEN_INBOX && p->sel == 2, "leaving selects the one that was open");

  /* Opened from a new beep: flipping away still clears only that beep. */
  solo_page(&s, "four");
  solo_page(&s, "five");
  solo_press(&s);
  CHECK(solo_reads(&s, "four"), "the oldest new one opens");
  solo_turn(&s, ENC_CW);
  CHECK(solo_reads(&s, "three"), "it flips too");
  solo_back(&s);
  solo_press(&s);
  CHECK(solo_reads(&s, "five"), "the other new one is still waiting");
  solo_back(&s);
  CHECK(p->mode == SCREEN_INBOX && strcmp(p->inbox[p->sel].body, "one") == 0, "and the place is kept");

  memset(p->outbox, 0, 3 * sizeof p->outbox[0]);
  p->outbox_n = 3;
  for (int i = 0; i < 3; i++) p->outbox[i].status = OUTBOX_SENT;
  p->mode = SCREEN_OUTREAD;
  p->reading = 0;
  solo_turn(&s, ENC_CW);
  CHECK(p->mode == SCREEN_OUTREAD && p->reading == 1, "the outbox flips");
  solo_turn(&s, ENC_CCW);
  solo_turn(&s, ENC_CCW);
  CHECK(p->reading == 2, "and wraps");
  solo_back(&s);
  CHECK(p->mode == SCREEN_OUTBOX && p->sel == 2, "back selects the one that was open");
  pass("the knob flips between messages");
}

int main(void) {
  test_flip_messages();
  test_message_facts();
  test_tracking_stays();
  test_tracks_list();
  test_alert_returns();
  test_alert_queue();
  test_alert_and_other_notices();
  test_backlight_timer();
  test_settings_release();
  test_beep_test();
  test_alert_keeps_chirp();
  test_vibe_pulse();
  test_slide();
  test_stay_press();
  test_beeple_windows();
  test_beeple_games();
  test_pond();
  test_farming();
  test_fishing();
  test_music();
  test_send_takes_over();
  test_send_cancel();
  test_resend_is_same_message();
  test_songs();
  printf("%d passed, %d failed\n", g_pass, g_fail);
  return g_fail ? 1 : 0;
}
