#pragma once

#include "hal.h"

#include <stdbool.h>
#include <stdint.h>

#define MUSIC_COLS 16
#define MUSIC_ROWS 9
#define MUSIC_BPM_MIN 80
#define MUSIC_BPM_MAX 140
#define MUSIC_BPM_STEP 10

enum {
  MUSIC_PICK_PLAY = 0,
  MUSIC_PICK_EDIT,
  MUSIC_PICK_SLIDE,
  MUSIC_PICK_BPM,
  MUSIC_PICK_KEY,
  MUSIC_PICK_SAVE,
  MUSIC_PICK_LOAD,
  MUSIC_PICK_N
};

enum {
  MUSIC_KEY_CM = 0,
  MUSIC_KEY_C,
  MUSIC_KEY_AM,
  MUSIC_KEY_G,
  MUSIC_KEY_D,
  MUSIC_KEY_EM,
  MUSIC_KEY_F,
  MUSIC_KEY_FLYD,
  MUSIC_KEY_N
};

enum {
  MUSIC_SLIDE_OFF = 0,
  MUSIC_SLIDE_SHORT,
  MUSIC_SLIDE_LONG,
  MUSIC_SLIDE_N
};

typedef struct {
  bool open;
  bool paused;
  bool picking;
  uint8_t pick;
  uint8_t bpm;
  uint8_t key;
  uint8_t slide;
  bool voiced;
  note_t voice_note;
  uint8_t row;
  uint8_t col;
  uint8_t play_col;
  bool stepped;
  uint32_t play_at;
  /* Bit 0 is the top row of that beat. */
  uint16_t steps[MUSIC_COLS];
} music_t;

#define SONG_NAME_MAX 15
#define SONG_MAX 16

typedef struct {
  char name[SONG_NAME_MAX + 1];
  uint8_t bpm;
  uint8_t key;
  uint8_t slide;
  uint16_t steps[MUSIC_COLS];
} song_t;

typedef struct {
  song_t rows[SONG_MAX];
  int n;
} song_book_t;

bool music_open(const music_t *music);
void music_start(music_t *music, const hal_t *hal);
void music_stop(music_t *music, const hal_t *hal);
void music_dismiss(music_t *music);
void music_turn(music_t *music, int dir);
void music_press(music_t *music, const hal_t *hal);
void music_back(music_t *music, const hal_t *hal);
void music_poll(music_t *music, const hal_t *hal);
void music_draw(const music_t *music, uint8_t *buf);
void music_quiet(music_t *music, const hal_t *hal);
/* Back from naming or picking a song. Keeps the roll where it was. */
void music_return(music_t *music, const hal_t *hal);
void song_book_reset(song_book_t *book);
bool song_book_save(song_book_t *book, const music_t *music, const char *name);
void music_apply_song(music_t *music, const song_t *song, const hal_t *hal);
