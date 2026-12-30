#!/bin/sh
# Puts firmware on the RP2350 board over USB, on a Mac. The pager restarts as a drive when its
# serial port is set to 1200 baud. A board that is already a drive is used as it is.
set -eu

image=$1
drive=/Volumes/RP2350

ports() {
  ls /dev/cu.usbmodemBEEPER* 2>/dev/null || true
}

# Waits up to $1 seconds for the rest to be true.
wait_for() {
  tries=$(($1 * 5))
  shift
  until "$@"; do
    tries=$((tries - 1))
    [ "$tries" -gt 0 ] || return 1
    sleep 0.2
  done
}

is_drive() { [ -f "$drive/INFO_UF2.TXT" ]; }
is_pager() { [ -n "$(ports)" ]; }

[ -f "$image" ] || { echo "There is no $image. Build it first."; exit 1; }

if ! is_drive; then
  port=$(ports)
  if [ -z "$port" ]; then
    echo "No pager on USB. If it is plugged in, hold BOOTSEL (SW3), tap RESET (SW4), and try again."
    exit 1
  fi
  if [ "$(echo "$port" | wc -l)" -gt 1 ]; then
    echo "More than one pager is plugged in. Unplug all but one."
    exit 1
  fi
  echo "Restarting the pager for an update."
  # The port goes away as this runs, which can look like a failure.
  stty -f "$port" 1200 2>/dev/null || true
  # A pager that is stuck takes 15 seconds to give up on its main program.
  if ! wait_for 30 is_drive; then
    echo "It did not restart. Hold BOOTSEL (SW3), tap RESET (SW4), and try again."
    exit 1
  fi
fi

cp -X "$image" "$drive/"
echo "Copied. Waiting for the pager to start."
if wait_for 20 is_pager; then
  echo "Done. The pager is running."
else
  echo "The firmware was copied, but the pager has not come back on USB."
  exit 1
fi
