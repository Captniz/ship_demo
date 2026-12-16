# Bevy Project

Small Bevy project using Rust edition 2024.

## Cargo

The repository includes `rust-toolchain.toml`, so rustup selects nightly Rust
by default:

```bash
rustup toolchain install nightly
cargo run
cargo build
cargo build --release
```

The release profile uses extra optimization (`lto = "thin"` and one codegen
unit). The custom `wasm-release` profile can be selected with:

```bash
cargo build --profile wasm-release
```

## Nix

Nix users can enter one of the development shells:

```bash
nix develop .#nightly
nix develop .#stable
```

The nightly shell is also the default:

```bash
nix develop
```

The shells provide Rust, `rust-src`, `pkg-config`, and the native libraries
needed by Bevy's dynamic linking, Vulkan, and X11 support.
Check the selected compiler with:

```bash
rustc --version
cargo --version
```

`nix develop .#stable` uses the stable Rust binaries supplied by Nix. The
`rust-toolchain.toml` nightly setting applies to rustup, not to those Nix
binaries.

The shell also provides a `zeditor` wrapper that avoids exposing the project's
library path to Zed itself. The shell's `cargo` command restores that path
automatically, so Cargo works from Zed's integrated terminal without any
manual exports:

```bash
cargo run
```

## Without Nix

Nix is optional. Install Rust with rustup and install the native Bevy
dependencies using the operating system's package manager. The
`dynamic_linking` feature requires Vulkan, X11, and `pkg-config` development
libraries to be available.

To explicitly use stable Rust through rustup:

```bash
rustup toolchain install stable
cargo +stable run
```

## Important files

- `Cargo.toml` — package dependencies and Cargo build profiles
- `Cargo.lock` — locked dependency versions
- `rust-toolchain.toml` — rustup's default nightly toolchain
- `flake.nix` — reproducible nightly and stable Nix development shells
- `shell.nix` — legacy `nix-shell` environment

## Ship demos

From the workspace root, start the interactive ship demo with:

```bash
cargo run --bin demo-play
```

The demo displays the generated map in 3D and logs each step in Cartographer's
overlay console. Press **Space** to advance a round, **1-9** for demo events,
**D** to switch between Camper, Stalker, and Traitor, and **Q** or **Escape**
to quit. The mouse orbits and zooms the map; **F1** toggles free-camera controls.
