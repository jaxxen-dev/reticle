/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

{ lib
, rustPlatform
, fontconfig
, maple-mono
, wayland
, libxkbcommon
, libx11
, libxcursor
, libxi
, libxrandr
, libxcb
}:

let
  runtimeLibraries = [ wayland libxkbcommon libx11 libxcursor libxi libxrandr libxcb ];
  compileEnv = {
    RETICLE_FC_MATCH = "${lib.getBin fontconfig}/bin/fc-match";
    RETICLE_FALLBACK_FONT = "${maple-mono.NL-Variable}/share/fonts/truetype/MapleMonoNL[wght].ttf";
    RETICLE_FALLBACK_FAMILY = "Maple Mono NL";
  };
in
rustPlatform.buildRustPackage {
  pname = "reticle";
  version = (lib.importTOML ../Cargo.toml).workspace.package.version;

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [ ../Cargo.toml ../Cargo.lock ../crates ];
  };
  cargoLock.lockFile = ../Cargo.lock;

  env = compileEnv;

  # winit loads these with dlopen, and cargo unifies its wayland features into the overlay too.
  postFixup = ''
    for bin in $out/bin/reticle $out/bin/reticle-editor; do
      patchelf --add-rpath ${lib.makeLibraryPath runtimeLibraries} "$bin"
    done
  '';

  passthru = { inherit runtimeLibraries compileEnv; };

  meta = {
    description = "Pixel-perfect crosshair overlay for Hyprland, with a pixel editor";
    license = lib.licenses.mit;
    mainProgram = "reticle";
    platforms = lib.platforms.linux;
  };
}
