# Architecture

What the pager does is in the [master document](master-document.md). This is where the code for it lives.

## The parts

Each folder is a crate. An arrow means "uses".

```
feather ─┐                    ┌─ parity ── the C version, from git history
         ├─► board ─► core ◄──┤
rp2350 ──┘                    └─ sim ◄── bench
   └────────► chip
```

| Folder | What it is |
|---|---|
| `core/` | The whole pager: screens, radio protocol, messages, games, and what is saved. It knows no machine, needs no operating system, and has no `unsafe` code |
| `board/` | Drivers for the parts both boards have: screen, radio, sensors, battery, knob, sounds, and saves. Also the wire test. No `unsafe` code |
| `feather/`, `rp2350/` | One chip each: its pins, clocks, and registers |
| `chip/` | Startup and register access for both ARM chips |
| `sim/` | Pagers in memory, on a field where distance matters |
| `bench/` | The desktop window over `sim` |
| `parity/` | Runs this pager and the C one side by side |
| `tools/art`, `tools/uf2` | Turn PNG pictures into `core/src/art.rs`, and a built program into a file for a board |

Nothing here uses a crate from outside the project. The bench needs SDL2 to be installed.

## One pager, many machines

`core` asks for everything through the `Hal` trait in `core/src/hal.rs`: the screen, the knob, the radio, the time, and so on. There are two implementations.

- `sim::Machine` answers from memory. The tests, the bench, and `parity` use it.
- `board::Board` answers with real parts. It reaches the chip through a second, smaller trait, `Port` in `board/src/port.rs`: set this pin, read that one, erase this piece of flash. `feather` and `rp2350` each implement `Port`. The tests do too, in `board/src/fake.rs`, with parts that answer on their pins.

So a new board with the same parts needs one new crate like `rp2350/`. A board with a different screen or radio also needs a driver in `board/`.

## Inside `core`

| File | What it holds |
|---|---|
| `beeper.rs` | The pager, and one step of it |
| `radio/` | Frames, encryption, pairing, messages, relaying, and locating. `radio/frames.rs` has the layout of every frame |
| `ui/` | The screens. `ui/mod.rs` has the list of them and moves between them |
| `games/` | The pond, Fishing, Farming, Speed Lock, and Music |
| `store.rs` | The saved format, and reading every older one |
| `contacts.rs`, `gps.rs`, `motion.rs` | Contacts and quick messages, GPS sentences and distances, and steps and which edge is up |
| `canvas.rs`, `font.rs`, `art.rs`, `sketches.rs` | Drawing |

One step (`Beeper::tick`) never waits. The board calls it over and over.

## Rules that are easy to break

- **Every screen outside the games is drawn at two sizes**, 128 × 64 and 64 × 128. Use `c.width()`, `c.height()`, and `c.is_tall()`, and make a second canvas with the same edge up. `Canvas` turns the dots by itself.
- **The order of the Beeple** in `core/src/mascots.rs` is sent over the radio and saved. Add new ones at the end.
- **The saved format** has a version number in `store.rs`. Old versions must still load.
- **Frame layouts** must match on every pager. The C version can still talk to this one.
- **Radio preamble** in `board/src/radio.rs` must be at least as long on a listening pager as on a sending one.
- **The stack** on the Feather is about 60 KB, because the pager's data takes 189 of its 256 KB. Do not build a `Link` or `Ui` in a local variable. `sim/tests/stack.rs` checks this.
- **Restarting the RP2350 for an update** happens between turns of the main loop. In the middle of a save it would lose everything that was saved. See `restart_if_asked` in `rp2350/src/lib.rs`.
- **Code that writes the RP2350's flash** runs from RAM, and may not call anything that is in flash. See `rp2350/src/flash.rs`.

## Tests

| Command | What it checks |
|---|---|
| `make test` | The pager, several pagers together, the drivers against fake parts, stack use, and the tools |
| `make compare` | The same random input to this pager and the C one, comparing every screen, sound, and saved byte. It leaves out ringtones, the look of Fishing, its opening page, and its calmer fish, the look of the main menu, the Peeple menu, Settings, and the song maker, the frame around the time, Starlina, Speed Lock, and the smaller pictures of the Beeple, which came later. `SEED`, `RUNS`, and `STEPS` change how much |
| `make check` | Lints |

`parity` builds the C version from commit `4b3aea4` in this repository's history, so it needs a full clone and a C compiler. When this pager is meant to behave differently from then on, `parity` has done its job and can be removed.

Nothing tests `feather/`, `rp2350/`, or `chip/` except running them on a board.
