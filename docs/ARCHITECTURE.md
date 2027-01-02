# Architecture

This document is for people who want to change Diffract. It explains how the parts fit together and where to look for things. How to build and test is in [Building](BUILDING.md), what the app does is in the [guide](GUIDE.md).

**Contents**

1. [The shortest version](#1-the-shortest-version)
2. [Three crates](#2-three-crates)
3. [The window and its modules](#3-the-window-and-its-modules)
4. [One frame: views ask, the app acts](#4-one-frame-views-ask-the-app-acts)
5. [Background work](#5-background-work)
6. [One comparison, step by step](#6-one-comparison-step-by-step)
7. [How differences are found](#7-how-differences-are-found)
8. [Printed documents and rows](#8-printed-documents-and-rows)
9. [Drawing large documents](#9-drawing-large-documents)
10. [Files that do not fit in memory](#10-files-that-do-not-fit-in-memory)
11. [Tests](#11-tests)
12. [How to change things](#12-how-to-change-things)
13. [Rules worth keeping](#13-rules-worth-keeping)

## 1. The shortest version

Diffract is one native program written in Rust. The window is drawn with [egui](https://github.com/emilk/egui), which draws the whole interface again for every frame.

```mermaid
flowchart LR
    text["Two texts"] --> compare["compare()<br>on a background thread"]
    options["Options"] --> compare
    compare --> session["Session<br>differences, printed documents, rows"]
    session --> views["Views<br>draw what is on screen"]
    views -->|"Action"| app["App::apply()<br>changes the state"]
    app --> text
    app --> options
```

Three ideas explain most of the code:

- **The engine knows nothing about the window.** It takes two texts and options and returns a `Session` that answers questions.
- **Views do not carry anything out themselves.** They push an `Action`, and one function carries them all out.
- **Slow work belongs on another thread.** Comparing, file dialogs, loading, saving and searching run elsewhere and are picked up when they are done. A few things still [block the window](#what-still-blocks-the-window).

A good order for a first read: [`app/mod.rs`](../crates/diffract-app/src/app/mod.rs), [`app/action.rs`](../crates/diffract-app/src/app/action.rs), [`session.rs`](../crates/diffract-core/src/session.rs), [`compare.rs`](../crates/diffract-core/src/compare.rs), and then the view you are interested in.

## 2. Three crates

```mermaid
flowchart TD
    app["<b>diffract-app</b><br>window, views, editor, settings"]
    core["<b>diffract-core</b><br>parser, comparison, tables,<br>comparison of record files"]
    big["<b>diffract-bigfile</b><br>reading and searching files<br>without loading them"]
    app --> core
    app --> big
    app --> egui["eframe / egui, rfd, arboard, serde"]
    big --> regex["memchr, regex"]
```

| Crate | What it is for | Depends on |
| --- | --- | --- |
| [`diffract-core`](../crates/diffract-core/src/lib.rs) | Everything about JSON and differences | The standard library only |
| [`diffract-bigfile`](../crates/diffract-bigfile/src/lib.rs) | Showing rows of a text file of any size, and finding text in it. It does not know what JSON is | `memchr`, `regex` |
| [`diffract-app`](../crates/diffract-app/src/lib.rs) | The desktop program | Both of the above, `eframe` and a few small libraries |

The two libraries do not know each other and never see egui. Both can be tested, and used, without a window.

Two types from [`side.rs`](../crates/diffract-core/src/side.rs) are everywhere: `Side` is `Left` (the Original) or `Right` (the Modified), and `Sides<T>` holds one `T` for each and is indexed with a `Side`. They replace pairs of variables such as `left_text` and `right_text`.

Inside `diffract-core`, `compare` and `session` put the parts together:

| Module | What it does |
| --- | --- |
| [`json/`](../crates/diffract-core/src/json/mod.rs) | Parser, the tree of `Node`s, writing JSON |
| [`path/`](../crates/diffract-core/src/path/mod.rs) | Paths into a document, and the patterns that match them (ignored paths, sort rules) |
| [`decode.rs`](../crates/diffract-core/src/decode.rs), [`sort/`](../crates/diffract-core/src/sort/mod.rs) | What happens to a tree before it is compared |
| [`diff/`](../crates/diffract-core/src/diff/mod.rs), [`seqdiff.rs`](../crates/diffract-core/src/seqdiff.rs) | Finding the differences ([section 7](#7-how-differences-are-found)) |
| [`render/`](../crates/diffract-core/src/render/mod.rs) | Printing both documents and lining them up ([section 8](#8-printed-documents-and-rows)) |
| [`groups.rs`](../crates/diffract-core/src/groups.rs) | Differences that repeat across the items of an array, listed as one |
| [`table/`](../crates/diffract-core/src/table/mod.rs) | An array of objects from both documents as rows and columns |
| [`many.rs`](../crates/diffract-core/src/many.rs) | One document against several others |
| [`huge/`](../crates/diffract-core/src/huge/mod.rs) | Record files that do not fit in memory ([section 10](#10-files-that-do-not-fit-in-memory)) |
| [`transform.rs`](../crates/diffract-core/src/transform.rs) | Format, minify and sort one document |

These modules are not strict layers. `diff::Options` also holds display settings such as the indentation and the field filter, so `diff` and `render` use each other.

## 3. The window and its modules

![The window with its parts numbered](architecture/window.png)

| | Part | Code in `crates/diffract-app/src/` |
| --- | --- | --- |
| 1 | Toolbar: views, field filter, commands | [`chrome/toolbar.rs`](../crates/diffract-app/src/chrome/toolbar.rs); the options panel below it is [`chrome/options.rs`](../crates/diffract-app/src/chrome/options.rs) |
| 2 | The current view, here one side of the side-by-side diff | [`views/diff/split.rs`](../crates/diffract-app/src/views/diff/split.rs) |
| 3 | Overview strip with every difference | [`widgets/rail.rs`](../crates/diffract-app/src/widgets/rail.rs) |
| 4 | Gap: this document has no line in the row | `LinePainter::paint_gap` in [`views/diff/line.rs`](../crates/diffract-app/src/views/diff/line.rs) |
| 5 | One line: colours, emphasis, badges, selection | [`views/diff/line.rs`](../crates/diffract-app/src/views/diff/line.rs) and [`code/`](../crates/diffract-app/src/code/mod.rs) |
| 6 | Counts, filters and navigation | [`sidebar/mod.rs`](../crates/diffract-app/src/sidebar/mod.rs) |
| 7 | List of differences | [`sidebar/list.rs`](../crates/diffract-app/src/sidebar/list.rs), filled by [`model/changes.rs`](../crates/diffract-app/src/model/changes.rs) |
| 8 | Details of the selected difference | [`sidebar/detail.rs`](../crates/diffract-app/src/sidebar/detail.rs) |
| 9 | Status bar | [`chrome/status_bar.rs`](../crates/diffract-app/src/chrome/status_bar.rs) |

The modules of the app form layers. The upper ones use the lower ones:

```mermaid
flowchart TD
    app["<b>app/</b><br>the frame loop, carrying out actions,<br>background work"]
    app --> show
    subgraph show["What is drawn"]
        views["<b>views/</b><br>one module per view"]
        sidebar["<b>sidebar/</b>"]
        chrome["<b>chrome/</b><br>toolbar, options, status, messages"]
    end
    show --> model["<b>model/</b><br>documents, options, comparison,<br>list of differences"]
    show --> parts
    model --> parts
    subgraph parts["Building blocks"]
        editor["<b>editor/</b><br>text editor"]
        code["<b>code/</b><br>coloured JSON lines"]
        widgets["<b>widgets/</b><br>scrolling, grid, buttons"]
        theme["<b>theme/</b><br>colours, fonts"]
    end
```

Not everything follows the arrows:

- Everything that is drawn uses the `Action` type, which lives in `app/`. This is deliberate.
- `model/` and [`settings.rs`](../crates/diffract-app/src/settings.rs) use each other, because the settings are part of the model.

[`task.rs`](../crates/diffract-app/src/task.rs) and [`format.rs`](../crates/diffract-app/src/format.rs) are small helpers, and [`report.rs`](../crates/diffract-app/src/report.rs) writes the Markdown report from the model.

What the app knows is kept in two places:

- **`Model`** ([`model/mod.rs`](../crates/diffract-app/src/model/mod.rs)) is what several views share: the settings, both documents, the latest comparison, and which difference is selected.
- **Each view's own struct** (`DiffViews`, `TableView`, `ManyView`, `LargeView`) keeps what only that view needs, such as how far it is scrolled.

`Settings` ([`settings.rs`](../crates/diffract-app/src/settings.rs)) is the part of the model that survives a restart. It is written to `Diffract/settings.json` in the user's configuration folder whenever it has changed. A settings file that cannot be read is never overwritten: it is renamed, and the app says so. If even that fails, nothing is saved until the next start.

A single setting that is not understood gets its default, and a copy of the file is kept.

The documents are not saved between starts, except after a crash. [`app/recovery.rs`](../crates/diffract-app/src/app/recovery.rs) writes copies of unsaved documents to a folder of this process, a few seconds after a change, and `on_exit` removes it. The folder has a locked file in it. At a start without files, a folder whose lock is free belongs to a process that crashed, and its documents are restored. A folder is tried twice at most, in case its documents are what the app stops at.

Closing the window asks about documents that somebody changed and did not save ([`app/closing.rs`](../crates/diffract-app/src/app/closing.rs)). Text that was only opened or pasted does not count. Every edit gives the text a new `TextState` ([`editor/state.rs`](../crates/diffract-app/src/editor/state.rs)) and undo returns to the earlier one, so a document is unsaved when its state is not the one that was opened or saved last.

Files are saved through [`replace.rs`](../crates/diffract-app/src/replace.rs): the new content is written to a second file beside the old one, and takes its place only when it is complete on the disk. A document remembers the `Encoding` its file had.

Replacing a whole document (open, paste, drop, clear) also discards the undo history of its editor. [`app/replacing.rs`](../crates/diffract-app/src/app/replacing.rs) keeps what was replaced, and brings it back from the message on screen or when the editor has nothing left to undo.

### Starting and failing

[`main.rs`](../crates/diffract-app/src/main.rs) passes the files from the command line to `run` in [`lib.rs`](../crates/diffract-app/src/lib.rs), which sets up the window and the graphics. At most two files are opened. `DIFFRACT_SMOKE_FILE` names a file that gets the counts of the first comparison, so that the build can check that an installed app works.

A panic in a `Task` becomes a message in the window. A panic on the interface thread ends the program: `run` catches it and shows a message, and the next start restores unsaved documents. Every panic is written to `crash.txt` beside the settings ([`crash.rs`](../crates/diffract-app/src/crash.rs)), because release builds for Windows have no console and no logger is installed.

## 4. One frame: views ask, the app acts

egui calls `App::ui` in [`app/mod.rs`](../crates/diffract-app/src/app/mod.rs) for every frame. It always does the same things in the same order:

```mermaid
sequenceDiagram
    participant E as egui
    participant A as App
    participant B as Background work
    participant V as Toolbar, sidebar, view
    participant M as Model
    E->>A: ui()
    A->>B: receive(): is anything done?
    B-->>A: file events, a new comparison
    A->>M: take the results in
    A->>A: handle_close()
    A->>A: handle_shortcuts()
    A->>V: draw(model, &mut actions)
    V->>M: read what to show
    V-->>A: actions, for example Select(12)
    loop for each action
        A->>M: apply(action)
    end
    A->>A: save_settings()
```

Clicking a difference in the sidebar shows what this looks like in code. The sidebar only says what the user wants:

```rust
actions.push(Action::Select(change));
```

`App::apply` in [`app/apply.rs`](../crates/diffract-app/src/app/apply.rs) is one `match` over all actions, and it does the work:

```rust
Action::Select(change) => self.select_and_show(Some(change)),
```

This has three advantages. [`app/action.rs`](../crates/diffract-app/src/app/action.rs) lists nearly everything the interface can do. Views borrow the model without fighting the borrow checker. And tests can carry out an action without finding the button for it.

Some controls edit a value in place, because that is how egui works: a switch in the options panel gets `&mut bool`. The view then pushes an action such as `OptionsEdited`, so that what follows from the edit still happens in `apply`. For this the toolbar, the options, the sidebar, the editors and the large-file view get `&mut Model`. The diff, table and many views get `&Model`.

A few things are handled where they happen and not in `apply`: dropped files ([`app/drops.rs`](../crates/diffract-app/src/app/drops.rs)), Ctrl+F, and copying selected text with Ctrl+C.

## 5. Background work

egui draws a frame only when something happens. So work on another thread has to do two things at the end: hand over its result, and ask for a frame. `Task<T>` in [`task.rs`](../crates/diffract-app/src/task.rs) does both, even when the work panics.

| Work | Started by | Mechanism |
| --- | --- | --- |
| Comparing the two documents | [`app/comparing.rs`](../crates/diffract-app/src/app/comparing.rs) | `Task` |
| Format, Minify and Sort | [`app/rewriting.rs`](../crates/diffract-app/src/app/rewriting.rs) | `Task`. The result is thrown away if the text changed in the meantime |
| File dialogs, reading and writing files | [`app/files.rs`](../crates/diffract-app/src/app/files.rs) | A list of `Task`s that end in a `FileEvent` |
| Building a table, comparing one with many | [`views/table.rs`](../crates/diffract-app/src/views/table.rs), [`views/many.rs`](../crates/diffract-app/src/views/many.rs) | `Task` kept in the view |
| Comparing record files | [`huge/job.rs`](../crates/diffract-core/src/huge/job.rs) | `Job` with shared progress that can be cancelled |
| Indexing and searching a large file | [`diffract-bigfile`](../crates/diffract-bigfile/src/lib.rs) | Results grow in shared state while the thread runs. Dropping the owner stops it |

`App::receive` takes in files and the comparison. The results of the table, many and large-file views are taken in by their own `show`, so they wait until the view is visible.

The `Comparer` starts a comparison after every edit, but not for every key pressed:

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Waiting: schedule()
    Waiting --> Running: the pause is over
    Running --> Idle: done, the result is shown
    Running --> Stopping: schedule()
    Stopping --> Waiting: stopped, there is no result
    Stopping --> Running: stopped, and the pause is already over
```

The pause is 0 after a click, 0.35 seconds while somebody types in an option, and 0.22 to 0.9 seconds while somebody types in a document, depending on its size. Every further `schedule()` starts the wait over. Only one comparison runs at a time. `schedule()` sets a flag that the running one looks at between its steps, and the next one waits for it to end.

A comparison is of certain `Inputs`: two `TextState`s and the options. When only the `Display` part of the options changed, such as the indentation, `Outcome::displayed` lays the finished comparison out again without comparing. Exports wait until the comparison on screen has the current inputs.

Until a new comparison is there, the views show the previous one. Its spans belong to the text as it was, so they can be off while somebody types. The previous comparison also stays in memory, which is why a view that is not shown must not hold on to an `Arc<Comparison>`.

Parsing and comparing are recursive, and a document may be nested 4,000 levels deep. That is why comparisons run inside `with_big_stack` ([`input.rs`](../crates/diffract-core/src/input.rs)), and why a finished `Comparison` is even dropped on a thread with a large stack ([`model/comparison.rs`](../crates/diffract-app/src/model/comparison.rs)).

`with_big_stack` **waits** for its thread. It gives work a deeper stack, but does not move it to the background. On the interface thread it has to be inside a `Task`.

### What still blocks the window

These run on the interface thread today. Moving one of them into a `Task` is welcome, adding another is not:

- Copying a patch or a document as shown, building the Markdown report ([`app/export.rs`](../crates/diffract-app/src/app/export.rs)), and opening a record from the large-file view.
- Reading the visible rows of a large file. The index keeps each read small, but a slow or remote disk is felt.

## 6. One comparison, step by step

`compare(left, right, &options)` in [`session.rs`](../crates/diffract-core/src/session.rs) is the entrance to the engine.

```mermaid
flowchart TD
    subgraph read["read(): once for each document"]
        parse["<b>json::parse</b><br>text to a tree of Node"] --> decode["<b>decode::decode_tree</b><br>JSON, JWT and base64 inside strings"]
        decode --> sort["<b>sort::apply</b><br>the sort rules"]
    end
    read --> nodes
    subgraph nodes["compare_nodes()"]
        diff["<b>diff::diff</b><br>changes, JSON Patch,<br>layout hints for the right document"]
        diff --> print["<b>render::print</b>, twice<br>lines that know their change"]
        print --> align["<b>render::align</b><br>rows with a line of each document"]
    end
    nodes --> session["<b>Session</b><br>counts, groups, inline lines"]
```

A text that is empty or not valid JSON ends at `read`. Then `Outcome::session` is `None`, and `Outcome::documents` says why.

These are the types you will meet most:

```mermaid
classDiagram
    direction LR
    class Outcome {
        documents: Sides~Document~
        session: Option~Session~
        elapsed: Duration
    }
    class Session {
        cmp: Comparison
        counts: KindCounts
        groups: Groups
        line(row, side)
        inline_line(index)
        patch()
        table(id)
    }
    class Comparison {
        changes: Vec~Change~
        hidden: Vec~bool~
        change_rows: Vec~Option~
        printed: Sides~Printed~
        rows: Vec~Row~
    }
    class Change {
        kind: ChangeKind
        left_path, right_path
        left_value, right_value
        left_span, right_span
    }
    class Node {
        value: Value
        span: Span
        decoded: Option~Decoded~
    }
    Outcome *-- Session
    Session *-- Comparison
    Session *-- "2" Node : trees
    Comparison *-- "*" Change
```

- A **`Node`** remembers its **`Span`**: where it was in the source text. That is how "Show in editors" can select the right characters.
- A **change is known by its index** in `Comparison::changes`. The selected difference and the owner of a line use this number. It is valid only for that comparison, so after a new one the app looks the selected difference up again by its path and kind (`show_comparison` in [`app/navigation.rs`](../crates/diffract-app/src/app/navigation.rs)). Actions carry a `ChangeId` instead, which also names the comparison, and `apply` ignores one that is out of date. Whatever keeps a bare number from one frame to the next has to forget it in `forget_changes`, which `show_comparison` calls.
- The app has a `Comparison` of its own in [`model/comparison.rs`](../crates/diffract-app/src/model/comparison.rs). It wraps the `Outcome` and adds what drawing needs, such as the widest line. Three more names exist twice: `Document` (in the engine the state of a parsed text, in the app what is being edited), `Outcome` (of a comparison, and of comparing record files) and `FilterMode` (the app has its own, so that the engine does not need `serde`).

## 7. How differences are found

The code is in [`diff/`](../crates/diffract-core/src/diff/mod.rs). Two types share the work:

- **`Cmp`** decides whether two values are equal *under the options*. It has two methods that must always agree: `equal` ([`cmp.rs`](../crates/diffract-core/src/diff/cmp.rs)) and `hash` ([`hash.rs`](../crates/diffract-core/src/diff/hash.rs)). Values that are equal must have the same hash. The opposite may fail: the same hash only suggests a pair, and `Walk` still goes into it.
- **`Walk`** ([`walk.rs`](../crates/diffract-core/src/diff/walk.rs)) goes through both trees together. It keeps track of the paths, and it records every `Change` along with the JSON Patch operations that make it.

```mermaid
flowchart TD
    node["Walk::node(left, right)"] --> ignored{"Path ignored?"}
    ignored -->|yes| skip["Nothing to record"]
    ignored -->|no| decoded{"Decoded from a string<br>on one side only?"}
    decoded -->|yes| modified["Modified change"]
    decoded -->|no| what{"What are they?"}
    what -->|"two objects"| object["<b>object.rs</b><br>pair properties by name"]
    object --> renames["<b>renames.rs</b><br>pair what is left when the values are alike"]
    what -->|"two arrays"| array{"Does order count?"}
    array -->|yes| ordered["<b>array.rs</b><br>sequence diff over item hashes"]
    ordered --> moves["<b>moves.rs</b><br>removed here, added there: moved"]
    array -->|"no, or a match key is set"| unordered["<b>unordered.rs</b><br>pair by key, hash or likeness"]
    what -->|"anything else"| equal["Cmp::equal, or a Modified change"]
    object -.->|"each pair"| node
    ordered -.->|"each pair"| node
    unordered -.->|"each pair"| node
```

Arrays are the interesting part, because an item has no name that says which one it was before:

![Pairing the items of two arrays](architecture/array.svg)

1. [`seqdiff.rs`](../crates/diffract-core/src/seqdiff.rs) compares the lists of hashes with Myers' algorithm. For inputs that are very large and very different it first splits them at items that occur once on each side. With a number tolerance hashes cannot tell which numbers are close enough, so [`tolerant.rs`](../crates/diffract-core/src/diff/tolerant.rs) runs the same algorithm on the items themselves. Where order does not count, [`matching.rs`](../crates/diffract-core/src/diff/matching.rs) then looks for the largest number of equal pairs, because one number can be close to several.
2. What was deleted and inserted at the same place is paired when it looks like the same item. Scalars pair with scalars and arrays with arrays, in order. For objects [`similar.rs`](../crates/diffract-core/src/diff/similar.rs) decides: the same identifier (`id`, `uuid`, `sku` and so on) or half of the properties in common. An item whose identifier exists elsewhere on the other side is never paired with a different one. One object replaced by one with the same property names counts as edited too, unless it has an identifier or occurs elsewhere.
3. An item removed in one place and added in another becomes one `Moved` change.
4. The rest is `Removed` or `Added`.

Arrays whose order does not count never report moves.

## 8. Printed documents and rows

The diff views do not show the source texts. They show both trees printed again in the same layout, so that formatting makes no difference. [`render/printer.rs`](../crates/diffract-core/src/render/printer.rs) prints them. The right document gets `Hints`: the order of properties and items that lines it up with the left one.

While it prints, the printer notes for every line which change it belongs to, its `Owner`. Then [`render/align.rs`](../crates/diffract-core/src/render/align.rs) puts the lines into rows:

![Two printed documents and the rows that line them up](architecture/rows.svg)

A `Row` is only two line numbers. The side-by-side view draws rows as they are. The inline view uses a second list, `InlineLine`, where a row with a difference gives one line for each document.

A document can have millions of lines, so [`render/printed.rs`](../crates/diffract-core/src/render/printed.rs) does not keep a `String` for each of them:

![All lines share one string](architecture/printed.svg)

What is needed only until the rows and the inline lines are made is kept in a separate list, which `finish_aligning` throws away. `Session::new` calls it last; `align` and `inline_lines` panic after it. If you add something to a line, think about which of the two it belongs in.

## 9. Drawing large documents

No view lays out all lines. The rows of a view all have the same height, 20 points for lines of text, so the scroll position says which rows are visible, and only those are read and laid out:

![Only the rows on screen are drawn](architecture/visible-rows.svg)

- **[`widgets/scroll.rs`](../crates/diffract-app/src/widgets/scroll.rs)** replaces egui's scroll area for long content. egui keeps positions as `f32`, which is too coarse for millions of rows, and it cannot keep two panes in step.
- **[`editor/`](../crates/diffract-app/src/editor/mod.rs)** is our own text editor, because egui's lays the whole text out. [`buffer.rs`](../crates/diffract-app/src/editor/buffer.rs) is the text with an index of its lines, [`commands.rs`](../crates/diffract-app/src/editor/commands.rs) changes it, [`history.rs`](../crates/diffract-app/src/editor/history.rs) is undo, [`input.rs`](../crates/diffract-app/src/editor/input.rs) turns keys into commands, and [`view.rs`](../crates/diffract-app/src/editor/view.rs) draws it.
- **[`code/`](../crates/diffract-app/src/code/mod.rs)** turns one line of JSON into coloured text: tokens, invisible characters made visible, and the selected part. The diff views and the viewer for large files both use it. egui draws text in the order of memory, so [`code/bidi.rs`](../crates/diffract-app/src/code/bidi.rs) puts Hebrew and Arabic into the order of the screen, and translates between places on screen and in the text.
- **Very long lines** are cut in the diff views. The editor lays out only the part of them that is visible.

Two things still depend on the number of differences: the overview strip goes through all of them in every frame, and typing in the filter of the list builds the list again.

Whoever paints a control instead of using one from egui also has to do what egui would have done: keyboard focus, input methods for languages such as Japanese ([`editor/input.rs`](../crates/diffract-app/src/editor/input.rs)), and `widget_info` for screen readers.

## 10. Files that do not fit in memory

The view "Large files" does two separate things. Neither ever holds a file in memory.

### Comparing two record files

[`huge/`](../crates/diffract-core/src/huge/mod.rs) compares files with one JSON record per line, or one big array, by a key field. This is a merge join over indexes that are sorted on disk:

```mermaid
flowchart TD
    subgraph one["index_file(): one thread for each file"]
        scan["<b>scan.rs</b><br>find the next record"] --> entry["<b>index.rs</b><br>key, place in the file, fingerprint"]
        entry --> batch["Batch in memory<br>at most 400,000 entries or 64 MB"]
        batch -->|"full: sort and write"| run["<b>runs.rs</b><br>sorted run files"]
    end
    run --> merge["<b>Merger</b><br>all runs of a file in key order"]
    merge --> join["<b>join.rs</b><br>both files in step"]
    join -->|"fingerprints differ"| again["<b>reader.rs</b><br>read the two records again"]
    again --> diff["The normal diff::diff"]
    diff --> out["Outcome: counts, fields, samples,<br>and a report file"]
```

![Joining two sorted indexes](architecture/merge-join.svg)

The fingerprint is `Cmp::hash`, so it follows the options like everything else. With a number tolerance the hash leaves numbers out, and then every pair of records is read and compared.

Run files and the report are in a temporary folder that belongs to the `Outcome` and disappears with it ([`work_dir.rs`](../crates/diffract-core/src/huge/work_dir.rs)). The memory that is needed depends on the batch size and on the largest record, not on the size of the files.

### Reading and searching

The viewer in [`views/large/viewer/`](../crates/diffract-app/src/views/large/viewer/mod.rs) shows files with the help of `diffract-bigfile`:

![The sparse index of a large file](architecture/sparse-index.svg)

- [`index.rs`](../crates/diffract-bigfile/src/index.rs) reads the file once in the background and keeps a mark about every 256 KB (`STRIDE`). The first rows can be shown right away, and the scroll bar grows while the index does.
- [`rows.rs`](../crates/diffract-bigfile/src/rows.rs) decides where a row ends. The index and the reader both use it, so they always agree.
- [`file.rs`](../crates/diffract-bigfile/src/file.rs) finds rows by number, by line, or by position in the file.
- [`search.rs`](../crates/diffract-bigfile/src/search.rs) goes through the file in blocks of 4 MB. It counts all hits and keeps the first 100,000 (`MAX_HITS`).

Files up to 50 MB are loaded into the editors. When you open a larger one there, the app offers this view instead (`MOST_LOADED` in [`app/files.rs`](../crates/diffract-app/src/app/files.rs)).

## 11. Tests

| What | Where | Good to know |
| --- | --- | --- |
| Comparison | [`diffract-core/src/tests/`](../crates/diffract-core/src/tests/mod.rs) | `assert_patch_roundtrip` applies the patch to the left document and checks that the right one comes out |
| Parser, tables, record files | `tests.rs` in `json/`, `table/` and `huge/` | |
| Large files | [`diffract-bigfile/src/tests.rs`](../crates/diffract-bigfile/src/tests.rs) | |
| The app | [`diffract-app/src/app/tests/`](../crates/diffract-app/src/app/tests/mod.rs) | Runs the real app without a window |

`Driver` in [`app/tests/driver.rs`](../crates/diffract-app/src/app/tests/driver.rs) clicks, types and drags like a person:

```rust
let mut driver = Driver::new();
driver.set_documents(r#"{"a": 1}"#, r#"{"a": 2}"#);
driver.set_view(View::Split);
assert_eq!(driver.total(), Some(1));
driver.shot("my-change");
```

`settle` waits for background work. If you add some, add it to `is_idle` as well, or tests will look too early. `shot` saves a picture when `DIFFRACT_SHOTS` names a folder, which is the quickest way to see what you did. The driver finds controls by the label they give to screen readers, so a control without `widget_info` cannot be clicked in a test.

## 12. How to change things

| I want to change… | Start in |
| --- | --- |
| what counts as equal | [`diff/cmp.rs`](../crates/diffract-core/src/diff/cmp.rs) and [`diff/hash.rs`](../crates/diffract-core/src/diff/hash.rs) |
| which array items are paired | [`diff/array.rs`](../crates/diffract-core/src/diff/array.rs), [`diff/similar.rs`](../crates/diffract-core/src/diff/similar.rs) |
| how documents are printed or lined up | [`render/`](../crates/diffract-core/src/render/mod.rs) |
| what is recognised inside strings | [`decode.rs`](../crates/diffract-core/src/decode.rs) |
| words used for differences | [`model/labels.rs`](../crates/diffract-app/src/model/labels.rs) |
| colours | [`theme/palette.rs`](../crates/diffract-app/src/theme/palette.rs) |
| a keyboard shortcut | [`app/shortcuts.rs`](../crates/diffract-app/src/app/shortcuts.rs); keys of the editor are in [`editor/input.rs`](../crates/diffract-app/src/editor/input.rs) |
| what dropping a file does | [`app/drops.rs`](../crates/diffract-app/src/app/drops.rs) |
| exports | [`app/export.rs`](../crates/diffract-app/src/app/export.rs); the Markdown report is [`report.rs`](../crates/diffract-app/src/report.rs) |

### Platform differences

| | |
| --- | --- |
| Dropping files | Only Windows says where the pointer is during a drag. Elsewhere a file goes to the side that is blank or was used last |
| Windows Subsystem for Linux | `run` prefers X11, because the Wayland server there leaves the frame of a maximized window behind |
| macOS | "Open With" is switched off in [`assets/Info.plist`](../crates/diffract-app/assets/Info.plist) |
| Fonts | Read from known system paths in [`theme/fonts.rs`](../crates/diffract-app/src/theme/fonts.rs), with egui's own behind them |

### Add a comparison option

1. Add a field with a comment and a default to `Options` in [`diff/options.rs`](../crates/diffract-core/src/diff/options.rs). If it changes only how documents are shown, it belongs to `Display`, and steps 2 and 3 do not apply.
2. Use it in the engine. If it changes what is equal, change **both** `Cmp::equal` and `Cmp::hash`. Otherwise arrays and record files give wrong results. Three places are easy to miss:
   - Strings: `Cmp::norm` serves both methods, but `Cmp::equal` has a shortcut in front of it that names the options.
   - Match keys have their own comparison in `Cmp::item_key` and [`huge/key.rs`](../crates/diffract-core/src/huge/key.rs).
   - Preparing a document, such as decoding or sorting it, is written out in [`session.rs`](../crates/diffract-core/src/session.rs), [`many.rs`](../crates/diffract-core/src/many.rs) and [`huge/index.rs`](../crates/diffract-core/src/huge/index.rs).
3. Add a test in `diffract-core/src/tests/comparing.rs`, and the option to `equal_values_have_equal_hashes` in `arrays.rs`.
4. Add the field to `OptionSettings` in [`model/options.rs`](../crates/diffract-app/src/model/options.rs): the struct, its default, `to_core`, `changed_count` and `describe`. Saving works by itself, and older settings files get the default.
5. Add the switch in [`chrome/options.rs`](../crates/diffract-app/src/chrome/options.rs). `toggle` pushes the action that compares again.
6. Describe it in the [guide](GUIDE.md).

### Add a command

1. Add a variant to `Action` in [`app/action.rs`](../crates/diffract-app/src/app/action.rs).
2. The compiler now points at the `match` in [`app/apply.rs`](../crates/diffract-app/src/app/apply.rs). Carry the action out there. Longer work goes into one of the files next to it.
3. Push the action from a button, a menu or [`app/shortcuts.rs`](../crates/diffract-app/src/app/shortcuts.rs).
4. If it takes time, start a `Task`. Take the result in from `App::receive` when it changes the model, or in the view's `show` when only that view needs it.

### Add a view

1. Add a variant to `View` and to `View::ALL` in [`model/mod.rs`](../crates/diffract-app/src/model/mod.rs), and to `VIEWS` in [`chrome/toolbar.rs`](../crates/diffract-app/src/chrome/toolbar.rs).
2. Write a module in `views/` with a struct for its state and a `show` method that takes the model and `&mut Vec<Action>`.
3. Add the struct to `App`, and draw it in `App::draw_view`.
4. Say in `show_change` ([`app/navigation.rs`](../crates/diffract-app/src/app/navigation.rs)) how it brings a difference into view.
5. Add a number key in `app/shortcuts.rs`, and the view to `VIEWS` in `app/tests/mod.rs`, so that it is drawn in both themes by the tests. The order of `View::ALL` decides which number belongs to which view.
6. Check the places that ask for a particular view and treat all others alike: `app/drops.rs` and `views/empty.rs`.

### Add a kind of difference

1. Add it to `ChangeKind` **and** to `ChangeKind::ALL` in [`diff/change.rs`](../crates/diffract-core/src/diff/change.rs), at the same place. Counting panics when it is missing from `ALL`.
2. Record it in `diff/`, with the patch operations that make it.
3. Decide in [`render/printer.rs`](../crates/diffract-core/src/render/printer.rs) which lines belong to it.
4. The compiler now leads you to its code, its words in `labels.rs`, its colour in `palette.rs`, and to `many.rs`.
5. It does not lead you to matches with a `_` arm and to lists. Search for `ChangeKind::Renamed` and look at every place, above all [`groups.rs`](../crates/diffract-core/src/groups.rs), [`table/links.rs`](../crates/diffract-core/src/table/links.rs), [`huge/join.rs`](../crates/diffract-core/src/huge/join.rs), [`sidebar/`](../crates/diffract-app/src/sidebar/mod.rs), [`report.rs`](../crates/diffract-app/src/report.rs) and `views/diff/`.

## 13. Rules worth keeping

- **`diffract-core` has no dependencies** and does not know about the interface.
- **Equal values have equal hashes** under every option.
- **What the user does goes through an `Action`.** A view changes only its own state and the values its controls edit.
- **Nothing new that is slow on the interface thread**, and nothing that depends on the size of a document in code that draws. Sections [5](#what-still-blocks-the-window) and [9](#9-drawing-large-documents) name what is left.
- **The user's data is not guessed at.** A file that is not valid UTF-8 or UTF-16 is refused with a reason, and unreadable settings are kept.
- **Things that exist per line are small.** One more byte on each line is megabytes in a large document.
- **Files stay below about 600 lines and functions below about 80**, and everything is as private as it can be. Generated tables such as `unitab.rs` are the exception. Clippy only reports functions from 100 lines on, so look at the length yourself.

Before you push:

```sh
cargo fmt
cargo clippy --workspace --all-targets -- -W clippy::too_many_lines -W clippy::cognitive_complexity
cargo test
```
