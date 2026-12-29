#include "music.h"

#include "display.h"
#include "util.h"

#include <stdio.h>
#include <string.h>

#define MUSIC_X 43
#define MUSIC_Y 14
#define MUSIC_CELL 5
/* Silence at the end of a beat so a repeated pitch starts again. */
#define MUSIC_GAP_MS 40
#define MUSIC_AUDITION_MS 120
/* A short slide stays a grace even at a slow tempo. A long one takes half the beat. */
#define MUSIC_SLIDE_SHORT_MS 70

/* Row 0 is the top of the roll. */
static const note_t MUSIC_SCALE[MUSIC_KEY_N][MUSIC_ROWS] = {
    {NOTE_D8, NOTE_C8, NOTE_BB7, NOTE_AB7, NOTE_G7, NOTE_F7, NOTE_EB7, NOTE_D7, NOTE_C7},
    {NOTE_D8, NOTE_C8, NOTE_B7, NOTE_A7, NOTE_G7, NOTE_F7, NOTE_E7, NOTE_D7, NOTE_C7},
    {NOTE_B7, NOTE_A7, NOTE_G7, NOTE_F7, NOTE_E7, NOTE_D7, NOTE_C7, NOTE_B6, NOTE_A6},
    {NOTE_A7, NOTE_G7, NOTE_FS7, NOTE_E7, NOTE_D7, NOTE_C7, NOTE_B6, NOTE_A6, NOTE_G6},
    {NOTE_E8, NOTE_D8, NOTE_CS8, NOTE_B7, NOTE_A7, NOTE_G7, NOTE_FS7, NOTE_E7, NOTE_D7},
    {NOTE_FS8, NOTE_E8, NOTE_D8, NOTE_C8, NOTE_B7, NOTE_A7, NOTE_G7, NOTE_FS7, NOTE_E7},
    {NOTE_G7, NOTE_F7, NOTE_E7, NOTE_D7, NOTE_C7, NOTE_BB6, NOTE_A6, NOTE_G6, NOTE_F6},
    {NOTE_G7, NOTE_F7, NOTE_E7, NOTE_D7, NOTE_C7, NOTE_B6, NOTE_A6, NOTE_G6, NOTE_F6},
};

static const char *const MUSIC_KEY_NAME[MUSIC_KEY_N] = {
    "Cm", "C", "Am", "G", "D", "Em", "F", "F Lyd",
};

static const char *const MUSIC_SLIDE_NAME[MUSIC_SLIDE_N] = {"Off", "Short", "Long"};

bool music_open(const music_t *music) { return music && music->open; }

static unsigned tempo(const music_t *music) {
  unsigned bpm = music->bpm;
  if (bpm < MUSIC_BPM_MIN || bpm > MUSIC_BPM_MAX) return MUSIC_BPM_MIN;
  return bpm;
}

static uint32_t step_ms(const music_t *music) { return 60000u / tempo(music); }

static unsigned music_key(const music_t *music) {
  unsigned key = music->key;
  if (key >= MUSIC_KEY_N) return MUSIC_KEY_CM;
  return key;
}

static note_t music_note(const music_t *music, int row) {
  if (row < 0 || row >= MUSIC_ROWS) row = 0;
  return MUSIC_SCALE[music_key(music)][row];
}

static void music_tone(const hal_t *hal, note_t note, uint16_t ms) {
  if (!hal) return;
  if (hal->tone) hal->tone(hal->ctx, note, ms);
  else if (hal->beep) hal->beep(hal->ctx, ms);
}

static int music_voice(uint16_t bits) {
  for (int row = 0; row < MUSIC_ROWS; row++) {
    if (bits & (1u << row)) return row;
  }
  return -1;
}

void music_start(music_t *music, const hal_t *hal) {
  if (!music || !hal) return;
  music->open = true;
  music->paused = false;
  music->picking = false;
  music->row = 0;
  music->col = 0;
  music->play_col = 0;
  music->stepped = false;
  music->play_at = hal->now_ms(hal->ctx);
  if (music->bpm < MUSIC_BPM_MIN || music->bpm > MUSIC_BPM_MAX) music->bpm = MUSIC_BPM_MIN;
  if (music->key >= MUSIC_KEY_N) music->key = MUSIC_KEY_CM;
  if (music->slide >= MUSIC_SLIDE_N) music->slide = MUSIC_SLIDE_OFF;
  music->voiced = false;
}

