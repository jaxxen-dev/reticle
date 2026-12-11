<!-- SPDX-License-Identifier: MIT
  -- Copyright (C) 2026 Jaxxen
  -->

# reticle

A pixel-perfect crosshair overlay for Hyprland, with a small pixel editor for
drawing your own. It works on any compositor with wlr-layer-shell, and it is
packaged with Nix.

![The editor][editor]

- **Exactly centered.** The crosshair's middle pixel lands on the screen's middle
  pixel, the same one games aim at (`width / 2`). An even-sized crosshair on an
  even-sized screen is centered to the exact half pixel. See
  [Centering](#centering).
- **Sharp at any scale.** reticle draws in physical pixels, so a crosshair pixel is
  a screen pixel at scale 1, 1.25, 1.5 or 2. Each crosshair pixel can also be
  drawn as a larger block.
- **Out of the way.** It sits on the overlay layer above fullscreen games, lets
  every click through and never takes keyboard focus.
- **Live.** reticle reloads the active crosshair as soon as it changes, whether
  the editor, `reticle use` or a text editor changed it.
- **A pixel editor.** It has a pencil, eraser, fill and color picker, mirroring,
  undo, an actual-size preview, and buttons to start and stop the overlay.
- **16 presets**, from a dot to a scope, and a short evidence-based guide to
  [choosing one](#choosing-a-crosshair).
- **Your font.** The editor uses whatever fontconfig picks for `monospace`, so it
  follows your theme.
- **No GPU needed.** Both programs render on the CPU, so `nix run` works on any
  distribution.

## Running it

```
nix run github:jaxxen-dev/reticle
```

That shows the crosshair until you stop it. The editor is its own package:

```
nix run github:jaxxen-dev/reticle#editor
```

To install both with Home Manager, add the flake as an input:

```nix
inputs.reticle.url = "github:jaxxen-dev/reticle";
```

Then, in a module that has the flake's inputs:

```nix
nixpkgs.overlays = [ inputs.reticle.overlays.default ];
home.packages = with pkgs; [ reticle reticle-editor ];
```

Without the overlay, the same packages are
`inputs.reticle.packages.${pkgs.stdenv.hostPlatform.system}.reticle` and
`.reticle-editor`. The `reticle` package has the `reticle` and `reticle-close`
commands, and `reticle-editor` the editor. Each comes with desktop entries and
icons, so launchers such as rofi list Reticle, Reticle Close and Reticle Editor.

## Hyprland

A key to show and hide the crosshair, a layer rule so it appears without an
animation, and a window rule that floats the editor:

```lua
hl.bind("SUPER + SHIFT + C", hl.dsp.exec_cmd("reticle toggle"))
hl.layer_rule({ match = { namespace = "^reticle$" }, no_anim = true })
hl.window_rule({ match = { class = "^reticle-editor$" }, float = true })
```

`reticle toggle` starts the overlay if it is not running yet, so the key is all
you need. With a `hyprland.conf` instead of Lua, the key looks like this:

```
bind = SUPER SHIFT, C, exec, reticle toggle
```

To keep the crosshair out of screen shares and recordings, add
`no_screen_share = true` to the layer rule. While the crosshair is shown,
Hyprland cannot scan a fullscreen game out directly, as with any overlay. Hide
it when you do not need it.

## Commands

| Command | What it does |
| --- | --- |
| `reticle` | Show the crosshair until stopped. |
| `reticle toggle` | Hide or show the running overlay, or start one. |
| `reticle stop` | Stop the running overlay. |
| `reticle-close` | Stop the running overlay, like `reticle stop`. |
| `reticle edit` | Open the editor, if the `reticle-editor` package is installed. |
| `reticle presets` | List the built-in presets. |
| `reticle use <preset or file>` | Make a preset or a crosshair file the active crosshair. |

`reticle`, and `reticle toggle` when it starts one, take these options:

| Option | Meaning |
| --- | --- |
| `-o`, `--output <name>` | The monitor to draw on, such as `DP-1`. By default the compositor picks one; Hyprland picks the focused monitor. |
| `-c`, `--crosshair <preset or file>` | Show this instead of the active crosshair. A file is still reloaded when it changes. |
| `--offset-x <pixels>`, `--offset-y <pixels>` | Move the crosshair right and down by that many physical pixels. Negative values move it left and up. |
| `--center <down-right\|up-left>` | Which way the crosshair goes when it cannot sit exactly on the center. See [Centering](#centering). The default is `down-right`. |

`reticle edit` takes the same options except `-c`, and the editor starts the
overlay with them.

One overlay runs per Wayland display. It follows its monitor when the monitor
is unplugged and plugged back in.

## The editor

Left click paints and right click erases. The green lines on the grid cross at
the aim point, and the bar under the grid shows where the pointer is relative to
it.

- **Pencil** (`B`), **Eraser** (`E`), **Fill** (`G`) and **Pick** (`I`, which takes
  a color from the grid). Mirroring is on by default, so one stroke draws all four
  arms.
- Colors come from the swatches, the colors already in the crosshair, a hex
  field or the RGBA sliders. Colors can be translucent.
- **Grid** changes the size (up to 128 × 128), the pixel size (each crosshair
  pixel drawn as up to 16 × 16 screen pixels) and moves the drawing with the
  arrows or the arrow keys. Pixels moved or resized past an edge come back when
  you move or grow back, until you draw again. A note says which games the
  size is [not recommended for](#centering).
- **Actual size** shows the crosshair at its real size on dark, light or split
  backgrounds.
- **Overlay** starts the overlay, with the options `reticle edit` was given, and
  stops it. **Apply** (`Ctrl+S`) makes the drawing
  the active crosshair, and the running overlay shows it at once. With **Apply
  every change right away** on, every stroke goes straight to the screen.
- **Save** keeps the drawing in your own crosshairs under its name, and asks
  before replacing a different crosshair saved under the same file name. The
  menu at the top loads presets and saved crosshairs. It lists a saved file that
  does not load as one that cannot, and picking it shows why. Loading is
  undoable. While the drawing comes from one of your saved crosshairs,
  **Delete** removes that file after asking. The presets are built into the
  program, which Nix keeps read-only, so they cannot be deleted.

`Ctrl+Z` undoes and `Ctrl+Shift+Z` or `Ctrl+Y` redoes.

The editor's text uses the font `fc-match monospace` names, which NixOS and Home
Manager set with `fonts.fontconfig.defaultFonts.monospace`. If fontconfig
resolves nothing, the Nix package falls back to Maple Mono NL from nixpkgs (834
KiB); other builds use any monospace font they find.

## Crosshair files

The active crosshair is `$XDG_DATA_HOME/reticle/crosshair.kdl`
(`~/.local/share/reticle/crosshair.kdl` by default), and the editor saves
crosshairs to `$XDG_DATA_HOME/reticle/crosshairs/`. A crosshair
is a small [KDL](https://kdl.dev) file:

```kdl
name "Plus"
scale 1
palette {
    "#" "#00ff00"
    k "#000000"
}
pixels """
    ..kkk..
    ..k#k..
    kkk#kkk
    k#####k
    kkk#kkk
    ..k#k..
    ..kkk..
    """
```

- `pixels` is the grid, one row per line of a multi-line string. The
  indentation of the closing `"""` is removed from every row. All rows have the
  same length, and both sides are between 1 and 128.
- `.` is transparent. Every other character must be a key in `palette`, and
  rows cannot contain spaces.
- Each palette entry is one character and a color: `#rgb`, `#rgba`, `#rrggbb`
  or `#rrggbbaa`. Colors, and keys that aren't letters such as `"#"`, need
  quotes, because a bare `#` starts a KDL keyword.
- `scale` (1 to 16, default 1) draws each pixel as a `scale` × `scale` block.
- `name` is optional.

## Centering

A screen 2560 pixels wide has its true center on the line between pixels 1279
and 1280. Modern games (Direct3D 10 and later, Vulkan, OpenGL) aim at that
line: the center of the 3D image is window coordinate `width / 2`
([OpenGL](https://registry.khronos.org/OpenGL-Refpages/gl4/html/glViewport.xhtml)),
and pixel centers sit half a pixel past whole coordinates
([Direct3D 10](https://learn.microsoft.com/en-us/windows/win32/direct3d10/d3d10-graphics-programming-guide-resources-coordinates)).
Direct3D 9 put pixel centers on whole coordinates, so its games aim at pixel
1280 itself.

- An even-sized crosshair can straddle the line exactly, so it suits modern
  games, and is not recommended for Direct3D 9 games.
- An odd-sized crosshair has a middle pixel, so it suits Direct3D 9 games, and
  is not recommended for modern games, where it can only be half a pixel off.
- reticle centers what it can exactly. When it cannot, the crosshair goes half
  a pixel down and right, putting an odd crosshair's middle pixel on pixel
  1280, or up and left with `--center up-left`.

Games' own crosshairs differ on that last point: Valve's Source SDK picks pixel
1280 ([code](https://raw.githubusercontent.com/ValveSoftware/source-sdk-2013/master/src/game/client/hud_crosshair.cpp)),
and Minecraft the pixel up and left of the line
([MC-157252](https://mojira.dev/MC-157252)). The size that counts is the one on
screen: the grid size times the pixel size. `--offset-x` and `--offset-y` move
the crosshair further if a game centers its view differently.

To check the placement on your own screen, show the crosshair over a still
scene and run:

```
nix run github:jaxxen-dev/reticle#center-check
```

It hides the crosshair for a moment and compares screenshots with and without
it, pixel by pixel around the center, against the active crosshair or a file
you pass. It reports where the middle pixel landed or, if the crosshair is off,
where it is instead. Pass it the same `--offset-x` and `--offset-y` you gave
reticle. It finds the monitor with `hyprctl` and takes screenshots with `grim`;
with Hyprland's `ecosystem.enforce_permissions`, allow that `grim` to use
screencopy.

## Choosing a crosshair

No controlled study has tested crosshair shapes, so this rests on what players
settle on and on nearby research.

- **Small, thin and static.** Among 811 active Counter-Strike 2 professionals,
  most use size 1 (54%) and a negative gap (98%), so the arms meet in a small
  solid plus. Only 9% use an outline and 8% a center dot
  ([csdb.gg, December 2026](https://csdb.gg/data/pro-crosshairs/)). `compact` and
  `compact-2px` follow that.
- **Green or cyan.** The same players pick green (30%) and cyan (25%) most and
  red almost never. An outline helps when a game mixes bright and dark scenes.
- **Color vision.** Most color blindness confuses red with green, so prefer
  cyan, yellow, white or magenta
  ([Game Accessibility Guidelines](https://gameaccessibilityguidelines.com/ensure-no-essential-information-is-conveyed-by-a-fixed-colour-alone/)).
- **Spread weapons.** Overwatch players use a circle to show the spread of
  shotgun-like weapons and a dot or small cross for precise ones
  ([Blizzard forums](https://us.forums.blizzard.com/en/overwatch/t/best-kind-of-reticle/79217)).
  `circle` adds a center dot to the circle.
- **Motion sickness.** A static point at the center of the view reduced
  sickness in some studies
  ([IEEE VR 2018](https://ieeexplore.ieee.org/document/8446210/),
  [JMIR Serious Games 2021](https://games.jmir.org/2021/3/e18020/)) but not in
  another ([arXiv 2103.05200](https://arxiv.org/pdf/2103.05200)), and most of
  this work is in VR. `pinpoint` or `dot` is a cheap thing to try.
- **When the center is the wrong place.** Third-person games may not aim at the
  screen's center; move the crosshair with `--offset-x` and `--offset-y`.
  Players report that games without a crosshair, such as Escape from Tarkov,
  fire along the swaying barrel instead, and that some block or ban overlays,
  so check a game's rules first.

## Presets

| Name | Preset | Size | Parity |
| --- | --- | --- | --- |
| `cross-2px` | Cross, 2 px (the default) | 20 × 20 | even |
| `cross-outlined` | Cross, outlined | 19 × 19 | odd |
| `cross` | Cross | 17 × 17 | odd |
| `cross-dot` | Cross with dot | 17 × 17 | odd |
| `compact-2px` | Compact, 2 px | 6 × 6 | even |
| `compact` | Compact | 5 × 5 | odd |
| `dot` | Dot | 4 × 4 | even |
| `pinpoint` | Pinpoint | 3 × 3 | odd |
| `t` | T | 21 × 21 | odd |
| `plus` | Plus | 7 × 7 | odd |
| `circle` | Circle | 18 × 18 | even |
| `x` | X | 12 × 12 | even |
| `corners` | Corners | 16 × 16 | even |
| `chevron` | Chevron | 12 × 12 | even |
| `pincer` | Pincer | 16 × 12 | even |
| `scope` | Scope | 81 × 81 | odd |

Odd presets are not recommended for modern games, and even ones are not
recommended for Direct3D 9 games; see [Centering](#centering).

## How it works

The overlay is a wlr-layer-shell surface on the overlay layer, named `reticle`.
It is anchored to every edge of its monitor with an exclusive zone of -1, so it
covers the whole monitor regardless of bars, and it has an empty input region
and no keyboard interactivity. Its buffer is shared memory at the monitor's
physical resolution. With `wp_fractional_scale_v1` and `wp_viewporter` that
holds at fractional scales too. Only the crosshair's pixels are ever drawn or
damaged.

The running overlay holds a lock on `$XDG_RUNTIME_DIR/reticle-<display>.lock`
and writes its PID there. `reticle toggle` sends it `SIGUSR1` and `reticle stop`
sends it `SIGTERM`. It watches the crosshair's directory with inotify.

The editor from the Nix package starts the overlay from the `reticle` package,
whether or not it is on `PATH`. Other builds look next to the editor, then on
`PATH`.

When fontconfig's `monospace` is DejaVu Sans Mono, its stock default, the
editor from the Nix package uses Maple Mono NL instead.

## Development

```
nix develop path:.
cargo test --workspace
nix flake check path:.
```

In the dev shell, `cargo build` puts this tree's `reticle` and `reticle-editor`
on `PATH`, built with the same font settings as the package.
`nix shell path:.#reticle path:.#reticle-editor` gives the packaged commands
instead.

`./ci.sh` runs every check: formatting and lints, `nix flake check`, the
headless check below, static analysis (semgrep with the rules in `.semgrep/`,
gitleaks and zizmor), the dependency audits (cargo-deny with `deny.toml`, and
vulnix) and a rebuild that must come out bit for bit the same. It reads the
commands from `.github/workflows/check.yml`, so they live in one place, and asks
before running a workflow or `flake.lock` that changed since `origin/main`. Nix
sees only the files git tracks, so stage new files first. GitHub runs the lint
and flake check jobs, and every Monday at 9 AM Central opens a pull request
that updates `flake.lock`; the jobs marked `if: false` run only in `./ci.sh`.

`nix run path:.#headless-check` checks the overlay end to end, without touching
your session. It starts a headless labwc with Hyprland nested inside it, each
with its own runtime directory, home and no session bus. It then runs the
overlay on virtual monitors at 2560 × 1440, 1921 × 1081, scale 1.5 and scale 2,
switches through every preset, toggles, unplugs a monitor, and compares every
pixel of every screenshot with the expected crosshair. It needs a GPU render
node, as Hyprland does.

[editor]: https://raw.githubusercontent.com/jaxxen-dev/repo-images/main/reticle/editor.png
