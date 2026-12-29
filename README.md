<p align="center"><img src="crates/diffract-app/assets/icon.png" width="88" alt=""></p>
<h1 align="center">Diffract</h1>
<p align="center">A desktop app that compares JSON by structure, not by text.<br>Windows, macOS and Linux. Works offline: your data never leaves your computer.</p>
<p align="center">
  <a href="https://github.com/szegi/Diffract/actions/workflows/build.yml"><img src="https://github.com/szegi/Diffract/actions/workflows/build.yml/badge.svg" alt="Build status"></a>
</p>

![Loading two versions of an order and stepping through the differences](docs/overview.gif)

See the result side by side, inline, or as a list. Click a difference and both documents jump to it, down to the exact text in the editors.

## Download

Get the latest version from [Releases](https://github.com/szegi/Diffract/releases/latest).

| System | File |
|---|---|
| Windows 10 and 11 | `…_x64-setup.exe`, or the `.msi` |
| Windows, without installing | `…_x64-portable.exe` |
| macOS 10.15 or newer, Apple Silicon and Intel | `…_universal.dmg` |
| Debian 12, Ubuntu 22.04 or newer | `…_amd64.deb` |
| Fedora and other RPM systems | `….x86_64.rpm` |
| Other Linux | `….AppImage` |

The builds are not signed with a paid certificate, so the system asks you to confirm the first start:

- **Windows**: in the SmartScreen window choose *More info*, then *Run anyway*.
- **macOS**: open the app once, then go to *System Settings → Privacy & Security* and choose *Open Anyway*. Or run `xattr -dr com.apple.quarantine /Applications/Diffract.app`.
- **AppImage**: make it executable with `chmod +x Diffract*.AppImage`.

`SHA256SUMS.txt` in each release lets you check a download.

## What it does

### Shows what really changed

![Selecting an invisible-character difference, a rename, a change inside a JSON string, a moved item and a date change](docs/changes.gif)

- **Moved** items and **renamed** properties are shown as such, not as removed plus added.
- **Invisible differences** are explained: a no-break space, a zero-width character, or `ó` typed as `o` plus an accent.
- **JSON, JWT and base64 inside strings** are decoded and compared field by field.
- **Numbers and dates** show how far apart they are: `+6.5, +20%` or `+2 days 9 h`.
- Numbers are compared exactly, so long IDs such as `9007199254740993` are never mixed up.

### Shows only the fields you care about

![Filtering both documents by property name and by value](docs/filter.gif)

Type part of a name or value. Nested fields keep their structure, and only the matching differences are counted.

### Groups repeated differences

![Expanding a group of price changes that repeat across items](docs/groups.gif)

"`items[*].price` changed in 59 of 240 items" is one line, not 59.

### Shows lists as a table

![Table view with changed rows only, sorted by price](docs/table.gif)

Any array of objects becomes a table with one row per item. Changed cells show the old and new value.

### Compares one file with many

![Comparing prod.json with dev, staging and prod-eu](docs/many.gif)

One row per difference, one column per file. Click a cell to open that pair side by side.

### Ignores noise and sorts lists

![Ignoring a timestamp and adding a sort rule by name](docs/options.gif)

Ignore paths such as `**.timestamp`, property order, array order, letter case or small number differences. Sort any array by text, number or date before comparing.

### Handles files larger than memory

![Comparing two files of 3 million records each](docs/large.gif)

Read and search files of any size: a 2 GB file opens at once and is searched as fast as the disk can read it. NDJSON files and big JSON arrays are matched by key straight from disk. Two 920 MB files with 4 million records each took 13 seconds and 144 MB of memory on a two-core machine.

### And also

JSON Patch (RFC 6902), text and Markdown export, formatting and minifying, comments and trailing commas, light and dark themes, and keyboard shortcuts for everything common. The [guide](docs/GUIDE.md) covers it all.

## Quick start

1. Drop two files on the window, or paste into the two editors.
2. Press <kbd>F7</kbd> to go to the next difference and <kbd>Shift</kbd>+<kbd>F7</kbd> to go back.
3. Select a difference and choose *Ignore this path* if it is noise.

## Build it yourself

You need [Rust](https://rustup.rs). Then:

```sh
cargo run --release
```

On Windows you can double-click `build-windows.cmd` to get the program and its installers. [Building](docs/BUILDING.md) has the details and the tests. [Architecture](docs/ARCHITECTURE.md) explains how the code works, with diagrams.

Diffract is written in Rust, window included: the interface uses [egui](https://github.com/emilk/egui) and draws itself, without a browser engine. The comparison engine has no dependencies.

## License

[MIT](LICENSE)