void music_stop(music_t *music, const hal_t *hal) {
  if (!music) return;
  music->open = false;
  music_tone(hal, NOTE_C7, 0);
}

void music_dismiss(music_t *music) {
  if (!music) return;
  music->open = false;
}

void music_quiet(music_t *music, const hal_t *hal) {
  if (!music) return;
  music->voiced = false;
  music_tone(hal, NOTE_C7, 0);
}

void music_return(music_t *music, const hal_t *hal) {
  if (!music) return;
  music->open = true;
  music->voiced = false;
  music->stepped = false;
  if (hal) music->play_at = hal->now_ms(hal->ctx);
}

void song_book_reset(song_book_t *book) {
  if (book) memset(book, 0, sizeof *book);
}

bool song_book_save(song_book_t *book, const music_t *music, const char *name) {
  char kept[SONG_NAME_MAX + 1];
  int slot;
  if (!book || !music || !name) return false;
  str_copy_max(kept, sizeof kept, name, SONG_NAME_MAX);
  if (!kept[0]) return false;
  for (slot = 0; slot < book->n; slot++) {
    if (strcmp(book->rows[slot].name, kept) == 0) break;
  }
  if (slot == book->n) {
    if (book->n >= SONG_MAX) {
      memmove(book->rows, book->rows + 1, (size_t)(SONG_MAX - 1) * sizeof book->rows[0]);
      slot = SONG_MAX - 1;
      book->n = SONG_MAX;
    } else {
      book->n++;
    }
  }
  memset(&book->rows[slot], 0, sizeof book->rows[slot]);
  str_copy_max(book->rows[slot].name, sizeof book->rows[slot].name, kept, SONG_NAME_MAX);
  book->rows[slot].bpm = (uint8_t)tempo(music);
  book->rows[slot].key = music->key < MUSIC_KEY_N ? music->key : (uint8_t)MUSIC_KEY_CM;
  book->rows[slot].slide = music->slide < MUSIC_SLIDE_N ? music->slide : (uint8_t)MUSIC_SLIDE_OFF;
  memcpy(book->rows[slot].steps, music->steps, sizeof book->rows[slot].steps);
  return true;
}

void music_apply_song(music_t *music, const song_t *song, const hal_t *hal) {
  uint8_t bpm;
  if (!music || !song) return;
  memcpy(music->steps, song->steps, sizeof music->steps);
  bpm = song->bpm;
  if (bpm < MUSIC_BPM_MIN || bpm > MUSIC_BPM_MAX || (bpm - MUSIC_BPM_MIN) % MUSIC_BPM_STEP != 0) {
    bpm = MUSIC_BPM_MIN;
  }
  music->bpm = bpm;
  music->key = song->key < MUSIC_KEY_N ? song->key : (uint8_t)MUSIC_KEY_CM;
  music->slide = song->slide < MUSIC_SLIDE_N ? song->slide : (uint8_t)MUSIC_SLIDE_OFF;
  music->open = true;
  music->paused = false;
  music->picking = false;
  music->row = 0;
  music->col = 0;
  music->play_col = 0;
  music->stepped = false;
  music->voiced = false;
  if (hal) music->play_at = hal->now_ms(hal->ctx);
}

void music_turn(music_t *music, int dir) {
  int row;
  int col;
  int pick;
  if (!music || !music->open || dir == 0) return;
  if (music->picking) {
    pick = music->pick + (dir > 0 ? 1 : -1);
    if (pick < 0) pick = MUSIC_PICK_N - 1;
    if (pick >= MUSIC_PICK_N) pick = 0;
    music->pick = (uint8_t)pick;
    return;
  }
  row = music->row;
  col = music->col;
  if (dir > 0) {
    row++;
    if (row >= MUSIC_ROWS) {
      row = 0;
      col++;
      if (col >= MUSIC_COLS) col = 0;
    }
  } else {
    row--;
    if (row < 0) {
      row = MUSIC_ROWS - 1;
      col--;
      if (col < 0) col = MUSIC_COLS - 1;
    }
  }
  music->row = (uint8_t)row;
  music->col = (uint8_t)col;
}

void music_back(music_t *music, const hal_t *hal) {
  if (!music || !music->open) return;
  if (music->picking) {
    music_stop(music, hal);
    return;
  }
  if (music->col == 0) {
    music->picking = true;
    music->pick = MUSIC_PICK_PLAY;
    return;
  }
  music->col--;
}

