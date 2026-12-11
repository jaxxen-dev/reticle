# SPDX-License-Identifier: MIT
# Copyright (C) 2026 Jaxxen

# shellcheck shell=bash
set -euo pipefail

# Unix socket paths are limited to 108 bytes, and Hyprland nests its own under the runtime
# directory, so it has to be short.
work=$(mktemp -d -p "${TMPDIR:-/tmp}" rc.XXXXXX)
home=$work/home
mkdir -p "$home/.config"
chmod 700 "$work"
labwc_pid=
hypr_pid=
failures=0

cleanup() {
  local status=$?
  for pid in $hypr_pid $labwc_pid; do
    kill "$pid" 2>/dev/null || true
    for _ in $(seq 50); do
      kill -0 "$pid" 2>/dev/null || break
      sleep 0.1
    done
  done
  if [ "$status" -eq 0 ]; then
    rm -rf "$work"
  else
    echo "Kept $work for its logs: hyprland.log, labwc.log and reticle.log."
  fi
}
trap cleanup EXIT

isolation=(
  PATH="$PATH"
  HOME="$home"
  XDG_RUNTIME_DIR="$work"
  XDG_CONFIG_HOME="$home/.config"
  XDG_DATA_HOME="$home/.local/share"
  XDG_STATE_HOME="$home/.local/state"
  XDG_CACHE_HOME="$home/.cache"
  DBUS_SESSION_BUS_ADDRESS=disabled:
  LIBSEAT_BACKEND=none
  AQ_DRM_DEVICES=/nonexistent
)

isolated() {
  env -i "${isolation[@]}" "$@"
}

wait_for() {
  for _ in $(seq 100); do
    [ -e "$1" ] && return 0
    sleep 0.1
  done
  echo "timed out waiting for $1" >&2
  exit 1
}

cat >"$work/hyprland.lua" <<'EOF'
hl.monitor({ output = "", mode = "preferred", position = "auto", scale = 1 })
hl.config({
  animations = { enabled = false },
  cursor = { invisible = true },
  ecosystem = { no_update_news = true, no_donation_nag = true },
  misc = {
    disable_hyprland_logo = true,
    disable_splash_rendering = true,
    disable_watchdog_warning = true,
    disable_hyprland_guiutils_check = true,
    force_default_wallpaper = 0,
    background_color = "rgb(404040)",
  },
  xwayland = { enabled = false },
})
EOF

echo "Starting a headless labwc with Hyprland nested inside it, in $work"
(exec env -i "${isolation[@]}" WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 labwc) \
  >"$work/labwc.log" 2>&1 &
labwc_pid=$!
wait_for "$work/wayland-0"

(exec env -i "${isolation[@]}" WAYLAND_DISPLAY=wayland-0 HYPRLAND_NO_SD_VARS=1 \
  HYPRLAND_NO_SD_NOTIFY=1 HYPRLAND_NO_CRASHREPORTER=1 Hyprland -c "$work/hyprland.lua") \
  >"$work/hyprland.log" 2>&1 &
hypr_pid=$!
wait_for "$work/wayland-1"
wait_for "$work/hypr"
signature=$(ls "$work/hypr")
wait_for "$work/hypr/$signature/.socket.sock"

on_hypr() {
  isolated WAYLAND_DISPLAY=wayland-1 HYPRLAND_INSTANCE_SIGNATURE="$signature" "$@"
}

monitor() {
  on_hypr hyprctl eval "hl.monitor({ output = \"$1\", mode = \"$2@60\", position = \"$3\", scale = $4 })" >/dev/null
  sleep 0.5
}

overlay() {
  on_hypr reticle stop >/dev/null 2>&1
  on_hypr reticle "$@" >>"$work/reticle.log" 2>&1 &
  sleep 0.8
}

check() {
  local output=$1 crosshair=$2 label=$3
  shift 3
  echo "$label"
  on_hypr grim -o "$output" -t ppm "$work/shot.ppm"
  if ! python3 "$CHECK_SCREENSHOT" "$work/shot.ppm" "$crosshair" "$@"; then
    failures=$((failures + 1))
  fi
}

