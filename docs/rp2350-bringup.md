# RP2350 bringup

Work for the v3 board (`hardware/rp2350/peeple.kicad_sch`), built by hand with a hotplate and an iron. Parts are in [rp2350-bom.md](rp2350-bom.md). Pins are in [rp2350-connections.md](rp2350-connections.md). The layout is `hardware/rp2350/peeple.kicad_pcb`, 100 × 50 mm and 2-layer. Add the next item here when it comes up.

## Status

As of 2026-12-28, one board has been built by hand.

- The C version's wire test ran on 2026-12-20 and 21. The glass, backlight, motor, controls, accelerometer, and GPS worked, the GPS after its joints were resoldered. The magnetometer was replaced, and the radio needed a wire patch for the footprint fault below. All parts were reported working after that.
- The C version's pager image was flashed on 2026-12-21. Whether it boots has not been recorded.
- The Rust pager image was flashed on 2026-12-30 and runs. The checks below have not been gone through one by one.

## Before ordering

The known layout faults were fixed on 2026-12-28, and the design rule check reports no errors. No board has been built from this version, so order a few first.

- **Radio.** The footprint is confirmed, as described below. The module is turned sideways compared with the first board, so check that it fits the case.
- **Battery connector.** The `BAT` track now passes 0.45 mm clear of J2's mounting tabs, which it used to touch. Look it over in KiCad.
- **Screen socket.** J3 was turned around on 2026-12-30, so the ribbon goes in from the middle of the board and not over the top edge. The change is described below.

- **Screen capacitors.** C39 (V0 to XV0) and C40 (VG to ground) were added on 2026-12-30, behind J3. C36 moved 7.85 mm to the left to make room.

A part keeps its reference number for good, because the workshop is labeled by them. Give a new part a number that was never used.

`hardware/rp2350/fab/` matches this layout. Export it again after any further change.

## The screen socket

J3's opening faces the middle of the board, 9.7 mm below the top edge. The ribbon leaves the edge of the screen nearest the socket and goes straight in, without a fold, contacts toward the board. A fold would turn the contacts up, and this socket only touches the lower side.

- The ribbon is 26.9 mm, of which about 4 mm goes into the socket. So the screen's near edge can be up to about 23 mm from the opening.
- C35, C36, Q1, and R10 moved behind the socket, out of the ribbon's way. Pin 1 is now at the left.
- With the ribbon centered, the screen covers from about 38 to 82 mm on the layout's X axis. J4's pins and the two buttons on the board are under it, so leave J4's header off or allow for its height.
- The picture may come out upside down, since the ribbon now leaves the screen's top edge. Turning it over is a change in `board/src/lcd.rs`. The first board does not need it.

## Choosing the antenna

Three solder pads beside the radio pick the antenna. Bridge the middle pad (`ANT`) to Coil for AE1, or to Ext for the U.FL jack J6. Bridge one side only, and do it before the first power up. The slide switch once planned here, SW5, was dropped on 2026-12-28.

## The radio footprint

The board built in December has a wrong HT-RA62 footprint (U4): the pin order was flipped top to bottom, and the pads were 1.27 mm apart instead of 2.0 mm. That unit's radio runs on a wire patch.

`hardware/rp2350/modules.pretty/HT-RA62.kicad_mod` now follows the [datasheet](esp32-datasheets/HT-RA62.pdf), page 5 for the pin order and page 9 for the pitch. On the layout, U4 is turned 90° counterclockwise so ANT sits beside L2 and the antenna pads. L2 moved to match, and the display lines pass under the module on the back. Pin 1 is at the lower left, beside the silkscreen dot.

On 2026-12-30 every pad was checked against the datasheet: the spacing, the outline, the pin order, and the signals. The owner confirmed the 2.0 mm spacing from the real part. The drawing labels the row of pins `2*8`, which can be misread as 1.75 mm. Eight pins have seven gaps, and 14 mm over seven is 2.0 mm.

Two things to know when reviewing it:

- C26 and C27 are now about 9 mm of track from the module's 3V3 pin.
- The module covers 17 × 16 mm of the board. It was 16 × 17 mm, so check the case.

`hardware/esp32/` still has the old footprint.

## Assembly

The board is drawn for one hotplate pass on the top side and an iron for the rest.

