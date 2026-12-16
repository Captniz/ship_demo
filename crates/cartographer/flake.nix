{
  description = "bevy flake";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs =
    {
      nixpkgs,
      rust-overlay,
      flake-utils,
      ...
    }:
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs {
          inherit system overlays;
        };
        nightlyRust = pkgs.rust-bin.nightly.latest.default.override {
          extensions = [ "rust-src" ];
        };
        stableRust = pkgs.rust-bin.stable.latest.default.override {
          extensions = [ "rust-src" ];
        };
        mkRustShell =
          rust:
          rustSrc:
          with pkgs;
          let
            runtimeLibraryPath = lib.makeLibraryPath [
              alsa-lib
              libudev-zero
              vulkan-loader
              libx11
              libxi
              libxcursor
              libxkbcommon
              wayland
	      pkgs.stdenv.cc.cc.lib
            ];
            cargoWithRuntime = writeShellScriptBin "cargo" ''
              export LD_LIBRARY_PATH="${runtimeLibraryPath}"
              exec ${rust}/bin/cargo "$@"
            '';
          in
          mkShell {
            buildInputs =
              [
                # Rust dependencies
                cargoWithRuntime
                rust
                pkg-config
		stdenv.cc.cc.lib
              ]
              ++ lib.optionals (lib.strings.hasInfix "linux" system) [
                # for Linux
                # Audio (Linux only)
                alsa-lib
                # Cross Platform 3D Graphics API
                vulkan-loader
                # For debugging around vulkan
                vulkan-tools
                # Other dependencies
                libudev-zero
                libx11
                libxcursor
                libxi
                libxrandr
                libxkbcommon
                wayland
                lld
                clang
              ];
            RUST_SRC_PATH = rustSrc;
            LD_LIBRARY_PATH = runtimeLibraryPath;
            shellHook = ''
              zeditor() {
                env -u LD_LIBRARY_PATH "$(type -P zeditor)" "$@"
              }
            '';
          };
      in
      {
        devShells = {
            default = mkRustShell nightlyRust "${nightlyRust}/lib/rustlib/src/rust/library";
            nightly = mkRustShell nightlyRust "${nightlyRust}/lib/rustlib/src/rust/library";
            stable = mkRustShell stableRust "${stableRust}/lib/rustlib/src/rust/library";
        };
      }
    );
}
