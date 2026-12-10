# SPDX-License-Identifier: MIT
# Copyright (C) 2026 Jaxxen

# shellcheck shell=bash
set -euo pipefail

crosshair=${XDG_DATA_HOME:-$HOME/.local/share}/reticle/crosshair.kdl
offset_x=0
offset_y=0
center=down-right
while [ $# -gt 0 ]; do
  case $1 in
    --offset-x) offset_x=$2; shift 2 ;;
    --offset-y) offset_y=$2; shift 2 ;;
    --center) center=$2; shift 2 ;;
    -h | --help)
      echo "usage: reticle-center-check [CROSSHAIR.kdl] [--offset-x PIXELS] [--offset-y PIXELS]"
      echo "                            [--center down-right|up-left]"
      echo "Checks the running overlay on its monitor, pixel by pixel, against the crosshair file"
      echo "(the active crosshair by default). Keep the screen still while it runs."
      exit 0
      ;;
    *) crosshair=$1; shift ;;
  esac
done

reticle_monitor() {
  hyprctl -j layers | python3 -c '
import json, sys
for monitor, info in json.load(sys.stdin).items():
    if any(layer["namespace"] == "reticle" for layers in info["levels"].values() for layer in layers):
        print(monitor)
        break
'
}

wait_for_monitor() {
  for _ in $(seq 50); do
    [ "$(reticle_monitor)" = "$1" ] && return 0
    sleep 0.1
  done
  echo "the crosshair did not $2 in time" >&2
  exit 1
}

if [ ! -f "$crosshair" ]; then
  echo "There is no $crosshair to check against. Make one with reticle use <preset>," >&2
  echo "or pass the crosshair file the overlay is showing." >&2
  exit 1
fi

monitor=$(reticle_monitor)
if [ -z "$monitor" ]; then
  echo "No crosshair is showing. Start reticle, or toggle it on, and run this again." >&2
  exit 1
fi

work=$(mktemp -d)
hidden=0
cleanup() {
  if [ "$hidden" = 1 ]; then
    reticle toggle
  fi
  rm -rf "$work"
}
trap cleanup EXIT

# Screenshots until two in a row agree around the center, so fades and moving scenes are
# never compared.
still_shot() {
  rm -f "$work/$1.ppm" "$work/previous.ppm"
  for _ in $(seq 25); do
    grim -o "$monitor" -t ppm "$work/$1.ppm"
    if [ -f "$work/previous.ppm" ] &&
      python3 "$CHECK_SCREENSHOT" "$work/$1.ppm" "$crosshair" "$offset_x" "$offset_y" \
        --center "$center" --same "$work/previous.ppm"; then
      return 0
    fi
    mv "$work/$1.ppm" "$work/previous.ppm"
    sleep 0.2
  done
  echo "The screen keeps changing around the crosshair. Pause the game or pick a still scene." >&2
  exit 1
}

echo "Checking the crosshair on $monitor against $crosshair"
still_shot shown
reticle toggle
hidden=1
wait_for_monitor "" "hide"
still_shot hidden
reticle toggle
hidden=0
wait_for_monitor "$monitor" "come back"

python3 "$CHECK_SCREENSHOT" "$work/shown.ppm" "$crosshair" "$offset_x" "$offset_y" \
  --center "$center" --background "$work/hidden.ppm"
