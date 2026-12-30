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
| Screen socket J3 | Back, just below a 16.7 × 4 mm slot | The ribbon goes through the slot, because it is short on our screens. See [the ribbon](#the-ribbon) |
| Processor | Between J3 and the USB jack | Next to the screen, radio, and USB lines it serves |
| GPS module and its jack | Top right | The antenna goes on its cable at the top of the case, flat to the sky, far from the coil |
| Motor | On its wires, in the right wall beside BACK | As far from the compass as the case allows |
| Cell (10 × 34 × 50 mm) | Behind the board, pushed right | Leaves the left 9 mm clear for the coil and compass |
| USB-C, piezo, cell plug | Along the bottom | USB and the piezo need an opening. The cell plug sits 2 mm in, to clear a peg hole |

**Expect less LoRa range than the main board with the coil.** At 915 MHz an antenna like this wants about 82 mm of ground, and this board has 59 mm. The two boards should be compared outdoors. J6 takes an external antenna if the coil is not enough. C41, L2, and C42 let the coil be tuned.

The charger has less copper to shed heat, so charging may slow itself down more.

## Building it

Everything on the back can go on the hotplate in one pass with one stencil. Then solder SW1, SW2, and D3 on the front. 0402 parts are about 1 × 0.5 mm, much smaller than on the main board. The [assembly drawing](../hardware/rp2350-mini/fab/peeple-mini-assembly.pdf) names every part, because 30 numbers did not fit on the board.

1. Trim the pins of J1, AE1, SW1, and SW2 flush.
2. Cut the two pegs on the back of the screen flush, unless the screen sits level with the board. Only there do they meet the two holes along the bottom. They are 0.2 mm taller than the foam.
3. Smooth the edges of the slot. Put 1 mm foam tape on the front, but leave a 17 mm wide gap from the top edge down past the slot, for the ribbon. Fold the ribbon back behind the glass, pass its end through the slot, and push it into J3 on the back. Then stick the glass down. Don't crease the ribbon.
4. Bridge Pad2 to Pad1 for the coil, or Pad2 to Pad3 for J6. Never both.
5. Leave C41 and C42 empty.

There are no screw holes. The knob's nut and the [case](#the-case) hold the board.

## The case

The case is in `Cases/Compact/`, in the style of Beeper2: rolled edges, and the knob set into a well that is open on the right so a thumb can roll it from the side. **71.4 × 45.6 × 33.3 mm**, and the knob stands 5.3 mm above that. It has never been printed.

![Closed](../Cases/Compact/closed.png)
![Thumb side](../Cases/Compact/thumb-side.png)
![Parts](../Cases/Compact/parts.png)

| File | What it is |
|---|---|
| `Compact case.sc` | The SolidCraft design |
| `Compact case print plate.3mf` | All four parts, turned the right way up for printing. The front needs supports inside |
| `Front.stl`, `Back.stl`, `Knob.stl`, `BACK cap.stl` | The same parts, one per file |
| `Compact case.step` | All four, in their closed positions |

**The knob's shaft has to be cut to 13 mm**, measured from the top of the knob's metal body. The board's part (PEC11R-4220F-S0024) has a 20 mm shaft, so 7 mm comes off, and the knob then grips only 3 mm of the shaft's flat. The 15 mm version (PEC11R-4215F-S0024) is the better choice: 2 mm comes off and the knob grips 5 mm. Set `flat_at` to 8 for that one.

**The window is in the middle of the case, top to bottom.** That puts the screen 5.3 mm higher than the board, so its glass hangs 5.1 mm past the board's top edge. The slot in the board makes the ribbon long enough for that. Line the glass up with the window by eye when you stick it down.

The screen end is 26.8 mm thick. The knob end is 6.5 mm thicker, to surround the knob.

| Where | What goes there |
|---|---|
| Above the knob | GPS antenna between two ribs, face against the top wall. Hold it with foam |
| Right wall, beside BACK | Motor, on edge in a round pocket. 55 mm from the compass. Run its wires over the board's top edge |
| Left of the board | LoRa coil, resting on two ribs |
| Behind the board, right | Cell, in a bay 10.8 mm deep |
| Bottom | USB-C opening wide enough for the plug's body, and four sound slots |

**To assemble:**

1. Cut the knob's shaft before the board goes in. Keep the filings off the board.
2. Drop the BACK cap into the front, flange inside. Push the motor into its pocket.
3. Fit the GPS antenna, then lower the board in from behind, with the knob's shaft through its hole.
4. Do up the knob's washer and nut from inside the well. Push the knob on.
5. Lay the cell in the back and plug in the cell, motor, and GPS cables.
6. Hook the two catches on the right wall, then close it with two M2 × 10 screws from behind, both on the left. **Use brass or nylon, not steel.** The top one is about 15 mm from the compass.

**Sizes to change in the design** are named parameters: `enc_h` (knob body height; below 6.1 the BACK cap's flange has to be thinner too), `shaft` (shaft length after cutting), `flat_at` (where the shaft's flat starts), `shoulder` (how far the knob end rises), `cell_t` (cell bay depth), `part_h` (room behind the board), and `screen_top`.

**Check before trusting it:**

- The GPS antenna's slot assumes 8 × 8 × 6.5 mm. LCSC gives only the length and height.
- The knob body is 6.5 mm in the Bourns datasheet. KiCad's 3D model shows a different, shorter knob, so go by the part.
- The cell needs room to swell. Measure yours: the bay leaves 0.8 mm over a 10 mm cell. It fits a 34 × 50 mm cell with little to spare.
- The motor pocket is a close fit for a 10 × 2.7 mm motor, and the wall over it is under 1 mm at its thinnest.

## The ribbon

The datasheet says 26.88 mm. The screens we have measure **23.5 mm**, so the board is laid out for that.

| | Screen level with the board | In the case, 5.3 mm higher |
|---|---:|---:|
| Back behind the glass, through the slot, and into J3 | about 14 mm | about 19.5 mm |
| Ribbon | 23.5 mm | 23.5 mm |
| **Spare** | **about 9 mm** | **about 4 mm** |

The path is worked out from drawings: 1 mm foam, a 1.6 mm board, and 3 mm of ribbon inside J3. Around the top edge instead of through the slot, it would take about 4 mm more, and the case would leave almost nothing spare.

The end of the ribbon is stiff for 5 mm, and 3 mm of that goes into J3. Q1, Q2, and R10 used to sit where it lies while you push it in, so they moved. The spare length bows out above the glass or behind the slot.

## Firmware

The main board's firmware will not work here as it is. It needs its own board entry:

- **Radio clock.** Remove the `0x97` command in `board/src/radio.rs`. The HT-RA62 needs it, but this radio has a plain crystal.
- **Compass and tilt.** Both chips are on the back, so left and right are mirrored for them. Change `tilt_signs` and `heading_axes`, then measure `offset` again.

The screen keeps its orientation.

## Before ordering

1. Print page 2 of the [assembly drawing](../hardware/rp2350-mini/fab/peeple-mini-assembly.pdf) at 100 %. Lay the real radio, GPS module, BACK button, and screen on it, and check that the end of the ribbon fits through the slot. The radio footprint is drawn from the maker's datasheet and has not met a real module.
2. Fold a real screen's ribbon back behind its own glass, with a round bend. For the case, the tip must reach at least 17 mm down from the glass's ribbon edge. It should reach about 20.
3. Give the cells a PicoBlade plug, or an adapter. They come with PH 2.0. Pin 1 is +.
4. Find or print a cap for BACK. LCSC lists Omron's but has none.

Order four layers, 1.6 mm, from [peeple-mini-gerbers.zip](../hardware/rp2350-mini/fab/peeple-mini-gerbers.zip). The layer order is F, 3V3, GND, B.
