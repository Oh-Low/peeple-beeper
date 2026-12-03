#pragma once

#include "hal.h"

#include <stdint.h>

void feather_hal_init(hal_t *out);

/* One byte from the PA1616S UART on Feather RX. */
void feather_gps_push_byte(uint8_t byte);

/* Sends a pending frame once the 24 fps interval has passed. Call every loop. */
void feather_display_service(void);