1. Paste the whole top side through a stencil. U1 (QFN-60, 0.4 mm pitch), U6 (LGA-12), and U7 (LGA-16) cannot be done with an iron. Everything else can, but pasting it all at once is faster.
2. Place every SMD part. L3 has a polarity dot; it goes on the VREG_LX side. Check the orientation of D1, D2, D3, U2, U8, U9, and the FETs against the silkscreen.
3. Reflow on the hotplate. Let it cool on the plate.
4. Look at U1 under magnification. Clear bridges with flux and wick. Reflow U6 and U7 with hot air or the plate again if they look tilted; there is no way to touch them up with an iron.
5. With the iron: SW1 (encoder, through-hole), AE1 (spring antenna), M1 leads, and J4 if you want SWD. Anything that missed on the plate.
6. Plug the GPS patch into J5 and the glass into J3 last.

## First power

Before any power, measure resistance to `GND` on `VSYS`, `+3V3`, and `+1V1`. None of them should read as a short.

1. No cell. USB through a USB meter or from a bench supply limited to about 200 mA. `+3V3` should read 3.30–3.35 V. `+1V1` should read about 1.1 V. Idle current should be tens of milliamps.
2. Hold BOOTSEL (SW3) while plugging USB, or hold BOOTSEL and tap RESET (SW4). A drive named `RP2350` appears. Copy a blink UF2 and confirm it runs.
3. Unplug. Check J2 polarity against the cell (pin 1 positive). Plug the cell. `+3V3` comes up from the cell through Q3.
4. Plug USB with the cell in. D3 lights while the cell charges. `VSYS` moves from the cell to about 4.7 V (USB minus the B5819W drop).
5. GPIO27 reads about 3.0 V with USB present and 0 V without. GPIO26 reads half the cell.

## Firmware image

`rp2350/` drives the chip and its pins, and `board/` drives the parts on them. There is no Pico SDK. `make rp2350` builds the pager, and `make flash-rp2350` puts it on a board that is plugged into a Mac. `make rp2350-wire-test` and `make flash-rp2350-wire-test` do the same for the wire test.

- **Clock.** The processor runs at 150 MHz, made from the 12 MHz crystal by the system PLL, and SysTick keeps milliseconds. The serial port and the ADC stay on the crystal. The processor sleeps between turns of the main loop, up to 1 ms. An early wire test hung while switching the system clock, so the switch is made in two steps: to the crystal, then to the PLL. This works on the board, as of 2026-12-30. If the PLL fails, the backlight blinks. The backlight is lit before the switch, and the wire test buzzes the motor after it.
- **Updates.** On USB the pager is a serial port, `/dev/cu.usbmodemBEEPER1` on a Mac, that sends and receives nothing. Setting it to 1200 baud restarts the pager as the `RP2350` drive, which is how `tools/flash-rp2350.sh` starts an update. It waits for a save to finish. The tick runs USB, so it also works when the main program is stuck, after 15 seconds, or has stopped with the backlight blinking. If the clocks failed, or there is no firmware yet, use BOOTSEL (SW3) and RESET (SW4). USB has its own 48 MHz clock, and both are off on battery. The USB ID, 1209:0001, is only for testing: a pager that is sold needs its own.
- **Radio.** HT-RA62, an SX1262 like the Feather's, with the same setup list. SPI is driven in software on GPIO12 (MISO), GPIO14 (SCK), GPIO15 (MOSI). CS GPIO13, RESET GPIO16, BUSY GPIO17. DIO1 on GPIO18 is not used; the driver polls BUSY.
- **Screen.** ST7567 on the same SPI pins. CS GPIO19, A0 GPIO20, RESET GPIO21. Backlight is a high on GPIO22. It is dimmed with 25 kHz pulses from PWM slice 3, as BRIGHTNESS in Settings says. At 50% it is on for a quarter of the time, which looks about half as bright. At 1% each pulse is about 80 ns. At startup and in a fault it is at full brightness. On the first board, rows with a lot of black leave gray streaks. The likely cause is that J3 pins 10 (V0), 11 (XV0), and 14 (VG) are open. The ST7567 datasheet asks for 0.1 to 1 µF from V0 to XV0 and from VG to ground. With CONTRAST at -10 the streaks go away, but black looks best at 0. The layout now has both capacitors, C39 and C40. They have not been tried on the first board, which lacks them.
- **Controls.** Encoder A / B on GPIO6 / GPIO7, push on GPIO8, Back on GPIO9. All active low, with the internal pull-ups on. PEC11R, 24 pulses and 24 detents, one step per detent.
- **Accelerometer.** SC7A20H at 0x19. Same register map as the LSM303AGR accelerometer the Feather reads. Only WHO_AM_I (0x0F) differs: 0x11 instead of 0x33.
- **Magnetometer.** QMC5883P at 0x2C. Chip ID at 0x00 reads 0x80. Setup is 0x29 ← 0x06 (axis signs), 0x0B ← 0x08 (set/reset on, ±8 G), 0x0A ← 0xCD (normal mode, 200 Hz). X, Y, Z are at 0x01–0x06, LSB first, signed 16-bit.
- **GPS.** UART0 at 9600, receive only on GPIO1. The ATGM336H sends `$GNRMC`; any talker is accepted. A low on GPIO2 powers it, the inverse of the Feather's enable. GPIO3 is reset and is never driven high. GPIO0 stays an input so U1 does not feed the module through RXD.
- **Battery.** GPIO26 (ADC0) is half the cell. GPIO27 (ADC1) is USB present. Charge is 500 mA into 2000 mAh, not the Feather's 200 mA into 1200 mAh.
- **Haptics.** Motor is a high on GPIO10. Piezo is GPIO11, PWM slice 5 channel B, at the note's frequency. Recorded speech was tried on 2026-12-30 and taken out. A smooth recording could hardly be heard, and one made of sharp edges was loud but sounded like noise. The piezo is loud only near 4 kHz, so speech needs a speaker and an amplifier. Tones that slide up and down do work.
- **Store.** The 100 KB NVM blob goes in the top 128 KB of the 2 MB flash, written through the boot ROM. After an erase or a write the ROM leaves the flash in its slowest reading mode, one line at a twelfth of the clock, and the program runs from that flash. So `flash.rs` puts back the mode that the ROM found at startup.
- **Random.** The hardware TRNG, mixed with timer jitter in case it never fills.

