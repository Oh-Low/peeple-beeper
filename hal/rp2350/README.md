# RP2350 HAL

The pager image for the v3 RP2354A board. `make rp2350` builds `build/rp2350.uf2`, and `make flash-rp2350` copies it to the `RP2350` drive.

| File | What it is |
|---|---|
| `rp2350_board.c` | Every pin and peripheral: glass, radio, GPS, sensors, controls, haptics, battery, random numbers, and the settings store. |
| `start.S` | Vector table, boot block, and startup. |
| `pager.ld` | Memory layout. The top 128 KB of flash is kept for settings. |

`main.c`, `feather_hal.c`, and `sx1262_setup.c` come from `hal/feather/`, so a change to those affects both boards. There is no `rp2350_hal.c`.

The image is not yet confirmed on hardware. Status and driver notes are in [docs/rp2350-bringup.md](../../docs/rp2350-bringup.md). Pins are in [docs/rp2350-connections.md](../../docs/rp2350-connections.md).
