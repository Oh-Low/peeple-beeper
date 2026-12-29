# Feather nRF52840 breadboard

Peeple Beeper is aimed at a pocket pager: an **nRF52840-class MCU**, an **SX1262 LoRa radio**, a **128×64 1-bit FSTN LCD** with an ST7567-style page buffer, a **rotary encoder** plus **back** button, **vibe** and **beep**, a **PA1616S GPS**, an **LSM303AGR** accelerometer and magnetometer, a **battery**, and a **~100 KB persistent store** for identity, contacts, canned favorites, inbox, and outbox. This guide is about the hardware. What the pager does with it is in the [master document](master-document.md).

---

## Device in one paragraph

A beeper is a one-handed, low-bitrate messenger: short canned pages over LoRa, a tiny 1-bit screen, and a contact book that survives power-off. The MCU runs UI, crypto, and the app-layer air protocol; the SX1262 is a clear pipe for ≤128-byte frames, not Wi-Fi or BLE mesh. Encoder detents and a back edge drive menus; whisper (minimum TX on a real nRF) plus a **−45 dBm** pairing gate keep Add-contact local. The 100 KB NVM partition is a mailbox budget, not the whole nRF flash. The breadboard runs this firmware. Pairing transmits at −9 dBm. A page transmits at +14 dBm. The desktop bench is still host panes linked by a fake air interface.

---

## Block diagram

Logical connections only. Buses, GPIOs, and regulators are not in the repo.

```mermaid
flowchart LR
  MCU["nRF52840 Feather<br/>runs the pager"]
  MCU --- RADIO["SX1262 LoRa"]
  MCU --- LCD["128×64 FSTN LCD<br/>ST7567-style 1024 B buffer"]
  MCU --- ENC["Rotary encoder<br/>turn + press"]
  MCU --- BACK["Back button"]
  MCU --- VIBE["Vibe"]
  MCU --- BEEP["Beep"]
  MCU --- NVM["~100 KB NVM partition<br/>identity / contacts / inbox / outbox / canned"]
  MCU --- GPS["PA1616S GPS<br/>UART NMEA"]
  MCU --- HDG["LSM303AGR<br/>level check + coarse heading"]
```

What the pager needs from any machine is the `Hal` trait in [`core/src/hal.rs`](../core/src/hal.rs). The parts below are driven by [`board/`](../board/src/lib.rs), which both boards share. The Feather's pins and chip are in [`feather/`](../feather/src/lib.rs). See [architecture](architecture.md).

---

## Peripherals

### nRF52840-class MCU

**Role.** Cortex-M4, BLE-capable SoC with enough on-chip flash and RAM for a small UI plus a 100 KB user NVM partition. `feather/` is the code that is particular to it. BLE is a property of the silicon, not of this product: paging and pairing go over LoRa. SHA-256, menu drawing, and 128-byte frames are all software; the chip class is chosen because that workload plus a dedicated store partition fits without an application processor.

The Feather image occupies flash `0x26000`–`0xDA000`. The store is the internal flash from `0xDA000` to `0xF4000`, under the UF2 bootloader. Sleep and the nRF 2.4 GHz radio are unused.

### SX1262 LoRa radio

**Role.** Longer-range, low-bitrate pager mesh. Wi-Fi would need infrastructure and more power; BLE’s range and topology are the wrong fit for a neighborhood page flood. The app protocol (pairing, PAGE/ACK, crypto, relay) is independent of PHY: LoRa is a clear pipe. Max raw frame is **128 bytes** (`RAW_FRAME_MAX`). CAD/LBT and collision handling are not implemented.

**Bench.** Units sit on an **east/north foot grid**, in [`sim/src/field.rs`](../sim/src/field.rs). One can hear another only if the straight-line distance is under 100 ft. Strength is **−30 dBm** at 0 ft, falling **60 dB** evenly across that span. The pager itself has **no strength limit** for pages. There are no collisions and no transmission time, and a unit does not hear itself. Units start at east 0 / 75 / 150, north 0, so A reaches C only through B.

