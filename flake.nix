/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

{
  description = "reticle: a pixel-perfect crosshair overlay for Hyprland, with a pixel editor";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      inherit (nixpkgs) lib;
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f: lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      packagesFor = pkgs: self.packages.${pkgs.stdenv.hostPlatform.system};
      reticleFor = pkgs: (packagesFor pkgs).reticle;
      editorFor = pkgs: (packagesFor pkgs).reticle-editor;
    in
    {
      overlays.default = final: _: {
        reticle = final.callPackage ./nix/reticle.nix { };
        reticle-editor = final.callPackage ./nix/reticle-editor.nix { };
      };

      packages = forAllSystems (pkgs:
        let
          reticle = pkgs.callPackage ./nix/reticle.nix { };
          reticle-editor = pkgs.callPackage ./nix/reticle-editor.nix { inherit reticle; };
          script = name: runtimeInputs: description: pkgs.writeShellApplication {
            name = "reticle-${name}";
            inherit runtimeInputs;
            runtimeEnv.CHECK_SCREENSHOT = ./scripts/check-screenshot.py;
            text = builtins.readFile (./scripts + "/${name}.sh");
            meta.description = description;
          };
        in
        {
          inherit reticle reticle-editor;
          default = reticle;
          headless-check = script "headless-check"
            (with pkgs; [ labwc hyprland grim python3 reticle ])
            "Check the overlay pixel by pixel in a headless Hyprland";
          center-check = script "center-check"
            (with pkgs; [ grim python3 reticle ])
            "Check the running overlay pixel by pixel on its own monitor";
        });

      apps = forAllSystems (pkgs: {
        default = {
          type = "app";
          program = lib.getExe (reticleFor pkgs);
          meta.description = "The crosshair overlay";
        };
        editor = {
          type = "app";
          program = lib.getExe (editorFor pkgs);
          meta.description = "The crosshair pixel editor";
        };
        headless-check = {
          type = "app";
          program = lib.getExe (packagesFor pkgs).headless-check;
          meta.description = "Check the overlay pixel by pixel in a headless Hyprland";
        };
        center-check = {
          type = "app";
          program = lib.getExe (packagesFor pkgs).center-check;
          meta.description = "Check the running overlay pixel by pixel on its own monitor";
        };
      });

      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [
            cargo
            rustc
            rustfmt
            clippy
            rust-analyzer
            nixpkgs-fmt
          ];
          env = (editorFor pkgs).compileEnv;
          LD_LIBRARY_PATH = lib.makeLibraryPath (editorFor pkgs).runtimeLibraries;
          shellHook = ''
            export PATH="$PWD/target/debug:$PATH"
          '';
        };
      });

      checks = forAllSystems (pkgs:
        let
          editor = editorFor pkgs;
          tree = lib.fileset.toSource {
            root = ./.;
            fileset = lib.fileset.unions [ ./crates ./flake.nix ./nix ];
          };
        in
        {
          inherit (packagesFor pkgs) reticle reticle-editor headless-check center-check;

          clippy = editor.overrideAttrs (old: {
            pname = "reticle-clippy";
            nativeBuildInputs = old.nativeBuildInputs ++ [ pkgs.clippy ];
            buildPhase = "cargo clippy --workspace --all-targets --offline -- -D warnings";
            installPhase = "touch $out";
            postFixup = "";
            doCheck = false;
          });

          rustfmt = pkgs.runCommand "reticle-rustfmt" { nativeBuildInputs = [ pkgs.rustfmt ]; } ''
            find ${tree}/crates -name '*.rs' -print0 | xargs -0 rustfmt --check --edition 2024
            touch "$out"
          '';

          nixpkgs-fmt = pkgs.runCommand "reticle-nixpkgs-fmt" { nativeBuildInputs = [ pkgs.nixpkgs-fmt ]; } ''
            nixpkgs-fmt --check ${tree}/flake.nix ${tree}/nix
            touch "$out"
          '';
        });

      formatter = forAllSystems (pkgs: pkgs.nixpkgs-fmt);
    };
}
