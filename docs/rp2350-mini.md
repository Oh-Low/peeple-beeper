# Compact board (alternative)

A second, smaller board for the same pager: **59 × 34 mm**, against 100 × 50 mm for the main board. That is 60 % less area. It lives in `hardware/rp2350-mini/` and shares no files with `hardware/rp2350/`.

**It has never been built.** The design-rule check, the electrical check, and the match between board and schematic are clean, but nobody has made one, and range, GPS, and compass are untested. Read [Before ordering](#before-ordering) first.

![Back](../hardware/rp2350-mini/back.png)
![Front](../hardware/rp2350-mini/front.png)

## Why 59 × 34

The screen glass is 43.5 × 33.6 mm and the knob needs a strip 14.2 mm wide beside it. Together that is the board. The electronics all fit behind the screen, so they no longer decide the size. Going smaller means a smaller screen or a smaller knob, not a tighter layout.

| Layout | Board | Verdict |
|---|---|---|
| One board, parts on the back | 59 × 34 mm | **Chosen** |
| Two stacked boards (mezzanine) | 44 × 34 mm, plus a 15 × 34 mm board for the controls | Same face, since the knob still sits beside the screen. Adds connectors, a second board, and about 4 mm of thickness |
| Knob below the screen | About 44 × 52 mm | More area, and the knob sits under the ribbon or the USB jack |
| Board smaller than the glass | Under 59 × 34 mm | The pager stays the same size, and the radio loses ground plane that it needs |

## What changed from the main board

Every part that is on both boards keeps its number. The new numbers are C41 and C42, two empty places for tuning the antenna. All connections to the processor are the same.

| Ref | Main board | Here | Order number |
|---|---|---|---|
| U4 | HT-RA62, 16 × 17 mm | Vollgo SX1262S915N0S1, 11.5 × 11.5 mm. Same radio chip | C22380762 |
| SW2 BACK | 5 mm reset-style button | Omron B3F-4050, 12 × 12 mm, made for fingers, takes a snap-on cap | C86707 |
| SW3, SW4 | TS-1187A | TS-1088, smaller. For the workbench only: the cell covers them | C720477 |
| J2 | PH 2.0 | Molex PicoBlade 1.25 mm, low enough to fit under the cell | C177225 |
| J4 | Pin header | Three pads | none |
| M1 | Motor on the board | Two pads for its wires | same motor |
| Resistors, small capacitors | 0805 and 0603 | 0402, and 0603 for the large values | [parts list](../hardware/rp2350-mini/fab/peeple-mini-bom.csv) |
| Layers | 2 | 4: parts, ground, 3.3 V, and wiring under the screen | |

Not from LCSC: the screen and its socket (BuyDisplay), the motor (LCSC's coin motor pages are gone), and the cell.

## Cost

Per pager at ten, without shipping. LCSC and JLCPCB prices from 30 December 2026.

| | Main | Compact |
|---|---:|---:|
| Parts | $20.88 | about $22.00 |
| Bare board | $0.50 | $1.40 |
| **Total** | **$21.38** | **about $23.40** |

The radio is most of the difference ($5.12 against $3.90). LCSC had 80 of them.

## Where things sit, and why

Left and right are as seen from the front.

| Part | Place | Reason |
|---|---|---|
| LoRa coil | Outside the left edge, lead bent to the pad | No copper or cell behind it |
| Radio | Bottom left | 9 mm of antenna track in all, on the layer next to solid ground |
| Compass | Top left | 51 mm from the motor pads, 43 mm from the knob, 34 mm from the power coil and the piezo |
| Screen socket J3 | Back, opening 7 mm below the top edge | The ribbon on our screens is short. See [the ribbon](#the-ribbon) |
| Processor | Between J3 and the USB jack | Next to the screen, radio, and USB lines it serves |
| GPS module and its jack | Top right | The antenna goes on its cable at the top of the case, flat to the sky, far from the coil |
| Motor | On its wires, against the right wall | As far from the compass as the case allows |
| Cell (10 × 34 × 50 mm) | Behind the board, pushed right | Leaves the left 9 mm clear for the coil and compass |
| USB-C, piezo, cell plug | Along the bottom | USB and the piezo need an opening. The cell plug sits 2 mm in, to clear a peg hole |

**Expect less LoRa range than the main board with the coil.** At 915 MHz an antenna like this wants about 82 mm of ground, and this board has 59 mm. The two boards should be compared outdoors. J6 takes an external antenna if the coil is not enough. C41, L2, and C42 let the coil be tuned.

The charger has less copper to shed heat, so charging may slow itself down more.

## Building it

Everything on the back can go on the hotplate in one pass with one stencil. Then solder SW1, SW2, and D3 on the front. 0402 parts are about 1 × 0.5 mm, much smaller than on the main board. The [assembly drawing](../hardware/rp2350-mini/fab/peeple-mini-assembly.pdf) names every part, because 28 numbers did not fit on the board.

1. Trim the pins of J1, AE1, SW1, and SW2 flush.
2. Lay the glass on 1 mm foam tape. The USB jack's pins come through beneath it. The two pegs on the back of the screen go into the two holes along the bottom.
3. Fold the ribbon over the top edge into J3 on the back. Let the spare length bow gently, and don't crease it.
4. Bridge Pad2 to Pad1 for the coil, or Pad2 to Pad3 for J6. Never both.
5. Leave C41 and C42 empty.

There are no screw holes. The knob's nut and the case hold the board. The pager comes to roughly 72 × 40 × 23 mm, estimated, not drawn.

## The ribbon

The datasheet says 26.88 mm. The screens we have measure **23.5 mm**, so the board is laid out for that.

| | Length |
|---|---:|
| Around the top edge and into J3, with a round bend | about 18 mm |
| Ribbon | 23.5 mm |
| **Spare** | **about 6 mm** |

The path is worked out from drawings: 1 mm foam, a 1.6 mm board, and 3 mm of ribbon inside J3. The first layout had J3 8.5 mm lower and needed about 26 mm, so its ribbon would not have reached. A slot through the board there would have left only about 1 mm spare, and it would have cut through the processor's tracks.

Parts under the ribbon are all about 1 mm tall. The spare length bows out past the top edge or over those parts, so leave a few millimetres there in the case.

## Firmware

The main board's firmware will not work here as it is. It needs its own board entry:

- **Radio clock.** Remove the `0x97` command in `board/src/radio.rs`. The HT-RA62 needs it, but this radio has a plain crystal.
- **Compass and tilt.** Both chips are on the back, so left and right are mirrored for them. Change `tilt_signs` and `heading_axes`, then measure `offset` again.

The screen keeps its orientation.

## Before ordering

1. Print page 2 of the [assembly drawing](../hardware/rp2350-mini/fab/peeple-mini-assembly.pdf) at 100 %. Lay the real radio, GPS module, BACK button, and screen on it, and check that the screen's pegs land on the two holes. The radio footprint is drawn from the maker's datasheet and has not met a real module.
2. Fold a real screen's ribbon around the edge of something 2.6 mm thick, which is the board plus foam. The tip must reach at least 11 mm down the back.
3. Give the cells a PicoBlade plug, or an adapter. They come with PH 2.0. Pin 1 is +.
4. Find or print a cap for BACK. LCSC lists Omron's but has none.

Order four layers, 1.6 mm, from [peeple-mini-gerbers.zip](../hardware/rp2350-mini/fab/peeple-mini-gerbers.zip). The layer order is F, 3V3, GND, B.
