# Firmware app (pager UI)

How one beeper looks and behaves: screens, knob, inbox/outbox, pairing UX, identity, canned messages, local timestamps, and the NVM blob.

Wire bytes, HELLO/PAGE crypto, and retry timing live in [radio-protocol.md](radio-protocol.md). Pins, radio, and the LCD hardware live in [hardware.md](feather.md). The HAL contract is [hal.md](hal.md). How firmware sits next to the host emulator is [architecture.md](architecture.md).

This is the document to read before you change a menu row, list drawing, or what gets saved.

---

## What “firmware” means here

`firmware/src` is a **C pager application** that talks only to `hal_t` (`hal/hal.h`). It is the product logic. A board port implements the same HAL; it does not keep a second UI.

Firmware must not include the emulator. Pairing and paging use `radio_send_raw` / `radio_poll_raw`.

One device is a `beeper_t` (`firmware/src/beeper.c`): identity, contacts, pair session, page radio, pager UI. `beeper_tick` is the whole frame.

---

## Boot

Every tick until NVM has been read, then every tick after:

1. **`store_load`** — one-shot. Blob into identity, contacts, canned favorites, inbox, outbox. Empty or corrupt store → empty RAM.
2. **`identity_load_or_create`** — if `node_id` is still null, invent 8 random bytes. Display name may still be empty (HELLO then uses the last four hex of the id).
3. **Pair *or* page** — if Add-contact is live, only `pair_tick`. Otherwise `beeper_sessions_tick` (RX, origin retry, relays). A successful pair that grew the book jumps UI to the menu.
4. **`screen_poll_send`** — radio status `delivered` / `failed` updates the matching outbox row.
5. **Input** — skipped on a tick that just received a page (alert holds; encoder/back stay queued).
6. **`screen_render`** — draw 128×64, copy to the HAL buffer, flush if pixels changed.
7. **`store_sync`** — encode RAM; save only if the blob hash changed.

UI always starts on **menu**. Contacts, canned, inbox, and outbox are already in RAM before the first paint of a restored device.

---

## Walkthrough: canned page and a receipt

