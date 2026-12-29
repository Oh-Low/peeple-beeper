#pragma once

#include "hal.h"

/* Concert pitch. */
static inline uint16_t hal_note_hz(note_t note) {
  static const uint16_t hz[NOTE_COUNT] = {
      1397, 1568, 1760, 1865, 1976, 2093, 2349, 2489, 2637, 2794, 2960,
      3136, 3322, 3520, 3729, 3951, 4186, 4435, 4699, 5274, 5920,
  };
  if ((unsigned)note >= NOTE_COUNT) note = NOTE_B7;
  return hz[note];
}

static inline uint16_t hal_glide_hz(uint16_t from, uint16_t to, uint32_t elapsed, uint16_t slide_ms) {
  int32_t span;
  if (!slide_ms || elapsed >= slide_ms) return to;
  span = (int32_t)to - (int32_t)from;
  return (uint16_t)((int32_t)from + span * (int32_t)elapsed / (int32_t)slide_ms);
}
