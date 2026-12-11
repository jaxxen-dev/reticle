<!-- SPDX-License-Identifier: MIT
  -- Copyright (C) 2026 Jaxxen
  -->

# AGENTS.md

Rules for any agent working in this repository, assuming no prior context. Read
this file and `README.md` completely before taking any action.

## What reticle is

A crosshair overlay for Hyprland and other wlr-layer-shell compositors, with a
pixel editor. `README.md` is the user documentation: keep it true whenever
behavior changes.

## Layout

- `crates/core` (`reticle-core`): the crosshair model and its KDL format
  (`crosshair.rs`), placement and drawing into `ARGB8888` buffers (`raster.rs`),
  the presets embedded from `crates/core/presets/` (`presets.rs`), every path
  (`paths.rs`), the single-instance lock (`instance.rs`) and the placement
  options that `reticle` takes and the editor passes to the overlay it starts
  (`placement.rs`).
- `crates/overlay` (`reticle`): the CLI and the Wayland overlay, built on
  smithay-client-toolkit and calloop.
- `crates/editor` (`reticle-editor`): the editor, built on iced with the
  tiny-skia renderer only.
- `nix/reticle.nix` builds the `reticle` package (the overlay and
  `reticle-close`, a wrapper for `reticle stop`), and `nix/reticle-editor.nix`
  the `reticle-editor` package, both from `nix/source.nix`. Each installs its
  desktop entries and its icons from `icons/`: 16 × 16 pixel art of the default
  preset, crisp at multiples of 16 px. `flake.nix` has the packages, overlay,
  apps, dev shell and checks. The dev shell puts `target/debug` first on
  `PATH`, so `reticle` there is whatever `cargo build` last built.
- `scripts/headless-check.sh` and `scripts/check-screenshot.py` are the
  end-to-end check behind `nix run path:.#headless-check`.
  `scripts/center-check.sh` (`nix run path:.#center-check`) checks the overlay on
  the author's own display; agents run it only inside a headless session.
- `ci.sh` runs the steps of every job in `.github/workflows/check.yml`. GitHub
  runs only `lint` and `flake`; the jobs marked `if: false` run only in
  `ci.sh`. `.semgrep/reticle.yml` holds rules for this repository's invariants,
  and `.semgrep/reticle.rs` the cases `semgrep --test` checks them against.
  `deny.toml` configures cargo-deny and `.gitleaks.toml` gitleaks.

## Rules

- Never run the overlay or the editor on the author's real display. Run them
  only inside an isolated headless compositor, the way `headless-check` does:
  `env -i`, a private `XDG_RUNTIME_DIR` and `HOME`, `DBUS_SESSION_BUS_ADDRESS`
  disabled, no `DISPLAY`. Hyprland needs `HYPRLAND_NO_SD_VARS=1` there, or it
  rewrites the session's systemd environment. A process started in the
  background must be `exec`ed, so its PID can be killed. Run any binary of this
  repository under `env -i`, even for `--help`: a stale build may not know the
  flag and open a window. Point `HOME` and `XDG_DATA_HOME` at scratch too, since
  paths fall back to the home directory in the user database. Take each program
  path from `nix build 'nixpkgs#<name>^out'` and check that it is a single
  executable: a package with several outputs prints several paths, and a
  stray path in a sourced file once started Hyprland in the author's session.
  Before driving a process, check its `/proc/<pid>/environ` for the private
  `XDG_RUNTIME_DIR` and `HOME`. Stop test processes by PID, never by pattern:
  the author's own overlay may be running.
- Centering is the product. The crosshair is centered in physical pixels
  (`raster::origin`): exactly when its size and the screen's are both even or
  both odd, otherwise half a pixel down and right, or up and left with
  `--center up-left`. `raster::Parity` holds the "not recommended for" advice
  that the editor, `reticle presets` and the README show; keep them in step. Any
  change that touches placement, scaling or buffers must pass `headless-check`.
- Nothing renders with the GPU. The overlay uses `wl_shm`, the editor uses
  tiny-skia through softbuffer, so the Nix build runs outside NixOS. Do not
  enable iced's `wgpu` feature.
- The editor embeds no font. Its text uses the face fontconfig resolves for
  `monospace` (`font.rs`, through `fc-match`, whose Nix path the package bakes in
  as `RETICLE_FC_MATCH`). When that fails or names fontconfig's stock DejaVu Sans
  Mono, the package uses `maple-mono.NL-Variable` instead (`RETICLE_FALLBACK_FONT`
  and `RETICLE_FALLBACK_FAMILY`); other builds keep DejaVu or fall back to iced's
  generic monospace. Keep the layout working with wide
  monospace faces. The editor package also bakes in the overlay's path as
  `RETICLE_OVERLAY`, so Start works without `reticle` on `PATH`.
- The crosshair format stays readable and backward compatible: files written by
  earlier versions must keep loading.
- The editor never writes the active crosshair unless the user applies, or has
  turned on applying every change.
- Comments are minimal. Keep one only where a fluent reader would not see what
  the code does.
- Every file starts with an MIT SPDX header for Jaxxen. Files that cannot hold
  one are annotated in `REUSE.toml`.
- The semgrep rules hold the invariants above: signals only from
  `instance.rs`, files written only by `Crosshair::save` or as the lock, nothing
  deleted but saved crosshairs, nothing in `/tmp`, only the documented
  environment variables, no shell. A change to one of those changes its rule
  and its cases.
- Every job in `.github/workflows/check.yml` passes before any commit is
  proposed: run `./ci.sh` once the changes are staged, or, until then, its
  commands with `path:.` in place of `.`.
