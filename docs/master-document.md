# Peeple Beeper master document

This describes everything the Peeple Beeper does and how its parts behave, without describing the code. It is detailed enough to build the firmware again in another language. It was written from the working firmware on 2026-12-29. Where an older document disagreed with the firmware, the firmware won. Those cases are listed in [Known gaps](#17-known-gaps).

## Contents

1. [What it is](#1-what-it-is)
2. [How the project fits together](#2-how-the-project-fits-together)
3. [The hardware abstraction layer](#3-the-hardware-abstraction-layer)
4. [The main loop](#4-the-main-loop)
5. [Identity, contacts, and saved messages](#5-identity-contacts-and-saved-messages)
6. [The radio protocol](#6-the-radio-protocol)
7. [Pairing](#7-pairing)
8. [Paging](#8-paging)
9. [Relaying](#9-relaying)
10. [Locating and tracking](#10-locating-and-tracking)
11. [Screens and controls](#11-screens-and-controls)
12. [Beeple, steps, and games](#12-beeple-steps-and-games)
13. [What is saved](#13-what-is-saved)
14. [The desktop bench](#14-the-desktop-bench)
15. [The boards](#15-the-boards)
16. [Tools and tests](#16-tools-and-tests)
17. [Known gaps](#17-known-gaps)

## 1. What it is

The Peeple Beeper is a handheld pager that needs no phone, network, or account. Two pagers are paired by holding them together. After that they can:

- send each other short text messages, and confirm that each one arrived;
- find each other, with a distance and an arrow;
- pass along messages for other pagers, so a message can travel further than one radio can reach.

It also has thirteen mascots called Beeple, a step counter, three games, and a small music maker.

A pager has a 128 × 64 black and white screen, a knob that turns and presses, a Back button, a long range (LoRa) radio, GPS, a compass and tilt sensor, a vibration motor, a small speaker, a backlight, and a rechargeable battery.

## 2. How the project fits together

There are three layers.

| Layer | What it holds | What it may know about |
|---|---|---|
| Product | Screens, messages, pairing, locating, games, storage format | Only the hardware contract in section 3 |
| Hardware abstraction layer | One implementation of that contract for each machine | Its own machine |
| Host | The desktop window, or the board's startup | Both of the above |

The same product layer runs in four places:

- **The tests**, on simulated hardware.
- **The desktop bench**, where several simulated pagers share a simulated radio space.
- **The Feather nRF52840 breadboard.**
- **The RP2350 board** (version 3, the current design).

An older ESP32-S3 board (version 2) has a board design but no firmware.

## 3. The hardware abstraction layer

### Why it exists

The product layer never touches a chip. It asks for things in plain terms, such as "is there a knob event?", "send these bytes", or "what is the time?". Each machine supplies its own answers. The product layer cannot tell whether a real radio or a simulated one replied.

This has three results:

- A feature is written once, and runs on every machine.
- A feature can be tried on the desktop, and tested automatically, before any hardware exists.
- Supporting a new board means supplying the contract again, without changing any product behavior.

### The contract

| Service | What it promises |
|---|---|
| Screen | A 1,024 byte picture and a "show it" request. The picture is 8 bands of 128 columns. Each byte is 8 stacked pixels, with the top pixel in the lowest bit |
| Knob | A queue of events: clockwise, counterclockwise, press, release |
| Back | Whether Back was pressed since last asked. Asking clears it |
| Random | Fills a buffer with random bytes |
| Radio send | Sends one frame of up to 128 bytes |
| Radio receive | Gives the next waiting frame with its length, signal strength, and arrival time |
| Radio whisper | Switches to very low power, for pairing |
| Radio continuous | Keeps the receiver on without rests, for pairing |
| Storage | Loads and saves one block of up to 100 KB |
| Millisecond clock | Counts up from power on and wraps around after about 49 days. All timing must survive the wrap |
| Wall clock | UTC hour, minute, and date from GPS. The hour reads 255 when unknown, and the year reads 0 when there is no date |
| Battery | Percent, whether it is charging, and minutes until full |
| Vibration | Runs for a number of milliseconds. Zero stops it |
| Tone | Plays one of 21 named notes for a number of milliseconds. Zero stops it |
| Sound | Plays a note, or a few in turn, with one of six instruments, and can slide into it. See Music |
| Beep | A plain tone at B7 |
| GPS position | Latitude and longitude, or no fix. The unit is one ten-thousandth of an arcminute, positive north and east |
| GPS power | On or off |
| Heading | Tilt in degrees, whether the pager is still, whether the motor is running, and degrees clockwise from north |
| Acceleration | Three axes in thousandths of a g, and whether the motor is running |
| Backlight | On or off, and how bright, from 1 to 100 percent. A machine that cannot dim it ignores the second |
| Contrast | Steps darker or lighter than usual |

The motor disturbs the sensors, so both sensor services report when it runs and the product layer ignores them then.

**Acceleration directions.** X points at the right edge of the screen, Y at the top edge, and Z out of the screen. Lying flat reads +1000 on Z. Tipping the right edge down makes X negative. Tipping the bottom edge down makes Y positive.

**Notes.** The product layer asks for notes by name, and all machines share these pitches:

| Note | Hz | Note | Hz | Note | Hz |
|---|---|---|---|---|---|
| F6 | 1397 | E♭7 | 2489 | B♭7 | 3729 |
| G6 | 1568 | E7 | 2637 | B7 | 3951 |
| A6 | 1760 | F7 | 2794 | C8 | 4186 |
| B♭6 | 1865 | F♯7 | 2960 | C♯8 | 4435 |
| B6 | 1976 | G7 | 3136 | D8 | 4699 |
| C7 | 2093 | A♭7 | 3322 | E8 | 5274 |
| D7 | 2349 | A7 | 3520 | F♯8 | 5920 |

### How each machine fills it

| Service | Tests and bench | Feather nRF52840 | RP2350 board |
|---|---|---|---|
| Screen | A picture in memory, drawn in a window by the bench | ST7567 LCD | The same LCD type |
| Knob and Back | Events from the mouse, keyboard, or a test | Sampled switches, 20 ms debounce, 4 edges per click | The same, sampled 1,000 times a second |
| Radio | Frames handed between simulated pagers by distance | SX1262 | SX1262, in an HT-RA62 module |
| Storage | A block in memory, kept in a file by the bench | Internal flash | The top 128 KB of 2 MB flash |
| Random | The computer, or fixed values in tests | The chip's generator | The chip's generator mixed with timing and analog noise |
| GPS | Where the pager sits on the bench | PA1616S | GPS module on a serial line |
| Compass and tilt | Buttons on the bench | LSM303AGR | QMC5883P compass and SC7A20H accelerometer |
| Sound | The computer's speaker | Piezo | Piezo |

The two boards share one layer of common behavior: display commands, radio setup, button queues, battery smoothing, and the startup sequence. Each board then supplies only its own pins, buses, timers, and flash. A board that lacks a part gets a harmless "nothing there" answer for it.

## 4. The main loop

The whole pager is one repeated step. Nothing in it waits for a person or another pager. Each step does the following, in order:

1. On the first step only, load the saved data. If there is none, set tracking to "ask".
2. Create an identity if there is not one yet.
3. Run the GPS schedule.
4. If pairing is open, run pairing and nothing else on the radio. Otherwise:
   1. handle every waiting frame;
   2. continue sending the current message, unless a locate is in progress or a location reply was just sent;
   3. send any relayed message that is due;
   4. run locating.
5. Update the locate screen, compass, steps, which edge is up, fishing, and farming.
6. Apply the result of a send.
7. Show a tracking prompt or warning if one is due.
8. Handle the knob and Back. This is skipped if a message or tracking notice appeared during this step, so a press meant for the old screen cannot act on the new one.
9. End a missed fishing bite, and play music.
10. Draw the screen, and update the display only if the picture changed.
11. Save, only if something worth saving changed.

The games run in fixed 20 ms steps. If the loop is held up, for example by a transmission, at most 5 missed steps are played back.

## 5. Identity, contacts, and saved messages

**Identity.** Each pager makes a random 8 byte id the first time it runs, and keeps it. The owner may set a name of up to 15 printable characters. With no name set, the pager shows the last four hexadecimal digits of its id.

**Contacts.** Up to 256, newest first. Each has an id, a name, a 16 byte secret key, the time of pairing, and the mascot last seen from that person. Pairing again with someone replaces their entry in place. A contact's mascot updates with each message they send. There is no way to delete a contact from the screen yet.

**Quick messages.** Six are built in: "On my way", "Running late", "Yes", "No", "Where are you?", and "Call me". The owner can save up to 16 more, which are listed first, newest at the top. Saving one that is already saved moves it to the top. Saving a 17th drops the oldest. Saving a built-in one changes nothing. Trailing spaces are removed, and an empty message is not saved.

## 6. The radio protocol

### Radio settings

| Setting | Value |
|---|---|
| Frequency | 915 MHz |
| Spreading factor | 7 |
| Bandwidth | 125 kHz |
| Coding rate | 4/5 |
| Preamble | 64 symbols |
| Hardware checksum | On |
| Normal power | +21 dBm |
| Whisper power | −9 dBm |

The receiver is always listening between transmissions. The radio does not check whether the channel is in use before it sends. Collisions are handled by retries and by random relay delays.

### Common rules

- Every frame starts with a type byte and a version byte. The version is 1.
- A frame with an unknown type, a wrong version, or the wrong length is ignored.
- The largest frame the radio carries is 128 bytes.
- Ids, nonces, and frame types are sent in the clear. Message text and positions are encrypted.
- A nonce is 8 random bytes, new for each transmission of a request. A reply repeats the nonce of the request it answers.

### Frame types

| Type | Name | Purpose | Bytes |
|---|---|---|---|
| 1 | Hello | "I am here and pairing" | 52 to 67 |
| 2 | Hello acknowledgment | "I heard your hello" | 34 |
| 3 | Page | A message | 45 to 124 |
| 4 | Pair leave | "We both have each other, finish" | 34 |
| 5 | Page acknowledgment | "Your message arrived" | 36 |
| 6 | Location request | "Where are you?" | 35 |
| 7 | Location | A position, or a refusal | 47 |

### Frame layouts

Fields are listed in the order they are sent, after the type and version bytes.

| Frame | Fields and sizes in bytes |
|---|---|
| Hello | Sender id 8, one-time value 32, nonce 8, name length 1, name 0–15, mascot 1 |
| Hello acknowledgment, Pair leave | Sender id 8, receiver id 8, confirmation 16 |
| Page | Receiver id 8, sender id 8, nonce 8, hops left 1, body length 1, encrypted body 9–88, check value 8 |
| Page acknowledgment | Receiver id 8, sender id 8, nonce 8, hops left 1, signal strength 1, check value 8 |
| Location request | Receiver id 8, sender id 8, nonce 8, hops left 1, check value 8 |
| Location | Receiver id 8, sender id 8, nonce 8, hops left 1, body length 1, encrypted body 11, check value 8 |

A page body, once decrypted, is an 8 byte message id, the sender's mascot, and up to 79 characters of text. A receiver ignores a page whose body is too short to hold the message id and mascot.

A location body, once decrypted, is one flag byte (1 for a position, 2 for a refusal, 0 for no position), latitude 4, longitude 4, and the hour and minute (UTC) of that position. Latitude and longitude are signed, with the lowest byte first.

A mascot byte of 255 means unknown.

### Encryption

Everything is built from one hash function, SHA-256. The `+` below means "followed by".

| Value | How it is made |
|---|---|
| Pair key | First 16 bytes of the hash of: lower id + higher id + lower id's one-time value + higher id's one-time value |
| Pairing confirmation | First 16 bytes of the hash of both complete hello frames, the one that sorts lower first |
| Encryption | The hash of key + nonce gives 32 bytes, which are combined with the body by exclusive-or. A longer body reuses the same 32 bytes |
| Page and location check value | First 8 bytes of the hash of key + nonce + encrypted body |
| Page acknowledgment check value | First 8 bytes of the hash of key + nonce + strength + the letters `ACK` |
| Location request check value | First 8 bytes of the hash of key + nonce + the letters `REQ` |

The check value proves that a frame came from someone with the pair key and was not changed on the way. The hop count is outside it, because relays must change it.

### What this does and does not protect

It keeps out casual listeners and stops strangers from sending you messages. It is not strong security:

- The one-time values are sent in the clear while pairing. Anyone who hears them at that moment can work out the key.
- The 32 byte pattern repeats within a longer message, so parts of a long message can leak.
- Old frames can be replayed. A replayed page is not shown twice while its message id is remembered, but a replayed location request can be answered.
- Ids are not encrypted, so a listener can see which pagers are talking.

## 7. Pairing

Pairing is opened from Peeple, then Add, on both pagers. It is designed so that a pager saves the other only once both have heard each other.

1. The pager switches to whisper power and continuous listening, makes a new one-time value and nonce, and buzzes for 80 ms. The window is 20 seconds.
2. Every 400 ms it sends a burst: its hello, then an acknowledgment if it has heard the other pager, then a leave if the other pager has acknowledged it.
3. Frames weaker than −45 dBm are ignored, so only a pager held close can pair.
4. Hearing a hello stores the other pager's details and sends an acknowledgment at once. If the hello is from a different pager, or has a new one-time value, the earlier confirmation is dropped.
5. An acknowledgment counts only if its confirmation matches both hellos.
6. A valid leave means both sides agree. The pager sends its own leave, saves the contact, and buzzes for 200 ms.
7. Whisper and continuous listening are turned off when pairing ends, however it ends.

| Result | When |
|---|---|
| Paired | The contact is saved, and the screen returns to Peeple |
| "timeout" | 20 seconds passed |
| "ERROR: Try again" | The other pager finished before this one was confirmed |
| "book full" | There are already 256 contacts and this is a new one |

While pairing is open, pages and location requests are not handled. Pairing frames are ignored at all other times, and are never relayed.

## 8. Paging

### Sending

One message is sent at a time. Starting a new one stops the current one and marks it as failed, so it can be sent again later.

| Try | Wait for an answer |
|---|---|
| 1 to 3 | 10 seconds each |
| 4 to 9 | 60 seconds each |

After nine tries, about six and a half minutes, the message is marked as failed. Every try uses a new nonce and the same message id. An acknowledgment of any earlier try counts.

Sending a failed message again keeps its message id. If the first attempt did arrive and only the answer was lost, the other person does not see it twice.

### Receiving

A page is accepted only if it is addressed to this pager, comes from a contact, and has a correct check value. The pager remembers the last 24 messages by sender and message id. A new one is shown. A repeat is not shown again. Both are acknowledged, because a repeat means the first answer was lost.

The acknowledgment carries the strength at which the page was heard, so the sender learns how well they are being received.

### What the sender sees

The send screen shows "SEARCHING" until the first 10 second wait ends. It then shows "CAN'T FIND / WILL TRY / AGAIN!" while the tries continue in the background. An answer brings up "BEEP / SUCCESS!" and the strength, unless the owner is pairing, writing a message, or changing the pager's name. Under a notice, the result waits until the notice is cleared.

## 9. Relaying

Every pager passes along frames meant for others. It cannot read them, because it does not have the key.

- A request starts with 3 hops. Each relay lowers the number by one. A frame that arrives with 1 hop left is not repeated.
- A pager waits a random 80 to 400 ms before repeating a frame, so that several relays do not all speak at once.
- Hearing the same frame again before then picks a new random delay. It does not cancel the repeat.
- Hearing the reply cancels the waiting request, because the request has clearly arrived. A reply heard first also stops the later request from being repeated.
- Replies are relayed in the same way, with their own 3 hops.
- Each pager remembers the last 24 frames by type, sender, and nonce, so each is repeated at most once. Messages and locating have separate memories.

Pages, page acknowledgments, location requests, and locations are relayed.

## 10. Locating and tracking

### Asking

The owner picks a contact under Peeple, then Locate. The request is tried 4 times, 2 seconds apart. The last wait is 5 seconds longer, which leaves time for the other pager to get a position. The whole search lasts up to 13 seconds.

| Result | Shown as |
|---|---|
| A position | Distance, arrow, and the time of that position |
| The other pager has never had a position | "no sky" |
| No answer | "no reply" |
| Refused | "DENIED." |
| This pager does not know its own position | "no own fix" |

Distance is in feet below 1,000 feet, and in tenths of a mile from there up. If a repeated search gets no answer, the last known position stays on the screen. Pressing the knob asks again. Only Back leaves.

### Being asked

There are two settings:

- **Open.** Any contact gets an answer. The pager turns its GPS on, shows "is locating you" after 5 seconds, and replies after 7 seconds with the freshest position it has. The notice appears at most once every 12 seconds for the same person. It prepares one reply at a time. A second person who asks meanwhile is answered on a later try.
- **Ask.** The owner gets a "TRACK?" prompt after 5 seconds, with Deny already selected. One request is shown and up to 8 more wait. Allow answers at once and lets that person locate without asking for 30 minutes. Deny sends a refusal. Back counts as Deny.

A brand new pager uses Ask. At most 8 people can hold a 30 minute permission. A ninth replaces the one that would end first. Permissions are not saved when the pager is turned off.

The **Tracks** screen shows who can currently see this pager and for how many more minutes. Pressing the knob on a name ends that permission.

### The arrow

The arrow needs a level, still pager, because the compass is wrong otherwise.

| Condition | Shown |
|---|---|
| Tilted more than 20 degrees | "hold flat" |
| Moving, or the motor is running | "hold still" |
| Level and still for less than 400 ms | "do not move" |
| Ready | One of eight arrows, and "You're looking: N" (or another direction) |

After the pager has been moved and held still again, it takes a new position of its own and asks the other pager again, so the arrow stays useful while walking.

### GPS schedule

GPS uses a lot of power, so it is mostly off. The pager listens every 30 minutes, for up to 60 seconds or until it has a position. Until it has its first position ever, it leaves GPS on. The last position is saved, with its time.

The clock is set by GPS too. The pager reads the standard RMC sentence from any satellite system. It rejects a wrong checksum, ignores lines of 96 characters or more, and accepts only a valid time and date. Years are taken as 2000 to 2099.

## 11. Screens and controls

### Controls

- **Turn** moves the selection. Lists wrap around at the ends.
- **Press** opens or confirms.
- **Back** goes up a level. From an open inbox message it goes to the main menu.

Moving between screens slides the picture for 200 ms. The slide is skipped when going to the send screen, an alert, or a locate result. Knob input during a slide is dropped.

### Map

| Main menu | Leads to |
|---|---|
| Compose | Pick a contact, then a message, or write one |
| Inbox | Received messages. The menu shows how many |
| Outbox | Sent messages. The menu shows a star while one is being sent |
| Peeple | Locate, Add, and Tracks |
| Beeple | Select, Stats, and Games |
| Settings | See below |

The main menu and the Peeple menu show the chosen mascot on the right half, or the bottom half when the pager is on its side. On the right half it sits 2 pixels in from the edge of the screen, and its frame is 66 pixels wide instead of 64. It is in a double frame with cut corners. The ink of each picture is centered in the frame, both ways. The clock and battery can be shown above the menu, each in a thin frame with cut corners and a shadow. The chosen row is a raised outline, as wide as its word, with its bottom right corner cut and a shadow, and the rows after it move down to make room. While charging, the battery also shows the time left in hours or minutes, until it reaches 100%. Other pages with the time at the top right give it the same frame. The Beeple page leaves the time out, so the picture is not covered.

### On its side

Held on its side, either way, the pager turns its screens to 64 wide and 128 high. Upside down counts as upright, so the picture is not turned over.

- The screen turns once the pager has been held a new way for 300 ms. That edge has to be raised at least 30 degrees from flat, and be clearly nearer to up than its neighbour.
- Lying flat changes nothing, so the arrow to another person keeps the way the pager was last held. The arrow and "You're looking" go by the edge that is up.
- Readings are ignored while the motor runs, and while a fish is being fought.
- Games, the song maker included, are always drawn wide. Its Save and Load screens turn.

| Screen | On its side |
|---|---|
| Main menu, Peeple, Beeple, sending, alerts, locating | The picture goes under the words |
| Inbox, Outbox, Tracks | Each row has two lines: who and when, then the message or the time left |
| An open message | More lines, with the radio line at the bottom |
| Compose | Contacts above, messages below |
| Writing text | Up to four lines of the draft, with the keys under it in the same order for the knob |
| Settings | All rows at once. A value that does not fit goes under its label |

### Compose

Contacts are on the left and messages on the right. Picking a contact moves to the messages: saved ones, then built-in ones, then "Custom", which stays visible at the bottom. With no contacts it says "pair first".

### Writing text

Used for messages, the pager's name, and song names. The draft is at the top and a keyboard below. The knob walks through every key in one loop.

- The letter rows are ordered by how common the letters are: `ETAOINSRHDLUC` and `MFYWGPBVKXQJZ`.
- Then come `1234567890` and `.,?!'@#$%^&*()-_+=/`.
- A column on the left has SPACE, DEL, OK, and, for messages only, SAVE.
- After a letter the selection returns to E. After a number or symbol it stays.
- SAVE keeps the draft as a quick message, with an 80 ms buzz.
- OK sends, or stores the name. An empty message is not sent.

On the bench a real keyboard also works.

### Inbox and Outbox

Each holds 256 messages, newest first, and drops the oldest. Lists show the name, the time or status, and the start of the message. Outbox status is the time sent, "Send" on the first wait, "Retry" after it, or "Fail".

An open message shows its place in the box, the person, the date and time, and up to four lines of text. The bottom line depends on the message:

| Message | Bottom line | Press |
|---|---|---|
| Received | Signal strength | Back to the list |
| Being sent | Which try it is on | Cancels, and marks it as failed |
| Failed | "Fail" | Sends it again |
| Delivered | Time delivered, and the strength they heard | Back to the list |

Turning the knob flips to the next or previous message. In the Outbox list, pressing on a failed message sends it again.

### Alerts

A new message takes over the screen with a 250 ms buzz, the ringtone or an 80 ms tone, a 400 ms flash, and the backlight. It shows the sender's mascot, name, time, and text. If the mascot is unknown it shows a spider.

If several messages are waiting, they are shown oldest first, as "BEEP 1/3" and so on. Press opens the message, and Back clears it. After the last one the pager returns to exactly where it was, including music. A fishing or farming game in progress ends.

A message that arrives during the send screen, a tracking notice, or while reading an alert waits its turn, but still buzzes.

### Settings

| Setting | Values |
|---|---|
| NAME | Up to 15 characters |
| TRACKING | open, ask |
| CLOCK BAT | on, off. Shows the clock and battery on menus |
| TIME ZONE | GMT−12 to GMT+14, whole hours |
| DARK MODE | on, off. Inverts the whole screen |
| BACKLIGHT | off, 30s, 1m, 5m, on |
| BRIGHTNESS | 1% to 100% in steps of 1%, as it looks to the eye. 50% at first. It changes as the knob turns. The Feather cannot dim its backlight, so there it does nothing |
| CONTRAST | -20 to +11, and 0 at first. How dark the ink is. It changes as the knob turns. Lower can lessen the gray streaks beside long black shapes |
| VIBE TEST | Buzzes on and off every quarter second until you leave |
| BEEP TEST | Plays a steady tone until you leave |

A timed backlight restarts with each knob turn, press, Back, or notice. It also stays on while fighting a fish or flying.

## 12. Beeple, steps, and games

### Beeple

There are thirteen mascots: Voidfarer, Octohat, Camnon, Vibey Eye, Alleycat, Beep Bop, Dino, Midge, Oscar, Robort v2, Spooder, Teef, and Starlina. The C firmware has only the first twelve. Each picture is 60 by 60 pixels, down from 64 by 64 in the C firmware. Its ink takes up at most 52 by 53 of them, so that all of it fits in the frame on the menus with a white border. The chosen one appears on the menus, and on the other person's screen with each message. All mascots show the same placeholder description for now.

### Stats

Stats has two views, Today and All time. Everything is counted for the mascot chosen at the time, and Today restarts when steps do.

| Place | Stat | What counts |
|---|---|---|
| Left 1 | Steps | See below |
| Left 2 | Friendship | A bar from empty to full, the same in both views |
| Left 3 | Beeps sent | Each new message, delivered or not. Sending a failed one again does not count |
| Left 4 | Time outside | Each time GPS finds a position, the time since it last looked, up to 30 minutes |
| Right 1 | People tracked | Coming within 30 feet of the person being located, with a position of this pager's own from the last 2 minutes. The same person counts again only after being more than 60 feet away |
| Right 2 | Response time | The average time from a message arriving to its notice being cleared. "--" if there were none |
| Right 3 | Fish | Each catch in Fishing |
| Right 4 | Carrots | Each one hooked in Farming |

Friendship goes from 0 to 100. A message sent adds 5, and so does landing a fish, finishing a flight in Farming, opening a lock in Speed Lock, or opening Music. Completing a track adds 20. Every mascot loses 1 an hour while the pager is on.

Times are shown in seconds, minutes, hours, or days, whichever is the largest that fits. New counts are saved the way new steps are. Friendship that has only faded is saved with the next count or at the end of the day.

### Steps

A step is counted when the total acceleration rises to 1.2 g. It must fall below 1.05 g before another can count, and steps closer than 300 ms apart are ignored. Movement from the motor is ignored. The sensor is read every 40 ms.

Steps go to the mascot chosen at the time, both for today and for all time. Today restarts at local midnight. Without a date from GPS, the pager restarts it when the clock goes past midnight.

To spare the flash memory, new steps are saved after 30 seconds without walking, and at most every 15 minutes. A walk with no pause is saved every 15 minutes.

### Fishing

It opens on a page with its name carved into a wooden sign, "start game", how many fish the chosen Beeple has caught in all, and a bobber with a fish going by under it. A press starts. Back during a game returns to this page, and Back again leaves.

1. A bobber floats on the water. A bite comes after a random 3 to 15 seconds, with a buzz. The bobber is pulled under, the waves get rougher, and the screen, light on dark until then, turns dark on light.
2. The player has 350 ms to press. A miss starts a new wait.
3. A hooked fish leads to a view from above the pond. The water is dark, inside an uneven bank. Tipping the pager moves a large crosshair, which lights up like a lens while the fish is inside it. However the pager was held when the fish was hooked counts as level.
4. A bar on the right fills while the fish is inside the crosshair and drains while it is outside. It takes 5 seconds to fill from empty, and 10 to drain from full.
5. When it is full, a large fish drops in from the top over 600 ms, while a wooden sign with "SUCCESS" carved into it and a panel with the weight slide in from the sides. A press then starts again.

Weights run from 5.0 to 20.0 lb. Each is the average of four random numbers, so middle weights are common and extremes are rare.

The fish swims for random spots at 24 pixels a second. About every 3 seconds it changes its mind, and one time in six that is a short dart at 1.3 times its speed. It rests briefly at each spot it reaches. This is meant to be the easy pond. Speed, how often it turns, how often and how fast it darts, and how quickly it speeds up are one set of numbers, so a harder pond is another set. There is one kind of fish. Each kind has its own movement pattern, weight range, and pictures, so more can be added. The fish pictures are stand-ins.

Ripples cross the pond and keep clear of the fish.

### Farming

A plane flies to the right while the world scrolls past. Turning the knob moves the plane up or down 4 pixels a click. Pressing lowers a hook, which reaches up to 20 pixels and comes back by itself. Hooking a carrot scores a point.

| Part | Behavior |
|---|---|
| On the ground | Carrots, buildings, power poles, and trees of varying heights |
| In the air | Balloons, and birds that bob up and down |
| UFO | First comes after 8 seconds. It follows the plane's height more slowly than the plane can move, fires 3 to 5 shots, and leaves. It returns after 9 to 16 seconds |
| Shots | The UFO lights up for just under half a second before each one |
| Speed | Rises from 45 to 90 pixels a second over 90 seconds |

Obstacles come in groups that leave a way through. Groups get further apart as the speed rises, and further still while the UFO is there. The UFO holds its fire if an obstacle would arrive together with the shot.

Hitting an obstacle or a shot ends the flight. Collisions are exact to the pixel. The hook cannot crash. The plane falls, and the score appears. A press starts again, after a 600 ms pause that stops a late press from skipping the score.

### Speed Lock

A safe with a dial of 25 numbers, about one turn of the knob. The dial is a black drum along the bottom with white pips, under an arrow. About 15 pips show at a time, with a wide one and a number on every fifth. After 25 it goes back to 1. Turning the knob clockwise turns the dial right, which brings lower numbers to the arrow.

It opens on a page with its name, a safe dial that turns back and forth, and two options: "start game" and the difficulty. Pressing the difficulty lets the knob change it, and pressing again or Back is done. It goes back to Easy when the pager is turned off. Back during a game returns to this page.

| Difficulty | Directions | Seconds | Pool besides the dial | At most |
|---|---|---|---|---|
| Easy | 3 | 120 | None | 0 |
| Medium | 3 | 60 | None | 0 |
| Hard | 6 | 60 | UPSIDE DOWN, SHAKESHAKE | 2 |
| Really? | 8 | 45 | Those and a compass point | 2 |
| Locksmith | 12 | 45 | Those, KNOCK KNOCK, and DON'T | 4 |

Every round is made up anew. Where there is a pool, a round draws at least one from it and never more than a third of the directions. None comes twice in a round. The rest are turns of the dial.

1. Directions are shown, such as "3 left, 2 right, 1 left". Left and right alternate, each is 1 to 3 times, and all are random. They are listed in a frame at the left, three at a time, each with as many arrows as times. The one being followed is at the top, next to an arrow in the frame's top right corner. When it is done the list slides up a row over 200 ms, and the one that was done leaves struck out.
2. Each direction has its own number, which is never shown. The pager buzzes for 80 ms each time that number is under the arrow. It is at least 5 pips from the one before it.
3. When the number has been passed as many times as the direction says, stopping on it and turning back the other way goes on to the next one. Up to 2 pips past it still counts as on it. Going over the number again without a full turn does not count.
4. As on a real lock, the first number can be passed any number of times more. Stopping anywhere else just means going around to it again. On the later ones, going too far gives a long buzz, and the count for that direction starts over.
5. The last row of the list is "UNLOCK". It slides up to the arrow 400 ms after the dial stops on the last number, and back down if the dial goes too far. On the last number, pressing the knob opens the lock, with "SUCCESS". It can be up to 2 pips off either way. Pressing anywhere else does nothing. A press starts a new lock, after a 600 ms pause.
6. The time left is shown at the right in seven-segment digits. It counts down from the first click. At zero there is a long buzz and "TIME UP", and a press starts a new lock.

The other directions are mostly moves of the whole pager. They come in a random order between the turns of the dial, never first or last. When one follows a number, the move is made while stopped on that number, up to 2 pips off either way. A 150 ms buzz says it is done.

| Direction | What counts |
|---|---|
| UPSIDE DOWN | On its face or with its top edge down, for 250 ms |
| SHAKESHAKE | Four jolts of 1.6 g, each within 400 ms of the last |
| NORTH, EAST, SOUTH, WEST | The top of the pager within 30 degrees of it, tilted 20 degrees at most and still, for 250 ms |
| KNOCK KNOCK | Two raps on the table the pager lies on, screen up. Each is a jump of 0.08 g. It has to lie quiet for 300 ms first, and the second comes 80 to 1000 ms after the first |
| DON'T | Not turning or pressing the knob for 2 seconds |

DON'T slides up to the arrow 400 ms after the dial stops on the number before it. A touch then gives a long buzz, takes 5 seconds off the clock, and starts the 2 seconds over. Touches in the first 400 ms, or within 400 ms of one that cost time, are free.

If the pager's tilt sensor or compass does not answer, turns of the dial take the place of the directions that need it.

The best time is not kept.

### Music

A grid of 16 beats and 9 notes. It loops while it is edited.

- Turning walks down each beat and on to the next one. Pressing adds or removes a note and moves to the next beat. An added note is played.
- Back moves one beat left. From the first beat it moves to the side menu, and from there it closes the page.
- One note sounds at a time. If a beat has several, the highest one plays, except with Chords.

| Side menu | Values |
|---|---|
| Sing / Pause | Starts or stops playback |
| Edit | Returns to the grid |
| Slide | Off, Short (70 ms), or Long (half the beat). Slides from the previous note |
| BPM | 80 to 140 in tens |
| Key | Cm, C, Am, G, D, Em, F, F Lydian |
| Instrument | Beep, Pluck, Wobble, Trill, Zap, Chords |
| Save, Load | Up to 16 songs with names of up to 15 characters |

The buzzer has one pitch at a time, so an instrument is how the pitch and loudness move during a note. Each song has one.

| Instrument | What a note does |
|---|---|
| Beep | Holds still |
| Pluck | Fades, by half as much width of the wave every 60 ms. The Feather cannot do this, so there it is a beep that ends early |
| Wobble | Goes 3.5% up and down, about 7 times a second |
| Trill | Changes places with the next note up in the key every 45 ms. The top note uses the one below |
| Zap | Falls from an octave above in 90 ms |
| Chords | Plays all the notes of a beat in turn, from the lowest up, 28 ms each |

A song from before there were instruments is a Beep. While paused, changing the instrument plays a sample of it.

Saving under an existing name replaces that song. Saving a 17th drops the oldest. Changing the key keeps the pattern and changes its notes. The song maker opens with the last song that was open with the chosen mascot, saved or not. Changes are kept when the song maker is left, when Save or Load opens, or when a notice covers it. A change made after that is lost at power off.

### Ringtones

Each mascot rings with the last song that was open in the song maker while it was the chosen one. The song does not have to be saved. With no notes, as at first, the plain 80 ms tone plays.

- A new message, a tracking question, and a tracking warning all play the ringtone of the owner's chosen mascot. The sender's mascot does not matter.
- It plays once, from the first note of the song to the last. A turn, a press, or Back stops it. Another notice starts it over.

## 13. What is saved

Everything is stored as one block of at most 100 KB. The current format is version 24. The C firmware reads only up to version 17. A new firmware must read all versions from 1 to 24, filling in defaults for whatever an older version lacks.

A block is used only if every part of it is valid and nothing is left over. Otherwise the pager starts fresh. It is written only when its contents change.

Numbers have their lowest byte first. Text is stored as a length byte and then its characters. Anything without a size below is one byte.

| Order | Contents | Since version |
|---|---|---|
| 1 | The letters `PB01`, then the version | 1 |
| 2 | Id 8, name | 1 |
| 3 | Number of contacts 2. Each: id 8, name, key 16, time paired 4, mascot | 1, mascot 8 |
| 4 | Number of quick messages, then each text | 1 |
| 5 | Number of inbox messages 2. Each: name, text, strength, arrival time 4, hour, minute, month, day | 1, hour and minute 2, date 17 |
| 6 | Number of outbox messages 2. Each: id 8, name, text, status, sent hour and minute, delivered hour and minute, message id 8, sent month and day, strength heard | 1, times 2, message id 16, date and strength 17 |
| 7 | Has a position, latitude 4, longitude 4, hour, minute | 3 |
| 8 | Tracking open | 4 |
| 9 | Clock and battery shown | 5 |
| 10 | Dark mode | 6 |
| 11 | Chosen mascot | 7 |
| 12 | Backlight: off, 30 s, 1 min, 5 min, on, as 0 to 4. Before version 11 it was only off or on | 9 |
| 13 | Time zone | 10 |
| 14 | Number of mascots, then all-time steps, 4 for each mascot. Before version 20 there was no number, and 12 mascots | 12, number 20 |
| 15 | Today's steps in the same form, then: day known, minute of the day 2, time zone | 13 |
| 16 | Date of today's steps: year 2, month, day | 14 |
| 17 | Number of songs. Each: name, tempo, key, slide, then 2 for each of the 16 beats | 15 |
| 18 | For each mascot, the last song open with it, in the same form with no name. Version 18 had only the name of a saved song | 18 |
| 19 | For each mascot, all-time counts, 4 each: beeps sent, minutes outside, people tracked, messages cleared, seconds taken to clear them, fish, carrots | 21 |
| 20 | Today's counts in the same form | 21 |
| 21 | For each mascot, friendship 2, in sixtieths of a point | 21 |
| 22 | Brightness of the backlight, in percent | 22 |
| 23 | The instrument of each saved song, then of the last song open with each mascot, as 0 to 5 in the order above | 23 |
| 24 | Contrast, below 0 as two's complement | 24 |

Outbox status is 0 for sending, 1 for sent, and 2 for failed. A message that was still being sent at power off loads as failed.

If the block would be too large, the oldest inbox messages are dropped first, then the oldest outbox messages.

An hour or minute of 255 means unknown. A month of 0 means the date is unknown. A strength of 127 in the outbox means none was reported.

## 14. The desktop bench

The bench is a window with several pagers that run the real product layer.

- It opens with three pagers in a line, 75 feet apart and already paired. The simulated radio reaches just under 100 feet, so the first and third can only reach each other through the middle one.
- Strength falls evenly from −30 dBm when touching to −90 dBm at the limit.
- Pagers can be added, up to 16, and removed.
- Each has buttons to move it north, east, south, or west by 5 feet (25 with Shift), and to turn it by 15 degrees (45 with Shift).
- Each can be turned onto either side and back. The window shows it as someone holding it that way would see it.
- Each can be set flat or tipped, still or moving, and with or without a view of the sky. "Moving" also makes steps.
- The knob works by scrolling, dragging, clicking, or the keyboard. The arrow keys tip the pager while a fish is being fought. In Speed Lock, F turns it upside down and back, S shakes it, T raps the table twice, and the left and right arrow keys turn it around.
- All speakers are mixed into the computer's sound.
- A pager's screen shakes in the window while its motor runs.
- Each pager's saved data is kept in a file in the user's application folder.

The bench uses the same storage format, protocol, and screens as the boards. It does not simulate collisions, noise, or the time a transmission takes.

## 15. The boards

### What both boards do the same way

- The screen is redrawn at most 24 times a second.
- Battery voltage is smoothed over 30 readings, one a second. The percentage moves only one way while charging or discharging, so it does not flicker.
- If startup fails, the backlight blinks on the RP2350 board, and the red light blinks on the Feather.

### RP2350 board, version 3

| Part | What is used |
|---|---|
| Processor | RP2354A, a two-core Arm Cortex-M33 with 2 MB of flash built in. The firmware uses one core |
| Radio | HT-RA62 module with an SX1262 |
| Screen | 128 × 64 ST7567 LCD with backlight |
| Motion and compass | SC7A20H and QMC5883P |
| Power | 2,000 mAh battery charged at 500 mA over USB |
| Board | 100 × 50 mm, 2 layers, about $32 in parts |

The compass has not been calibrated on this board.

One board has been built by hand, and every part was reported working in the wire test, with the radio patched by wire. The radio footprint in the current layout is corrected and confirmed. No board has been built from that layout, so the first order should be a small one.

### Feather nRF52840 breadboard

The first hardware platform: a Feather nRF52840 with separate modules, a 1,200 mAh battery charged at 200 mA, an LSM303AGR for motion and compass, and a PA1616S GPS. Its compass has a stored calibration. A carrier board for it exists as a schematic.

### ESP32-S3 board, version 2

A finished design, replaced by version 3 before any firmware was written. Its radio footprint is known to be wrong.

### Wire tests

Each board has a separate small program that checks the wiring without the pager. It shows the battery and USB, the switches, sensor ids and readings, a radio check, and GPS activity. The knob changes the contrast, pressing it shows the GPS page and then a page that calibrates the compass and tilt sensors in six steps, and Back starts and stops a short test message once a second. Two boards running it count each other's messages. The RP2350 version also buzzes once its clocks run, so a blank screen can be told apart from a chip that did not start.

## 16. Tools and tests

- **An art converter** turns PNG pictures into the screen's format. An editor extension previews them.
- **An image packer** makes the file that is dragged onto a board to install the firmware.
- **Automated tests** cover GPS, messages, pairing, relaying, locating, storage, screens, and the board drivers, on simulated parts.
- **A side-by-side test** gives this firmware and the earlier C firmware the same random input and compares every screen, sound, and saved byte. It leaves out ringtones, the look of Fishing, its opening page, and its calmer fish, the look of the main menu, the Peeple menu, Settings, and the song maker, the frame around the time, Starlina, Speed Lock, and the smaller pictures of the Beeple, which came later, and checks the song maker on its own.
- **3D cases** exist for several versions of the hardware.

The tests run on simulated hardware. They do not cover the code that is particular to each chip.

## 17. Known gaps

**Unfinished**

- Mascot descriptions, fish pictures, and several Farming pictures are placeholders.
- A contact cannot be deleted from the screen.

**Not confirmed on real hardware**

- Most of the Rust firmware. It starts and runs on the RP2350 board, but its parts have not been checked one by one. It has not been run on the Feather.
- North on the RP2350 board. Its compass is corrected for the board's own metal, but has not been checked against a known direction away from other metal.
- Which way the tilt sensor faces on the Feather. Until this is checked, Fishing may steer the wrong way, UPSIDE DOWN in Speed Lock may count the wrong way up, KNOCK KNOCK may not work, and the screen may turn upside down or at the wrong time.
- The time-to-full estimate on the RP2350 board. It still uses the Feather's smaller battery and slower charger.