void music_press(music_t *music, const hal_t *hal) {
  uint16_t bit;
  int col;
  unsigned bpm;
  if (!music || !music->open) return;
  if (music->picking) {
    if (music->pick == MUSIC_PICK_PLAY) {
      music->paused = !music->paused;
      music->voiced = false;
      if (music->paused) {
        music_tone(hal, NOTE_C7, 0);
      } else if (hal) {
        music->stepped = false;
        music->play_at = hal->now_ms(hal->ctx);
      }
      return;
    }
    if (music->pick == MUSIC_PICK_EDIT) {
      music->picking = false;
      return;
    }
    if (music->pick == MUSIC_PICK_SLIDE) {
      unsigned slide = music->slide + 1;
      if (slide >= MUSIC_SLIDE_N) slide = MUSIC_SLIDE_OFF;
      music->slide = (uint8_t)slide;
      return;
    }
    if (music->pick == MUSIC_PICK_KEY) {
      unsigned key = music_key(music) + 1;
      music->key = (uint8_t)(key >= MUSIC_KEY_N ? MUSIC_KEY_CM : key);
      return;
    }
    if (music->pick != MUSIC_PICK_BPM) return;
    bpm = tempo(music);
    music->bpm = (uint8_t)(bpm >= MUSIC_BPM_MAX ? MUSIC_BPM_MIN : bpm + MUSIC_BPM_STEP);
    if (music->stepped && hal) music->play_at = hal->now_ms(hal->ctx) + step_ms(music);
    return;
  }
  col = music->col;
  bit = (uint16_t)(1u << music->row);
  music->steps[col] = (uint16_t)(music->steps[col] ^ bit);
  if (music->steps[col] & bit) music_tone(hal, music_note(music, music->row), MUSIC_AUDITION_MS);
  col++;
  if (col >= MUSIC_COLS) col = 0;
  music->col = (uint8_t)col;
}

static void music_attack(music_t *music, const hal_t *hal, note_t note, uint16_t dur) {
  uint16_t slide_ms = 0;
  if (music->slide == MUSIC_SLIDE_SHORT) slide_ms = MUSIC_SLIDE_SHORT_MS;
  else if (music->slide == MUSIC_SLIDE_LONG) slide_ms = (uint16_t)(dur / 2);
  if (slide_ms > dur) slide_ms = dur;
  if (slide_ms && music->voiced && music->voice_note != note && hal->glide) {
    hal->glide(hal->ctx, music->voice_note, note, slide_ms, dur);
  } else if (music->slide == MUSIC_SLIDE_OFF) {
    music_tone(hal, note, (uint16_t)(dur - MUSIC_GAP_MS));
  } else {
    music_tone(hal, note, dur);
  }
  music->voiced = true;
  music->voice_note = note;
}

void music_poll(music_t *music, const hal_t *hal) {
  uint32_t now;
  uint32_t late;
  uint32_t steps;
  int voice;
  uint16_t dur;
  if (!music || !hal || !music->open || music->paused) return;
  now = hal->now_ms(hal->ctx);
  late = elapsed_u32(now, music->play_at);
  if (late >= 0x80000000u) return;
  steps = late / step_ms(music);
  /* The opening deadline plays this beat. A later one moves to the next. */
  if (music->stepped) steps += 1;
  music->stepped = true;
  music->play_col = (uint8_t)((music->play_col + (steps % MUSIC_COLS)) % MUSIC_COLS);
  music->play_at = now - (late % step_ms(music)) + step_ms(music);
  voice = music_voice(music->steps[music->play_col]);
  dur = (uint16_t)step_ms(music);
  if (voice < 0) {
    music->voiced = false;
    music_tone(hal, NOTE_C7, 0);
    return;
  }
  music_attack(music, hal, music_note(music, voice), dur);
}

static void draw_grid(uint8_t *buf) {
  int x1 = MUSIC_X + MUSIC_COLS * MUSIC_CELL;
  for (int i = 0; i <= MUSIC_ROWS; i++) {
    int y = MUSIC_Y + i * MUSIC_CELL;
    for (int x = MUSIC_X; x <= x1; x++) display_set_pixel(buf, x, y, true);
  }
  for (int i = 0; i <= MUSIC_COLS; i++) {
    int x = MUSIC_X + i * MUSIC_CELL;
    /* Every fourth line is a bar. The others only tick the rules, so a note sits in an open cell. */
    bool bar = (i % 4) == 0;
    for (int row = 0; row < MUSIC_ROWS; row++) {
      int y = MUSIC_Y + row * MUSIC_CELL;
      display_set_pixel(buf, x, y + 1, true);
      if (bar) {
        display_set_pixel(buf, x, y + 2, true);
        display_set_pixel(buf, x, y + 3, true);
      }
      display_set_pixel(buf, x, y + 4, true);
    }
  }
}