layers() {
  on_hypr hyprctl layers | grep -c "namespace: reticle" || true
}

on_hypr hyprctl output create headless TEST-A >/dev/null
on_hypr hyprctl output create headless TEST-B >/dev/null
monitor TEST-A 2560x1440 2000x0 1
monitor TEST-B 1920x1080 5000x0 1.5

presets=$(on_hypr reticle presets | cut -d' ' -f1)
export_dir=$work/presets
mkdir -p "$export_dir"

overlay -o TEST-A
for preset in $presets; do
  on_hypr reticle use "$preset" >/dev/null
  cp "$home/.local/share/reticle/crosshair.kdl" "$export_dir/$preset.kdl"
  sleep 0.4
  check TEST-A "$export_dir/$preset.kdl" "2560x1440, scale 1, $preset (switched live)"
done

on_hypr reticle toggle
sleep 0.4
hidden=$(layers)
on_hypr reticle toggle
sleep 0.4
shown=$(layers)
if [ "$hidden" = 0 ] && [ "$shown" = 1 ]; then
  echo "toggle hides and shows the crosshair"
else
  echo "toggle failed: $hidden layers while hidden, $shown while shown"
  failures=$((failures + 1))
fi

cat >"$work/custom.kdl" <<'EOF'
name "Custom"
scale 3
palette {
    "#" "#ff0000"
    o "#00ff0080"
}
pixels """
    #..
    .o.
    ..#
    """
EOF
overlay -o TEST-A -c compact --center up-left
check TEST-A "$export_dir/compact.kdl" "2560x1440, scale 1, compact, centered up-left" \
  --center up-left
overlay -o TEST-A -c compact-2px --center up-left
check TEST-A "$export_dir/compact-2px.kdl" "2560x1440, scale 1, compact-2px, centered up-left" \
  --center up-left

monitor TEST-A 1921x1081 2000x0 1
overlay -o TEST-A -c "$work/custom.kdl" --offset-x 5 --offset-y -3
check TEST-A "$work/custom.kdl" "1921x1081, scale 1, pixel size 3, offset 5,-3" 5 -3
sed -i 's/#ff0000/#0000ff/' "$work/custom.kdl"
sleep 0.4
check TEST-A "$work/custom.kdl" "the same file, edited while shown" 5 -3

overlay -o TEST-A -c cross-2px
check TEST-A "$export_dir/cross-2px.kdl" "1921x1081, scale 1, cross-2px"
overlay -o TEST-A -c cross-2px --center up-left
check TEST-A "$export_dir/cross-2px.kdl" "1921x1081, scale 1, cross-2px, centered up-left" \
  --center up-left

overlay -o TEST-B -c cross-outlined
check TEST-B "$export_dir/cross-outlined.kdl" "1920x1080, scale 1.5, cross-outlined"
overlay -o TEST-B -c scope
check TEST-B "$export_dir/scope.kdl" "1920x1080, scale 1.5, scope"

monitor TEST-B 1920x1080 5000x0 2
overlay -o TEST-B -c t
check TEST-B "$export_dir/t.kdl" "1920x1080, scale 2, t"

on_hypr hyprctl output remove TEST-B >/dev/null
sleep 0.5
on_hypr hyprctl output create headless TEST-B >/dev/null
monitor TEST-B 1920x1080 5000x0 2
sleep 0.8
check TEST-B "$export_dir/t.kdl" "the same output, unplugged and plugged back in"

on_hypr reticle-close >/dev/null 2>&1
sleep 0.4
if [ "$(layers)" = 0 ] && on_hypr reticle stop 2>&1 | grep -q "not running"; then
  echo "reticle-close stops the overlay"
else
  echo "reticle-close failed: the overlay is still running"
  failures=$((failures + 1))
fi

if [ "$failures" -ne 0 ]; then
  echo "$failures checks failed."
  exit 1
fi
echo "All checks passed."
