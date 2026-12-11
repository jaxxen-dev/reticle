/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

{ lib
, rustPlatform
, makeBinaryWrapper
, copyDesktopItems
, makeDesktopItem
}:

rustPlatform.buildRustPackage {
  pname = "reticle";
  inherit (import ./source.nix { inherit lib; }) version src cargoLock;

  cargoBuildFlags = [ "--package" "reticle" ];
  cargoTestFlags = [ "--package" "reticle" "--package" "reticle-core" ];

  nativeBuildInputs = [ makeBinaryWrapper copyDesktopItems ];

  desktopItems = [
    (makeDesktopItem {
      name = "reticle";
      desktopName = "Reticle";
      comment = "Show the crosshair overlay";
      exec = "reticle";
      icon = "reticle";
      categories = [ "Utility" ];
      keywords = [ "crosshair" "overlay" ];
    })
    (makeDesktopItem {
      name = "reticle-close";
      desktopName = "Reticle Close";
      comment = "Stop the crosshair overlay";
      exec = "reticle-close";
      icon = "reticle-close";
      categories = [ "Utility" ];
      keywords = [ "crosshair" "overlay" ];
    })
  ];

  postInstall = ''
    makeWrapper $out/bin/reticle $out/bin/reticle-close --add-flags stop
    for icon in reticle reticle-close; do
      install -Dm644 ${../icons}/$icon.svg $out/share/icons/hicolor/scalable/apps/$icon.svg
    done
  '';

  meta = {
    description = "Pixel-perfect crosshair overlay for Hyprland and other wlr-layer-shell compositors";
    license = lib.licenses.mit;
    mainProgram = "reticle";
    platforms = lib.platforms.linux;
  };
}