Assume two units already paired (see [Pairing UX](#pairing-ux-vs-protocol)).

**Send**

1. Menu → **Compose** (knob to the row, shaft **press**). Empty book shows `pair first`.
2. Contact column: press a name. That sets `compose_dest` and moves the highlight to the message column.
3. Message column: hearted favorites (newest first), stock lines (`On my way`, `Running late`, …), then **Custom** at the bottom. Press a stock line.
4. `send_page` starts radio TX, inserts an outbox row at index 0 (`status: sending`, local sent HH:MM, ack clocks `CLOCK_NONE`), and opens **Sending**: the contact name, `SEARCHING`, and your current Beeple on the right. That screen stays up until the attempt's first wait elapses (`ATTEMPT_PAGE_FAST_MS`, 10 seconds), then changes to **Retry** while the radio keeps its full attempt schedule. An ACK still opens **Success**. Back leaves Sending or Retry for Outbox. Menu Outbox shows `Outbox (*)` while the radio is busy.

**Receipt**

5. Dest decrypts, ACKs. Origin `beeper_sessions_tick` sets radio `delivered`. Next `screen_poll_send` marks the first `sending` outbox row **sent**, stamps **ack** HH:MM from `hal->clock`, and (unless you are pairing, editing text, or looking at a message or tracking notice) opens **Success**: `BEEP` / `SUCCESS!`, with your current Beeple on the right.
6. Press or Back returns to Outbox. Open the row: the sent date and time under the title, and `delivered HH:MM` with the strength at the bottom.

**No receipt**

**Retry** (`CAN'T FIND` / `WILL TRY` / `AGAIN!`) replaces Searching after about 10 seconds. The radio is still sending. Press or Back returns to Outbox. After nine TX attempts (see protocol doc), the row becomes **failed**. Press on a failed list row or on the detail sends it again under the same message id: row moved to the front, ack clocks cleared to `--:--`, and the Sending screen opens again.

**Taking over and cancelling.** Sending anything while a message is still being tried stops that one and marks its row **failed**. To stop a message yourself, open its row in the Outbox and press (`try 2/9  press to cancel`). Back only leaves the screen; the radio keeps trying. Failed-on-boot rows are the same (in-flight TX is not restored).

**Read an incoming page**

`screen_on_page` inserts the inbox row at index 0, vibes 250 ms, beeps 80 ms, flashes the full LCD ~400 ms, and opens **New beep**: slanted `NEW BEEP` bar, the sender and received time, the message wrapped on the left, and the sender's Beeple in the right half. A sender with no Beeple yet keeps the spider. The index arrives inside the sealed page and is saved on that contact. Pairing also carries it. Press opens the full **read** (from, date, time, body, RSSI), and press or Back leaves it. Back on New beep clears it without opening it. The message is in the Inbox either way.

**Fishing.** `fishing.c` waits for a bite, and a press during the bite hooks the fish. `pond.c` is the fight: tipping the pager moves the crosshair, the way it was held at the hook counts as level, and the bar takes about 5 seconds on the fish to fill and 10 off it to empty. An empty bar costs nothing. A full bar drops in the catch with its weight. A press fishes again, and Back leaves. The ripples are only for looks, and they keep clear of the fish. The backlight stays on through the fight. Catches are not saved.

Each fish is one row in `KINDS` in `pond.c`: a movement function, a speed, a weight range, and its small and large art. A movement function sets the fish's velocity every 20 ms, and the pond moves it and keeps it inside. Art comes from `tools/png_to_art.py`, facing right. A row without art draws a stand-in shape. The kind is picked at random, with every row equally likely.

**Farming.** `farming.c`. The plane stays at the left and the ground scrolls under it. The knob flies it, clockwise for lower, four pixels a click. A press drops the hook, which comes back up by itself, and every carrot top it touches is a point. It only reaches the ground from the lower half of the screen. A flight starts at 45 pixels a second and builds to 90 over a minute and a half. Touching anything else with the plane ends the flight and leaves the score up. A UFO comes in after about 8 seconds and again every so often. It follows the plane's height, lights up for almost half a second, and fires where it is pointing, three to five times before it leaves. The hook passes through things. A press flies again, and Back leaves. Scores are not saved.

`spawn` sends groups: something on the ground with a flier over it, two fliers, or carrots with a flier over them. `PASS` is the open sky it leaves inside a group, so there is always a way past. The UFO thins the traffic while it is there, and holds fire when an obstacle would arrive with the shot. The poles, tree, and building are cut from `farm_scene`, the picture on the Games page, so changing that picture changes the game. The plane, carrot, balloon, bird, UFO, and hook are stand-ins drawn as rows of `#`.

Messages queue. The oldest stays up, a later one only buzzes and flashes, and the bar counts them: `BEEP 1/3`. Clearing one shows the next. After the last, the pager returns to the screen, row, and half-written text it was on (`hold_place`, `leave_notice`). Two things do not resume: a fishing or farming game ends, back at the games menu, and a grabbed time zone or backlight value is let go. The Music page goes quiet and then plays on. The queue is in RAM, so a restart drops it and the messages stay in the Inbox.

Inbox `(n)` on the menu is **kept row count**, not an unread flag — there is no read/unread bit.

---

## Screen map

`screen_mode_t` in `firmware/include/screen.h`. Selection is an inverted row, not a `>` glyph. List screens use `sel == 0` as `< back`, except Inbox, Outbox, and the compose columns, whose rows are the entries. Settings uses `BACK`. Opening a non-empty list starts on row 1. Inbox, Outbox, and Compose open on the first entry.

Encoder **turn** is ignored on alert, pair, sending, sent, failed, locating, and locread (those are press/back only). On read and outread it opens the next message in the list, and the ends meet. Pair, sending, and locating also ignore press.

| Screen | What you see | Press | Back |
|--------|----------------|-------|------|
| `menu` | Left half: Inbox / Compose / Outbox / Peeple / Settings / Beeple. Clock and battery on the top row when Show Clock & Bat is on. Right half: the chosen Beeple. Voidfarer until another is picked | Open that item | — |
| `peeple` | Same layout as the main menu. Left half: Locate / Add / Tracks. Right half: the chosen Beeple | Locate → contact list; Add → pair; Tracks → who can see you | Menu on Peeple |
| `inbox` | Slanted INBOX bar on the left, clock on the top right. As many rows as fit: contact name, time, then the message on that same line. No picture. No back row | Open row → `read` | Menu (Inbox) |
| `read` | Slanted `INBOX 1/2` header with the clock, then sender, date and time, a rule, up to four lines of the message, and the RSSI at the bottom right | Inbox. Opened from `alert`: the next message, or where you were | Menu. Opened from `alert`: same as press |
| `compose` | Split screen. Slanted COMPOSE header. Left: contacts, six rows. Right: five canned lines, then **Custom**, not highlighted | Pick dest → `canned` | Menu |
| `canned` | Same split. The chosen contact stays highlighted. Messages scroll in the rows above **Custom**, which stays on the bottom row | Custom → keyboard (`bodyedit`); line → send | Compose, same contact |
| `bodyedit` | Textedit, ♥ save + OK | OK sends; ♥ hearts draft | Canned |
| `outbox` | Same slanted header as Inbox, titled OUTBOX. As many rows as fit, in three columns: contact, status (`Send`, `Retry`, `Fail`, or the sent time), then the message. No back row | Failed → retry; else `outread` | Menu (Outbox) |
| `outread` | Same layout as `read`, titled `OUTBOX 1/3`, with the contact and when it was sent. Bottom line: `delivered 14:03` and how strongly the other pager heard it; `Fail` and `press to retry`; or `try 2/9` and `press to cancel` | Failed → retry; sending → cancel; else outbox | Outbox |
| `sending` | Slanted `SENDING` bar, contact name, `SEARCHING`. The right half is your current Beeple, with the bar drawn over it. No clock. About 10 seconds, then `failed` | ignored | Outbox (or `alert` if one is pending) |
| `sent` | Same chrome. `BEEP` / `SUCCESS!` | Outbox (or alert if one is pending) | same |
| `failed` | Same chrome. `CAN'T FIND` / `WILL TRY` / `AGAIN!` | Outbox (or `alert` if one is pending) | same |
| `alert` | Slanted `NEW BEEP` bar, or `BEEP 1/3` with more than one, sender, received time, wrapped message. The right half is the sender's Beeple. A contact with no Beeple yet keeps the spider. Full invert while flashing | `read` | Clear it: the next message, or where you were |
| `pair` | ADD, countdown, `hold together`, RSSI, error | ignored | Abort whisper, Peeple on Add |
| `settings` | Header `SETTINGS`. Names on the left of a 1 px rule, values on the right: BACK, NAME, TRACKING (`ask`/`open`), CLOCK BAT (`on`/`off`), TIME ZONE (`GMT`, `GMT-4`, `GMT+5`), DARK MODE (`on`/`off`), BACKLIGHT (`off`/`30s`/`1m`/`5m`/`on`), VIBE TEST (`on`/`off`), BEEP TEST (`on`/`off`). The cut-corner highlight covers the name only. Five rows show; a longer list scrolls | Name → `nameedit`; tracking toggles ask/open; CLOCK BAT toggles the menu clock; TIME ZONE press highlights the value and the knob steps the hour, from −12 through +14, starting at GMT; press or Back leaves that value; DARK MODE inverts every screen; BACKLIGHT press highlights the value and the knob steps off, 30s, 1m, 5m, and on; press or Back leaves that value; off holds the light off, on holds it on, and a time turns it off after that long with no touch; vibe test pulses a quarter second on and a quarter second off; beep holds a tone | Menu on Settings |
| `beeple` | Left half: the mascots, five rows at a time. Right half: the highlighted one in the 64×64 slot. The pictures come from `art/mascots` via `tools/beeple_to_art.py` | Save that Beeple and return to the menu | Menu on Beeple, choice unchanged |
| `trackask` | Contact name, Allow / Deny (Deny selected) | Allow sends the fix; Deny sends a refusal. Then any waiting message, or where you were | Deny |
| `tracked` | Contact name, `is locating you` | Any waiting message, or where you were | same |
| `locate` | Contact names, or `pair first` | Pick a contact → `locating` | Peeple (Locate) |
| `locating` | Slanted `TRACKING` bar and the spider. For about 2 seconds: `{you} LOOKING FOR {them}`. Then, while the request is still out: `{them} FOUND!` / `ASKING NICELY` | ignored | Abort, back to the contact list |
| `locread` | With a fix and a settled compass: distance, an arrow toward the target, and `You're looking:` plus the direction this beeper is facing. `hold flat`, `hold still`, `do not move`, `no sky`, `no reply`, `no own fix`, and `radio busy` are unchanged. Denied is `DENIED.` / `THIS IS` / `devastating.` `asking again` shows while a request is out | Ask for the position again. With nothing found yet, starts over at `locating` | Contact list |
| `tracks` | Slanted TRACKS header. The contacts Allow still answers, with the minutes left, and `press to stop`. With tracking open it says all your contacts can see you | Stop that contact. Their next request asks again | Peeple (Tracks) |
| `nameedit` | Textedit, no ♥ | OK saves name | Settings, name selected |

Menu select indices: 0 Inbox, 1 Compose, 2 Outbox, 3 Peeple, 4 Settings, 5 Beeple. With Show Clock & Bat on, the clock and battery share the top row of the left half and the words use an 8 px pitch, and all six rows fit. The battery is a percent. While USB power is charging the cell, that corner also shows a rough time until full, such as `80% 3h` or `80% 40m`, in the small font. With it off, the words use a 10 px pitch and the clock stays off that screen, so Beeple scrolls in. The Peeple menu uses that same layout for Locate, Add, and Tracks. Tracks carries the number of contacts on the list, or `(all)` with tracking open. The selected row is a bar with the bottom-right corner cut at 45 degrees, and it stops one pixel short of the picture. The picture is the saved Beeple (`screen_set_beeple`). Voidfarer is index 0 and starts selected. The choice is saved with the store. Settings rows (`SET_BACK` … `SET_BEEP`, count `SET_N`): BACK, NAME, TRACKING (`ask` or `open`), CLOCK BAT, TIME ZONE, DARK MODE, BACKLIGHT, VIBE TEST, BEEP TEST. TIME ZONE starts at GMT. Press highlights the value, the knob steps whole hours from −12 through +14, and press or Back leaves it. The menu clock, message stamps, and a locate time add that many hours to GPS time and wrap through midnight. Until a fix sentence arrives the clock shows `--:--`. Names are capitals in the 3×6 font and stay left of pixel 63. Values sit on the right. The selected name is a bar with the bottom-right corner cut at 45 degrees. `settings_scroll` keeps that row on screen; five rows fit, and further rows scroll. CLOCK BAT is saved with the store and starts on. DARK MODE is saved and starts off. When it is on, `screen_render` inverts the finished frame, so every screen flips. BACKLIGHT is saved and starts on. Press highlights the value. The knob steps off, 30s, 1m, 5m, and on, and press or Back leaves it. Off holds the light off. On holds it on. A timed choice turns the light on for that long after a knob turn, a press, Back, an incoming page, or a locate alert, then drives the pin low.

**Locate.** Empty book shows `pair first`. A locate starts even while a page is armed: the tick sends the locate and holds the page. `radio busy` is the screen when this locate is already sending. Otherwise, with tracking open, the contact turns the receiver on and replies after 7 seconds. A new lock in that window is what goes out; if none arrives, the last stored fix does. A unit set to `Tracking: ask` waits 5 seconds before the Allow / Deny screen and keeps the receiver on until one of those is chosen. Allow sends the newest lock, or the last stored fix, and for 30 minutes answers later requests from that contact with no new prompt. Deny answers with no coordinates and the requester shows `denied`. Back on that prompt denies. Open tracking warns the target after 5 seconds: the screen says the contact `is locating you`. A repeat from the same contact inside 12 seconds of that warning does not raise it again. A device with no saved setting asks. Settings → Tracking switches `ask` and `open`. With both fixes the distance is whole feet (`75 ft`, or miles to one decimal at 1000 ft and up). The arrow waits on the compass. Tip past 20° and the screen says `hold flat`. Shake it, walk with it, or run the vibration motor and it says `hold still`. Held flat and still, it says `do not move` for 400 ms, then draws an 8-way arrow in the device frame: the top of the screen is whatever way the unit is facing. Under the distance, `Last Loc : HH:MM` is the target’s clock when it stored that fix, not when the reply arrived. Each unit powers the receiver for up to 60 seconds about every 30 minutes, stores one fix, and turns the receiver off. The first listen is at boot. A locate reply sends the lock from that wait, or the stored fix when the wait ends without one. No sky during a listen keeps the previous fix and its time. Leaving flat or still and settling again asks the target for that store. If that reply is missing, or the target has never stored a fix, the arrow stays on the previous target fix and the time does not change. This unit’s own arrow uses a live fix while the receiver is on, and the stored fix while it is off. Returning to flat and still turns the receiver on for one reading and stores that position before the arrow is drawn. Coordinates stay on the air and are not drawn. `no sky` means they have never stored a fix. `no own fix` has no arrow. `no reply` is four attempts, two seconds apart, then seven seconds. Back aborts a locate in progress. The result stays in RAM and is not written to the store.

---

## Input

Hardware is a rotary encoder plus a Back button. Firmware never reads GPIO; it polls HAL queues.

| HAL | Meaning in the app |
|-----|---------------------|
| `encoder_poll` → `ENC_CW` / `ENC_CCW` | One **detent** = one list step (or one textedit key). Wrap at the ends. |
| `encoder_poll` → `ENC_PRESS` | Select. The click **edge**. |
| `encoder_poll` → `ENC_RELEASE` | Other half of the same click. **Must not** run a second action. |
| `back_poll` | Consumed **edge**, not button level. |

Host keyboard while a device is focused (`beeper_debug_key`) only feeds `SCREEN_NAMEEDIT` / `SCREEN_BODYEDIT`. On-device users only have the encoder grid.

**Textedit** (`firmware/src/textedit.c`) — one instance for display name and custom pages:

- The slanted header carries the clock. The draft is the row under that header.
- **SPACE**, **SAVE**, **DEL**, and **OK** are a column on the left of a vertical rule. **SAVE** is only on a custom page. Turning off the left side of **E** walks that column in order: **SPACE**, **SAVE**, **DEL**, **OK**.
- To the right: frequency letters (`ETAOINSHRDL`, then `CUMWFGYPBVK`), digits, then symbols. After a letter, the selection returns to **E**.
- **SAVE** stores the draft into canned. Stock presets are not duplicated; max **16** saved, newest first, overflow drops oldest saved.

Limits: name `PAGE_FROM_MAX` (**15**), body `PAGE_BODY_MAX` (**79**). Name keeps ASCII 32–126.

---

## Drawing

- **128×64** ST7567-style page buffer (`page * 128 + x`, bit `y & 7`). Firmware draws into `pager.buf`, then copies to `hal->display_buffer` and calls `display_flush` if different.
- **5×7** glyphs in `firmware/src/display.c`, cell **6×8** (`CHAR_W` / `CHAR_H`). Includes `♥` and `⚙`. Unknown chars are a hollow box.
- **3×6** glyphs (`FONT_SMALL`, advance `FONT_SMALL_W` 4) for `display_draw_header` and the settings list. `display_text_width_small` is the ink span.
- **Lists** (`draw_list`): four visible rows, 12 px pitch, scroll when `sel` leaves the window. Selected row is a full-width **`display_invert_rect`**. Do not add a `>` prefix. Settings is its own list: see the screen map.
- Headers: `display_draw_header`. Solid inverted bar, `DISPLAY_HEADER_H` (9) px, title in the small font at (4, 1). List screens call it through `header()`. The clock stays on the main menu when Show Clock & Bat is on.
- `clip` ellipsizes with `.` ; `wrap` is space/newline wrap for read/outread bodies.

---

## Inbox and outbox rows

Times are **local device clock**, not on the air. `stamp_clock` reads `hal->clock` (hour 0–23, minute 0–59) and adds the saved TIME ZONE hours. `CLOCK_NONE` (**255**) means “no clock yet” (not ACKed, or no GPS time yet); UI prints `--:--`. `stamp_date` keeps the local month and day. Month 0 means the clock had no date, or the row was saved before version 17, and the date is left off.

| | Inbox | Outbox |
|---|--------|--------|
| Cap | `PAGE_KEEP_MAX` **256** | **256** |
| Newest | insert at index 0 | insert at index 0 |
| Overflow in RAM | drop oldest | drop oldest |
| Row | from, body, rssi, `received_ms`, received date and HH:MM | dest id, to, body, status, sent date and HH:MM, ack HH:MM, ack rssi |
| List | `14:32 Bob  On my way` | `* 14:32 Bob  On my way` |

Outbox status is the middle column: `Send` on the first try, `Retry` after that, `Fail` when failed or stopped, and the sent time once it is delivered. Only **one** radio send at a time; a new one takes over. Retry is UI: failed row → `message_resend` (same `msg_id`, new nonces). Attempt counts shown on outread come from `message_outbox_attempts` / `message_outbox_budget` (9). Schedule details: [radio-protocol.md](radio-protocol.md).

---

## Pairing UX vs protocol

**What the user does:** set **Display name** (that string is what the peer stores), then **Add** on both units, hold them together until the menu returns. The menu returns when the pair commits, including when that contact was already in the book. A repeat pair replaces the session key and still leaves the ADD screen.

**What the ADD screen shows:** seconds left in a **20 s** window, `hold together`, last RSSI, then `timeout` / `book full` / `ERROR: Try again`. Short vibe on start; longer vibe on success. Back calls `pair_abort` (whisper off).

**What firmware does** (`firmware/src/pair.c`): whisper TX, HELLO every **400 ms**, ignore pairing frames weaker than **−45 dBm**, one pending peer, commit contact (`node_id`, name, 16-byte session key) on a valid LEAVE. Book max **256** (`CONTACTS_MAX`). Pairing and paging never share a tick.

Frame layout, confirm hash, and session-key derivation: [radio-protocol.md](radio-protocol.md) (HELLO / HELLO_ACK / PAIR_LEAVE). Do not re-document wire bytes here.

Compose lists `contacts_list` (newest first). Re-pairing the same id **replaces** the slot (new key and name).

---

## Store blob

`firmware/src/store.c`. Magic `PB01`, **version 17**, cap **`NVM_BYTES` = 100 KB**.

Persisted:

- 8-byte `node_id` + display name (15)
- Contacts: id, name, session key, `paired_ms` (up to 256)
- **Canned favorites only** (up to 16). Stock `CANNED_DEFAULTS` are compiled in, not stored.
- Inbox rows (including HH:MM, and the date from version 17)
- Outbox rows (including status, sent/ack HH:MM, the message id from version 16, and the sent date and the strength the other pager heard from version 17)

Not persisted: pair session, page-radio TX/retry RAM, seen/relay caches, current screen, textedit draft, vibe-test flag, beep-test flag.

**Fit in 100 KB:** `store_encode` drops **oldest inbox**, then **oldest outbox**, until the blob fits (and writes those shorter arrays back into RAM). Contacts and canned are not dropped this way; a contacts overflow is a pair-time `book full`.

**In-flight restore:** status byte `sending` loads as **`failed`** so the user can retry. Ack clocks stay `255` if they were unset.

`store_sync` hashes the blob and skips `nvm_save` when unchanged. Tests: `firmware/tests/store_test.c` (`make test`) cover roundtrip of name, contacts, **canned**, inbox/outbox clocks, and sending→failed on load.

---

## Alerts

On a new page (`screen_on_page`):

- `hal->vibe(hal->ctx, 250)` and `hal->tone(hal->ctx, NOTE_B7, 80)`
- `alert_n` goes up by one. The messages waiting are the newest `alert_n` inbox rows, so there is no second copy. `alert_done` counts the ones already cleared
- Screen becomes `alert`, with `flash_start` / `FLASH_MS` (400) for a full-buffer invert. The page waits its turn instead while you are on `sending`, `trackask`, `tracked`, or a message opened from an alert
- `held` keeps the mode, row, and open message underneath. The first notice sets it, and clearing the last one restores it

Settings **VIBE TEST** pulses the motor a quarter second on and a quarter second off while Settings is open. **BEEP TEST** holds `tone(NOTE_B7, 65535)` while the test is armed and Settings is open. Pressing BACK or NAME, or leaving Settings, stops both (`vibe(0)`, `tone(NOTE_B7, 0)`).

---

## Changing a menu safely

Stay inside `firmware/src`. Call `hal->foo(hal->ctx, ...)` only — **no SDL, no files**. The emulator HAL lives in `hal/ram`. The desktop mesh lives in `bench`. Tests may construct a RAM HAL; production pager code must not.

Checklist when you add/rename a menu row:

1. Menu labels (`MENU_N`, `MENU_PEEPLE`, `MENU_SETTINGS`, `MENU_BEEPLE`). Locate, Add, and Tracks live on the Peeple menu (`PEEP_LOCATE`, `PEEP_CONTACT`, `PEEP_TRACKS`). The right-hand picture is the selected mascot (`screen_set_beeple`), not a menu row.
2. `on_turn` clamp (`MENU_N` on the menu, `SET_N` on settings). A new settings row needs a `SET_` index, a label, a value, an `on_press` case, and `SET_N` grows the scroll window.
3. `on_press` indices and `on_back` restore (`sel` of the item you came from).
4. `draw_menu` label array (Inbox count, Outbox `*`). Clock and battery follow `show_clock_bat`.
5. Any new screen: `screen_mode_t`, `on_turn` / `on_press` / `on_back`, `screen_render` branch, list `sel == 0` back row if it is a list.

Do not encode selection as ASCII `>`. Keep invert-rect lists.

**Tests to run or extend**

- `firmware/tests/message_test.c` — `make test` — send/ACK, retries, fail. Outbox UI status follows this radio.
- `firmware/tests/relay_test.c` — jitter, hop drop, already-sent.
- `firmware/tests/store_test.c` — blob shape, canned persistence, in-flight → failed.
- `firmware/tests/gps_test.c` — foot-grid quantization and RMC parse.
- `firmware/tests/heading_test.c` — eight-way arrow.
- `firmware/tests/receiver_test.c` — receiver sleep.
- `firmware/tests/locate_test.c` — locate reply, hop, no sky, tracking consent.
- `firmware/tests/mesh_test.c` — RSSI and who hears whom inside 100 ft.
- `firmware/tests/seed_test.c` — emulator directory (`bench/seed.c`).
- `firmware/tests/pair_test.c` — restarting a pair.

---

## Modules

| File | Role |
|------|------|
| `firmware/src/beeper.c` | Compose one device; tick order; text hook; reset |
| `firmware/src/screen.c` | Screens, menus, inbox/outbox RAM, compose, settings, draw |
| `firmware/src/pair.c` | Add-contact session (HELLO UX + whisper) |
| `firmware/src/message.c` | Encrypted page send, retry, and ack |
| `firmware/src/attempt.c` | Nonce list, attempt count, next-send time, in-flight reply check |
| `firmware/src/locate.c` | On-demand locate request, reply, retry, relay |
| `firmware/src/gps.c` | Foot grid ↔ arcminutes, distance, bearing, RMC text |
| `firmware/src/heading.c` | Flat / still gate, then an 8-way arrow in the device frame |
| `firmware/src/nmea.c` | PA1616S `$GPRMC` / `$GNRMC` → `gps_fix_t` |
| `firmware/src/identity.c` | `node_id`, display name |
| `firmware/src/contacts.c` | Book, upsert, `CONTACTS_MAX` |
| `firmware/src/canned.c` | Defaults + saved favorites |
| `firmware/src/store.c` | NVM encode/decode/sync |
| `firmware/src/textedit.c` | Frequency keyboard, snaps back to E |
| `firmware/src/display.c` | Pixels, invert, wrap, clip, glyphs |
| `hal/hal.h` | Constants + `hal_t` the app may call |
| `firmware/src/frames.c` / `crypto.c` | Wire (see protocol doc) |

### Constants (verify in code, not comments)

| Name | Value | Where |
|------|-------|--------|
| Display | 128×64 | `hal.h` |
| `PAGE_FROM_MAX` | 15 | name / from / HELLO name |
| `PAGE_BODY_MAX` | 79 | page body |
| `NVM_BYTES` | 100 KB | store partition |
| `CONTACTS_MAX` | 256 | `contacts.h` |
| `PAGE_KEEP_MAX` | 256 | `screen.h` inbox and outbox |
| `CLOCK_NONE` | 255 | `screen.h` |
| `CANNED_SAVED_MAX` | 16 | `canned.h` (persisted) |
| `PAIR_WINDOW_MS` | 20 000 | `pair.h` |
| `PAIR_RSSI_MIN` | −45 dBm | `pair.h` |
| `ATTEMPT_LOCATE_BUDGET` | 4 | `attempt.h` |
| `ATTEMPT_LOCATE_MS` | 2000 | `attempt.h` |
| `ATTEMPT_LOCATE_TAIL_MS` | 5000 | `attempt.h` |
| `GPS_ALERT_MS` | 5000 | `locate.h` |
| `GPS_OPEN_REPLY_MS` | 7000 | `locate.h` |
| `TRACK_ALLOW_MS` | 30 min | `locate.h` |

---

## See also

- [architecture.md](architecture.md) — firmware vs emulator vs board HAL
- [hal.md](hal.md) — what firmware may call
- [hardware.md](feather.md) — board, LCD, encoder, radio, GPS, heading
- [radio-protocol.md](radio-protocol.md) — HELLO/PAGE bytes, crypto, retries, relay
