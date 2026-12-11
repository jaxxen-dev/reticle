/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

{ lib
, rustPlatform
, copyDesktopItems
, makeDesktopItem
, reticle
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
  pname = "reticle-editor";
  inherit (import ./source.nix { inherit lib; }) version src cargoLock;

  cargoBuildFlags = [ "--package" "reticle-editor" ];
  cargoTestFlags = [ "--package" "reticle-editor" ];

  nativeBuildInputs = [ copyDesktopItems ];

  env = compileEnv // { RETICLE_OVERLAY = lib.getExe reticle; };

  desktopItems = [
    (makeDesktopItem {
      name = "reticle-editor";
      desktopName = "Reticle Editor";
      comment = "Draw crosshairs for the reticle overlay";
      exec = "reticle-editor";
      icon = "reticle-editor";
      startupWMClass = "reticle-editor";
      categories = [ "Graphics" ];
      keywords = [ "crosshair" "pixel" "editor" ];
    })
  ];

  postInstall = ''
    install -Dm644 ${../icons/reticle-editor.svg} $out/share/icons/hicolor/scalable/apps/reticle-editor.svg
  '';

  # winit loads these with dlopen.
  postFixup = ''
    patchelf --add-rpath ${lib.makeLibraryPath runtimeLibraries} $out/bin/reticle-editor
  '';

  passthru = { inherit runtimeLibraries compileEnv; };

  meta = {
    description = "Pixel editor for reticle's crosshairs";
    license = lib.licenses.mit;
    mainProgram = "reticle-editor";
    platforms = lib.platforms.linux;
  };
}
