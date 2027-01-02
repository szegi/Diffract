# Building Diffract

## Requirements

- A current stable [Rust](https://rustup.rs), 1.95 or later
- **Windows**: Microsoft C++ Build Tools ("Desktop development with C++")
- **macOS**: Xcode Command Line Tools (`xcode-select --install`)
- **Linux**: a C compiler (`build-essential` on Debian and Ubuntu). To run, the app needs `libxkbcommon`, `libxkbcommon-x11` on X11, and a Vulkan or OpenGL driver, which desktop systems have.

## Build

```sh
cargo run --release                    # run the app
cargo build --release -p diffract      # just the program, in target/release/
```

Installers are made by [cargo-packager](https://github.com/crabnebula-dev/cargo-packager) and end up in `dist/`:

```sh
cargo install cargo-packager --version "^0.11" --locked
cargo build --release -p diffract
cargo packager --release -p diffract --formats nsis,wix      # Windows
cargo packager --release -p diffract --formats app,dmg       # macOS
cargo packager --release -p diffract --formats deb,appimage  # Linux
```

- **Windows, one click**: `build-windows.cmd` checks for Rust and the C++ tools, installs cargo-packager the first time, and puts `Diffract.exe` and the installers in `dist\`. The log goes to `build-log.txt`.
- **macOS, one app for Apple Silicon and Intel**: build for `aarch64-apple-darwin` and `x86_64-apple-darwin`, join the two programs with `lipo` into `target/release/diffract`, then make the installers. The workflow below shows the commands.
- **RPM**: `cargo install cargo-generate-rpm`, then `cargo generate-rpm -p crates/diffract-app`.

Builds are not signed.

## Tests

```sh
cargo test
```

The tests cover the parser, every comparison option, the table, large-file mode, and the JSON Patch output: patches are applied to the original document to check that they produce the modified one. The app's tests run it without a window: they click, type, drop files and look at the result. Set `DIFFRACT_SHOTS` to an existing folder to get pictures of what they see.

## Continuous integration and releases

`.github/workflows/build.yml` runs on every push to `main` and on pull requests. It checks the formatting and lints, runs the tests on Windows, macOS and Linux, builds all installers, and starts each built app with two files to check that it compares them.

To release:

1. Set the version in the `Cargo.toml` at the top, and run `cargo check` to update `Cargo.lock`.
2. Write `.github/release-notes/vX.Y.Z.md`.
3. Push the tag `vX.Y.Z`.

The workflow then creates a **draft** release with all installers and `SHA256SUMS.txt`. Check it on GitHub and press *Publish*.

## The animated pictures

The GIFs in `docs/` are recorded from the real app, without a window. This needs `ffmpeg`:

```sh
cargo test --release -p diffract films -- --ignored
```

## Layout

```
crates/diffract-core/src/   comparison engine (standard library only)
  json/          parser with source positions, writer
  path/          display paths and ignore patterns
  diff/          structural diff, options, moves, renames, JSON Patch
  seqdiff.rs     Myers diff with a patience fallback for large inputs
  sort/          sort rules for arrays and properties
  render/        pretty printer and row alignment
  table/         table view
  many.rs        one against many
  huge/          large-file mode: index, external sort, merge join
  session.rs     a finished comparison and what the app asks of it
crates/diffract-bigfile/src/  reading and searching files without loading them
  index.rs       sparse index of rows, made in the background
  rows.rs        where rows begin and end
  search.rs      text and regular expression search
crates/diffract-app/src/    desktop app
  app/           the window: collects actions and carries them out
  model/         documents, options, comparison and the list of differences
  views/         one module per view
  sidebar/       the list of differences and the details below it
  chrome/        toolbar, options, status bar, messages
  editor/        text editor for large documents
  code/          coloured JSON lines
  widgets/       buttons, grid, scrolling, icons
  theme/         colours and fonts
```

## How it works

[Architecture](ARCHITECTURE.md) explains it with diagrams: the life of a frame, a comparison step by step, large files, and where to start for common changes.