Spare pins: GPIO23–25, GPIO28, GPIO29.

## First boot checks

The Rust pager image starts. The rest has not been confirmed one by one.

- [ ] It boots to the menu. Backlight on with a blank glass points at the clock switch.
- [ ] The encoder turns the right way. It uses the Feather's rotation table; swap A and B if it is reversed.
- [ ] The piezo plays. Silence points at the PWM registers, which were not checked against the datasheet.
- [ ] A changed setting survives a power cycle. A crash on the first save points at the boot ROM flash calls.
- [ ] Two units get different ids, which exercises the random numbers.
- [ ] A page goes out and comes back.

## After it boots

- [x] Check which way both sensors face, and find the magnetometer's offset. Done on one board on 2026-12-30, by the steps below. Each board may need its own offset.
- [ ] Check north outdoors. Turned to north and east, that board read 24° and 41° too low. The field was also about 0.45 G along the ground, stronger than the Earth's, so something nearby may have been pulling on it. `turned` stays 0, which is how the chip sits by its datasheet, until this is checked. The heading is on the wire test's second page.
- [ ] Force a sky wait on first boot so the receiver can take its first satellite fix.
- [ ] Check that the heading holds steady while the motor runs, and that the 400 ms wait after a vibe is still long enough.

## Calibrating the sensors

The wire test's third page does this. Press the knob twice to reach it. Run on the battery, in the case if there is one, and away from metal, magnets, speakers, and computers. Have a compass for north and east, and keep it a hand's width away.

| Step | What to do |
| --- | --- |
| 1 | Lay it flat, screen up, and press the knob |
| 2 | Stand it on its bottom edge and press |
| 3 | Stand it on its right edge and press |
| 4 | Lay it flat and turn it slowly through two full circles, then press. The two numbers stop growing once it has been all the way around |
| 5 | Lay it flat with the top edge toward north and press |
| 6 | Lay it flat with the top edge toward east and press |

After a press it waits a second, then reads for a second. If it moved, it asks again. Back undoes a step. The last page lists the readings:

| Row | Meaning |
| --- | --- |
| `FLAT`, `BOTTOM`, `RIGHT` | Tilt X, Y, Z in thousandths of a g, as the chip gives them. After `tilt_signs` in `SENSORS`, they should be about `0 0 1000`, `0 1000 0`, and `-1000 0 0` |
| `TURN` | The least and most compass X, then the least and most Y. The `offset` in `SENSORS` is minus the middle of each |
| `NORTH`, `EAST` | Compass X, Y, Z. With the offset added, they give `turned`, and `heading_axes`, which makes the heading rise clockwise |

The readings are lost when the power goes off. The first board read:

```
FLAT -35 -9 996
BOTTOM -14 -1001 -18
RIGHT 981 3 30
TURN -1881 1509 -2285 1058
NORTH 1326 -1293 -1907
EAST 938 663 -2032
```
