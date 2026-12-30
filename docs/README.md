# Docs

The RP2350 board (v3) is the current board. It has a layout and one hand-built unit, and [it needs a last check before another order](rp2350-bringup.md#do-not-order-this-layout-yet). The ESP32-S3 board (v2) it replaces still has its layout and fab package.

| Doc | What it is |
|---|---|
| [master-document.md](master-document.md) | Every feature and how it behaves, with no code. Start here |
| [architecture.md](architecture.md) | Where the code is, and the rules that are easy to break |
| [feather.md](feather.md) | Feather nRF52840 breadboard. Firmware is `make feather` |
| [breadboard-assembly.md](breadboard-assembly.md) | Wire that breadboard, then `make flash-feather-wire-test` and `make flash-feather` |
| [feather-carrier.md](feather-carrier.md) | The same breadboard as a carrier schematic |
| [rp2350-bom.md](rp2350-bom.md) | RP2350 (v3) parts list, and what it saves over v2 |
| [rp2350-shopping-list.md](rp2350-shopping-list.md) | What to buy for ten boards, with links and cart totals |
| [rp2350-connections.md](rp2350-connections.md) | Nets on `hardware/rp2350/peeple.kicad_sch` |
| [rp2350-bringup.md](rp2350-bringup.md) | Hand assembly, first power, the firmware image, and what is still open |
| [rp2350-mini.md](rp2350-mini.md) | A smaller alternative board, 59 × 34 mm. Never built |
| [rp2350-datasheets/](rp2350-datasheets/) | PDFs for parts new in v3 |
| [esp32-bom.md](esp32-bom.md) | ESP32-S3 (v2) parts list |
| [esp32-connections.md](esp32-connections.md) | Nets on `hardware/esp32/peeple.kicad_sch` |
| [esp32-fab.md](esp32-fab.md) | What to upload for the v2 layout |
| [esp32-bringup.md](esp32-bringup.md) | Compass and first-sky work that waited for that board |
| [esp32-datasheets/](esp32-datasheets/) | PDFs for the ESP32 board. v3 links here for the parts it kept |
| [../art/layouts/](../art/layouts/) | Screen pictures. Behavior is in the master document |
