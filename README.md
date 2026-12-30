# PEEPLE BEEPER

A 128×64 LoRa pager, in Rust. One program runs in a desktop window, on the Feather nRF52840 breadboard, and on the RP2350 board (v3, `hardware/rp2350`).

This is a rewrite of the C version. It uses the same radio protocol, so the two can page each other. It reads the C version's saved data, so a board keeps its contacts when it changes over. The C version cannot read data saved by this one.

**It has not been run on either board yet.** Start with the wire test.

- [docs/master-document.md](docs/master-document.md): every feature and how it behaves
- [docs/architecture.md](docs/architecture.md): where the code for it is
- [docs/README.md](docs/README.md): everything else, including the boards

## Build

```
make run                      # the desktop bench
make test
make compare                  # side by side with the C version
make targets                  # once, before building for a board: downloads two Rust targets
make rp2350                   # build/rp2350-pager.uf2
make rp2350-wire-test         # build/rp2350-wire-test.uf2
make feather                  # build/feather-pager.uf2
make feather-wire-test        # build/feather-wire-test.uf2
```

Put `flash-` in front of any of the last four to also copy it to a board.

- **RP2350:** plug it into a Mac. The command restarts the pager for the update by itself. If it finds no pager, as with firmware from before 2026-12-30, hold BOOTSEL (SW3) and tap RESET (SW4), then run it again.
- **Feather:** double-tap the reset button. A drive named `FTHR840BOOT` appears.

The RP2350 layout can be ordered. [Read this first](docs/rp2350-bringup.md#before-ordering).

## Bench

Install SDL2, then `make run`. On macOS you can also double-click `peeple-emu.command`.

```
brew install sdl2 pkg-config                      # macOS
sudo apt install libsdl2-dev pkg-config           # Debian / Ubuntu
sudo dnf install SDL2-devel pkgconf-pkg-config    # Fedora
```

It opens with three pagers in a line, 75 ft apart. Radio range is just under 100 ft, so A reaches C only through B.

- Click a screen to focus that pager. Scroll or drag on it to turn the knob, and click to press.
- **j / k** or the arrow keys turn the knob, **Enter** or **Space** presses, and **Esc** is Back. Typing works on the keyboard screen. The arrow keys tip the pager while a fish is being fought.
- **N / W / E / S** under a pager move it 5 ft, or 25 with Shift. North is up.
- **flat** or **tipped**, **still** or **moving**, and **sky** or **no sky** set what its sensors say. **heading** turns it 15°, or 45 with Shift.
- **+ add** and **- remove** go up to 16 pagers.

Each pager is saved in the `Peeple/Beeper Rust` folder of your user's application data, apart from the C bench's saves.

## Art

```
cargo run -p art -- --write badge.png      # adds BADGE to core/src/art.rs, or replaces it
cargo run -p art -- --write --mascots      # all the Beeple, 60 x 60, from art/mascots/
```

`make preview` packs an editor extension that shows `core/src/art.rs` as pictures.

## Pair two pagers

1. Settings → Display name on each.
2. Add on both, and hold them together.
3. Compose → their name → a message.