On the Feather, **D12** is the SX1262 **NRESET** and nothing else. It is pulsed once at startup and then left high. The module's 32 MHz clock is a TCXO powered from DIO3 at 1.8 V, and that clock takes 10 ms to start. The setup commands are in [`board/src/radio.rs`](../board/src/radio.rs): 915 MHz, SF7, 125 kHz, coding rate 4/5, 64-symbol preamble. The radio always listens between sends. Pairing uses −9 dBm and everything else +21 dBm. The pager does not check for other traffic before it sends.

### 128×64 1-bit FSTN LCD (ST7567-style)

**Role.** Cheap pager look: eight pages of 128 columns, one bit per pixel. The picture is **1024 bytes**. It is sent to the glass as it is.

The breadboard glass is the BuyDisplay ERM12864 with an ST7567. `board/src/lcd.rs` uses bias `0xA2`, ratio `0x22`, and electronic volume `0x34`. That contrast reads straight on. The backlight switch is a PN2222 on **D13**. The internal pull-up holds the light on. Driving **D13** low turns it off. Settings stores off, 30 seconds, 1 minute, 5 minutes, or on. On stays lit. Off stays dark. A time turns the light off after that long with no touch, and a touch or an alert turns it back on.

### Rotary encoder

**Role.** One-handed menu UI: one detent per row, shaft click for Select, including the on-screen keyboard. The pager never sees the two contacts, only finished clicks.

**Pins.** **D6** and **D9** are the two rotation contacts. **A3** is the shaft switch. All three are active low. The nRF52840 internal pull-up holds each one. The prototype has no external resistor on these pins. They are read a thousand times a second, and clicks wait in a queue.

**TBD.** Encoder model, pulses per revolution, detent count, and debounce.

### Back button

**Role.** Escape one screen (and abort pairing on the ADD screen). Separate from the encoder shaft so you can always leave without rotating.

**Pins.** **A4** is active low. The nRF52840 internal pull-up holds it. The prototype has no external resistor on this pin. One press is reported once.

**TBD.** Debounce.

### Vibe and beep

**Role.** Haptic and audio alerts: new page, pairing start/complete, canned save, and settings vibe and beep testers.

**Pins.** The PS1240 sits on **D2** through 100 Ω. A steady level is silent, so the pin toggles at the note's frequency for the requested time. Beep is B7. Tone plays a named note on the same pin, and this board picks the frequency. **D2** is NFC2 until the user-information bit that hands it to GPIO is clear. **A5** drives the motor switch and is held low, so the motor is off until a vibe. High runs it for the requested time. Heading reads that same deadline and hides the arrow while it is running.

### Battery

**Role.** Status line on the home menu. A percent, and while USB power is present a rough time until the cell is full.

**Pins.** The Feather already divides the pack onto **A6** (`P0.29`) with two 100 kΩ resistors, so the pin sees half the cell. No extra wire. The pager reads that pin once a second from its main loop. Full scale at the pin is 3.6 V, then doubled. A ring of 30 readings drops the lowest and highest tenth and averages the rest before the percent lookup. Until the ring is full the percent tracks that average. After that, on the pack the percent only falls. While the VBUS bit is set and the average is at least 3000 mV it only rises, and the minutes until full are recomputed from that percent. Below 3000 mV the reading is not a pack. USB power is the VBUS bit in the power controller. The pack in the assembly guide is 1200 mAh, and the Feather charger is 200 mA, so the time is remaining capacity divided by that rate. The charger holds the cell above its rested voltage, so the percent reads high and the time runs short. The pager's own draw makes the real charge a bit slower still.

### PA1616S GPS (Adafruit Ultimate GPS breakout)

**Role.** On-demand locate. A paired beeper asks. Open tracking turns the receiver on and, after 7 seconds, replies with a lock from that wait or the last fix it stored, plus the hour and minute of that fix. Ask keeps the receiver on until Allow, then replies the same way. The screen shows distance and bearing, not a map. **EN** stays high until a fix is stored. Driving it low before that resets the search, so the fix LED stays dark and a locate answers with no sky. After a fix, about every **30 minutes** firmware drives **EN** high, listens up to **60 seconds**, and drives **EN** low again. No sky during that later listen keeps the previous fix. The first listen starts at boot. The module’s 10 Hz rate is unused. The default 1 Hz NMEA stream is enough.