static void draw_square(uint8_t *buf, int col, int row) {
  int x = MUSIC_X + col * MUSIC_CELL + 2;
  int y = MUSIC_Y + row * MUSIC_CELL + 2;
  display_set_pixel(buf, x, y, true);
  display_set_pixel(buf, x + 1, y, true);
  display_set_pixel(buf, x, y + 1, true);
  display_set_pixel(buf, x + 1, y + 1, true);
}

static void draw_marked(uint8_t *buf, int x, int y, const char *label, bool marked) {
  int w = display_text_width_small(label);
  display_draw_text_small(buf, x, y, label);
  if (marked) display_invert_rect(buf, x, y, w, FONT_SMALL_H);
}

static void draw_slant(uint8_t *buf, const char *title) {
  display_draw_text_small(buf, 11, 3, title);
  for (int yy = 0; yy < 9; yy++) {
    int from_bottom = 8 - yy;
    int left = 6 - yy;
    int right = 8 - from_bottom;
    int span;
    if (left < 1) left = 1;
    if (right < 0) right = 0;
    span = 64 - left - right;
    if (span > 0) display_invert_rect(buf, left, 1 + yy, span, 1);
  }
  for (int k = 0; k < 3; k++) {
    for (int yy = 0; yy <= 7 - k; yy++) {
      int x0 = 66 - yy + k * 5;
      for (int dx = 0; dx < 3; dx++) display_set_pixel(buf, x0 + dx, 1 + yy, true);
    }
  }
}

void music_draw(const music_t *music, uint8_t *buf) {
  char bpm[16];
  char slide[16];
  int x;
  int y;
  bool pick;
  unsigned which;
  if (!music || !music->open || !buf) return;
  pick = music->picking;
  which = music->slide < MUSIC_SLIDE_N ? music->slide : MUSIC_SLIDE_OFF;
  draw_slant(buf, "Write a song!");
  draw_marked(buf, 106, 3, music->paused ? "Sing" : "Pause", pick && music->pick == MUSIC_PICK_PLAY);
  draw_marked(buf, 2, 14, "Edit", pick && music->pick == MUSIC_PICK_EDIT);
  snprintf(slide, sizeof slide, "Sld: %s", MUSIC_SLIDE_NAME[which]);
  draw_marked(buf, 2, 22, slide, pick && music->pick == MUSIC_PICK_SLIDE);
  snprintf(bpm, sizeof bpm, "BPM: %u", tempo(music));
  draw_marked(buf, 2, 30, bpm, pick && music->pick == MUSIC_PICK_BPM);
  display_draw_text_small(buf, 2, 38, "Key:");
  display_draw_text_small(buf, 19, 38, MUSIC_KEY_NAME[music_key(music)]);
  if (pick && music->pick == MUSIC_PICK_KEY) {
    int end = 19 + display_text_width_small(MUSIC_KEY_NAME[music_key(music)]);
    display_invert_rect(buf, 2, 38, end - 2, FONT_SMALL_H);
  }
  draw_marked(buf, 2, 46, "Save", pick && music->pick == MUSIC_PICK_SAVE);
  draw_marked(buf, 2, 54, "Load", pick && music->pick == MUSIC_PICK_LOAD);
  draw_grid(buf);
  for (int col = 0; col < MUSIC_COLS; col++) {
    for (int row = 0; row < MUSIC_ROWS; row++) {
      if (music->steps[col] & (1u << row)) draw_square(buf, col, row);
    }
  }
  if (!pick) {
    x = MUSIC_X + music->col * MUSIC_CELL + 1;
    y = MUSIC_Y + music->row * MUSIC_CELL + 1;
    display_invert_rect(buf, x, y, MUSIC_CELL - 1, MUSIC_CELL - 1);
  }
  x = MUSIC_X + music->play_col * MUSIC_CELL + 2;
  y = MUSIC_Y + MUSIC_ROWS * MUSIC_CELL + 1;
  display_set_pixel(buf, x, y, true);
  display_set_pixel(buf, x + 1, y, true);
}