**Pins.** Already in [prototype assembly](breadboard-assembly.md): GPS **TX** to Feather **RX**, GPS **RX** to Feather **TX**, **EN** to **D5**, **VIN** and **GND** to the 3.3 V rails. **PPS** is unwired. **D5** is the enable so firmware can shut the receiver off; the breakout's pull-up keeps it on until that pin goes low. The CR1220 only keeps the almanac. **SCL** is the compass clock, not the GPS enable.

No PMTK command is sent. The module stays at its default 1 Hz stream.

### LSM303AGR heading

**Role.** An 8-way heading while the pager is held roughly level, and a warning when it is not. The budget is about **40°**. The accelerometer is the level check: about **1 g** on the down axis means flat and still. Tip past about **20°** and the screen says `hold flat`. A reading that is not about 1 g, or a running vibration motor, and the screen says `hold still`. Both can show at once. Once the unit stays flat and still, the screen says `do not move` for **400 ms**, then draws the 8-way arrow. The magnetometer supplies north only in that window. There is no gyroscope and no on-chip tilt fusion. The GPS gives position, and a course only when the unit is moving. `hal_t` `heading` returns tilt, stillness, whether the motor is running, and degrees clockwise from north.

**Pins.** [Prototype assembly](breadboard-assembly.md): **SDA** and **SCL** to the Feather pins of those names, **VIN** and **GND** to the 3.3 V rails. The compass pin labeled **3Vo** (regulator output beside **VIN**), plus **IA1**, **IA2**, **INTM**, **CSA**, and **CSM**, stay empty. **CSA** and **CSM** left open keep both sensors on I2C. The beep is on **D2**. **D12** is the radio reset only. The prototype part is the Adafruit LSM303AGR breakout. A later board uses the bare **LSM303AGRTR** in its 2×2 mm LGA-12, not this breakout.

**Field.** The vibration motor is a permanent magnet. Sleeping it removes the current, not the magnet. The compass sits at the far end of the breadboard from the motor and the 915 MHz antenna. On this breadboard +X reads about −150 facing north and about −400 facing south, and +Y reads about +60 facing north and about −150 facing south. The heading adds 275 to X and 45 to Y before the angle. Aimed east, that angle sat about 21° south of due east, so 21° is subtracted. Ignore heading while the motor is running.

**Bus.** I2C. The Adafruit breakout answers at `0x19` (accelerometer) and `0x1E` (magnetometer). It is an ordinary I2C slave. The screen, buttons, radio SPI, and GPS UART are not on this bus. There is no compass reset pin. A stuck data line is a power cycle.

`board/src/motion.rs` reads the LSM303AGR on I2C. A custom board must strap the accelerometer address the same way the breakout does (`0x19`) and fit the datasheet capacitor on **C1**.

### 100 KB NVM partition

**Role.** Survive power-off with the pager's id (8 bytes), display name, up to **256** contacts (each with a 16-byte session key), up to **16** saved canned strings, and up to **256** inbox plus **256** outbox rows. That is a mailbox budget: a full inbox/outbox is tens of kilobytes; contacts add more; the snapshot must still fit in **100 KB**. Encode drops oldest inbox, then outbox, if a save would overflow. Firmware image, bootloader, and radio calibration stay outside this partition — the HAL does not expose the rest of nRF flash.

On the Feather the store is internal flash at `0xDA000` through `0xF4000`. A save erases only the 4 KB pages the new image spans, writes the payload, then the length, then the magic. There is no wear leveling.

---

## Power and pairing proximity

Whisper exists so two people can pair by standing close without advertising a HELLO across the whole pager range.

Pairing transmits at **−9 dBm** instead of +21 dBm, and ignores anything weaker than **−45 dBm**. Pages have no such limit: whatever the radio hears is accepted.

On the **bench**, strength depends only on distance. It crosses −45 dBm at 25 ft, so pairing stops there even though pages still work out to 100 ft.

Battery math, sleep current, and TX current vs whisper are not in the repo.

---

## Related docs

- [Master document](master-document.md): what the pager does, and the radio protocol
- [Architecture](architecture.md): where the code is
- [Prototype assembly](breadboard-assembly.md): breadboard pin map
