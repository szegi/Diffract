# Diffract guide

- [Input](#input)
- [Views](#views)
- [Differences list](#differences-list)
- [What counts as a difference](#what-counts-as-a-difference)
- [Comparison options](#comparison-options)
- [Sorting](#sorting)
- [Field filter](#field-filter)
- [Large files](#large-files)
- [Export](#export)
- [Keyboard](#keyboard)
- [Problems](#problems)
- [Limits](#limits)

## Input

- Type or paste into the two editors, drop a file on either side (or two files at once), or use *Open*. *Paste* replaces the document with the clipboard.
- Start with files: `diffract old.json new.json` in a terminal (on Windows and macOS give the full path of the program), or *Open with* on a `.json` file (Windows and Linux).
- Syntax errors show the line and column, with a *Go to error* button.
- *Format*, *Minify*, *Sort*, *Copy*, *Save* and *Clear* work on one side. *Swap* exchanges the two.
- Actions that replace a whole document offer *Undo*. <kbd>Ctrl</kbd>+<kbd>Z</kbd> in the editor does the same, and takes back *Swap*, once its own steps are used up, and <kbd>Ctrl</kbd>+<kbd>Y</kbd> goes forward again.
- *Format*, *Minify* and *Sort* remove comments and say so. <kbd>Ctrl</kbd>+<kbd>Z</kbd> brings them back.
- Closing the window asks first when you changed a document and did not save it. A pasted document that you did not change is not asked about.
- Saving replaces a file only once the new one is complete, so a crash does not leave half of it. A file that has hard links is written in place instead, so that all its names keep leading to it.
- After a crash or a power cut, documents that were not saved come back at the next start without files. For this, a copy is kept in Diffract's configuration folder from a few seconds after a change until you save the document or close the window. Documents that were brought back twice and lost again right away are not opened a third time, in case they are the reason; they stay in the `recovery` folder there.
- Files must be UTF-8, or UTF-16 with a byte order mark. Other encodings are refused, because guessing could change the data. The encoding, the byte order mark and Windows line endings are kept when you save.

## Views

| View | What it shows |
|---|---|
| **Edit** | The two source texts. Selecting a difference highlights the exact text in both. |
| **Side by side** | Both documents, aligned. The strip in the middle is a map of all differences: click it to jump. |
| **Inline** | One column with `−` and `+` lines. |
| **Table** | An array of objects as a table (see below). |
| **Many** | The Original against several files (see below). |
| **Large files** | Files of any size, read, searched and compared from disk ([Large files](#large-files)). |

When array items are paired by likeness or by a property, Modified shows them in the order of the Original, and its heading says so.

In the diff views, click a coloured line to select its difference. Drag to select text, double-click for a word, and copy with <kbd>Ctrl</kbd>+<kbd>C</kbd>. Right-click a line to copy all of it or to show it in the editors.

### Table

Rows are paired the same way as in the comparison. Changed cells show `old → new`. Added, removed and moved rows are marked. Click a column header to sort: once for ascending, again for descending, a third time to reset. A column sorts as numbers or dates if all its values are, otherwise as text. *Changed rows only* hides the rest. Click a changed cell to select its difference. Selecting a difference in the list jumps to its row.

### Many

Add files with *Add files…*, by dropping them on the view, or with *Add Modified*. Every difference from the Original gets a row and every file a column. *Only where targets disagree* keeps the rows where the files differ from each other. Click a cell to open that file next to the Original.

## Differences list

- **Grouped** collapses differences that repeat across array items into one line, such as "`items[*].price` Changed in 59 of 240 items". Click to expand. **All** is the flat list.
- Long values are shortened at the start to show where they differ.
- The buttons at the top show one kind of difference only. The search box looks in paths and values.
- The panel below shows the full path and both values, with *Copy path*, *Ignore this path* and *Sort this array by …*.

## What counts as a difference

- **Added, removed, changed.** Objects in a list are treated as the same item if they share an identifier (`id`, `_id`, `uuid`, `guid`, `key`, `sku`, `slug`, `code`) or at least half of their properties.
- **Moved.** An array item that changed position. If it was edited too, it shows as *Moved, changed* and the edits follow.
- **Renamed.** Two names that differ only in style (`userName`, `user_name`), a one-letter typo with a matching value (`adress`, `address`), or a new name with the same distinctive value.
- **Invisible only.** Strings that look the same but contain a no-break space, a zero-width character, or an accent stored as a separate character. The diff draws these characters.
- **Reordered.** Different property order, if you turn off *Ignore property order*.
- **Repeated names** in one object: the last value counts, as in most programs. *Format* keeps all of them.
- **Numbers** are compared as exact decimals. `1`, `1.0` and `1e0` are equal; `9007199254740993` and `9007199254740992` are not.
- **Strings that hold JSON, a JWT or base64** are decoded and compared inside, with a badge on the line. Formatting inside them does not count. Exports keep the original strings.

## Comparison options

| Option | What it does |
|---|---|
| Ignore property order | On by default. |
| Sort properties alphabetically | Prints both sides with sorted names. |
| Ignore array order | Equal items match wherever they are. |
| Match array items by property | Pairs items that have the same value in, for example, `id`. |
| Show moved items as moves, renamed properties as renames | On by default. |
| Ignore letter case; ignore leading and trailing spaces | For string values. |
| Ignore invisible characters and accent encoding | Treats these strings as equal. Accents are recognised on Latin letters. |
| Compare JSON, JWT and base64 inside strings | On by default. |
| Treat null as a missing property | `{"a": null}` equals `{}`. |
| Number tolerance | Numbers no further apart than this are equal. `0.01` or `0,01`. |
| Allow comments and trailing commas | Accepts `//`, `/* */` and `[1, 2,]`. |
| Ignore paths | One pattern per line. |

Ignore patterns:

| Pattern | Matches |
|---|---|
| `metadata.id` | this property |
| `items[*].updatedAt` | the property in every item |
| `**.timestamp` | the property at any depth |
| `user.*` | everything directly in `user` |
| `["key.with.dots"]` | a name with special characters |
| `/a/0/b` | a JSON Pointer |

## Sorting

Add sort rules under *Options → Sorting*. Both documents are sorted the same way before they are compared, so lists in a different order line up.

- **Where**: `items`, `orders[*].lines`, `**` for every array or object, or empty for the root.
- **Array items** sort by a field (`name`, or nested: `user.name`), or by the items themselves if the field is empty.
- **Compare as**: *Auto*, *Text* (ignores case, `item 2` before `item 10`), *Number* (also reads `"30"` and `"4,5"`), or *Date* (ISO 8601, `2026/12/11`, `11.12.2026`, `11/12/2026`, Unix timestamps).
- **Object properties** sort by name.
- Items without the field go last.

*Sort* under an editor applies the rules to that document's text. A JSON Patch always applies to the real, unsorted Original.

## Field filter

Press <kbd>Ctrl</kbd>+<kbd>F</kbd> and type part of a name or value. Choose *Keys and values*, *Keys* or *Values*. Letter case does not matter.

- Matches keep their structure: `city` shows `{"customer": {"address": {"city": …}}}`.
- A match on a name shows everything inside it. A match on a value shows that field.
- Only differences in visible fields are counted, and the list says how many are hidden.
- The editors keep the full text. *Export → Copy Original as shown* gives you the filtered JSON.

## Large files

For record files that are too big to open: NDJSON (one JSON value per line) or one big JSON array. The two files may use different formats, and the order of records does not matter.

1. Choose the two files.
2. Enter the field that identifies a record: `id`, or nested like `user.id`. Leave it empty to compare by position. For lines that are arrays, use the index, such as `0`.
3. Compare. You get the counts, the fields that differ most, and up to 5,000 differing records. Click one to see it in both files, or choose *Compare fields* to open only that record side by side.

*Save full report…* writes every difference as one line of JSON, with complete values.

All comparison options apply to each record; ignored paths are relative to a record. Records with a repeated key are paired in file order. Repeated keys, missing keys, invalid records and damaged arrays (for example a file that was cut short) are reported. Temporary files go to your system's temporary folder and are removed afterwards.

### Reading and searching

Files over 50 MB open here by themselves, for reading only. *View* does the same for the files you chose. The text stays on disk, so the size does not matter.

- *Find* searches the whole of both files in the background and lists what it finds; *Stop* ends it early. <kbd>F3</kbd> goes to the next match. A match is always within one line.
- *Regex* takes a [regular expression](https://docs.rs/regex/latest/regex/#syntax).
- Lines longer than 4,000 bytes, as in minified JSON, are shown in pieces. Only the first piece has a line number.
- *Reload* appears when another program changes the file. It stays at the place you were at.

## Export

- **JSON Patch** (RFC 6902): turns the Original into the Modified.
- **Diff as text**, **Markdown report**, and a list of changed **paths**.
- **Original or Modified as shown**: formatted, and filtered if the field filter is on.

An export that you ask for while a comparison is running waits for it, so it always belongs to the texts in the editors.

## Keyboard

On macOS use <kbd>Cmd</kbd> instead of <kbd>Ctrl</kbd>.

| Keys | Action |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>1</kbd> … <kbd>6</kbd> | Edit, Side by side, Inline, Table, Many, Large files |
| <kbd>F7</kbd> or <kbd>Alt</kbd>+<kbd>↓</kbd> | Next difference |
| <kbd>Shift</kbd>+<kbd>F7</kbd> or <kbd>Alt</kbd>+<kbd>↑</kbd> | Previous difference |
| <kbd>↑</kbd> <kbd>↓</kbd> <kbd>Home</kbd> <kbd>End</kbd> <kbd>Enter</kbd> | Move in the differences list |
| <kbd>Ctrl</kbd>+<kbd>O</kbd> | Open a file into the focused side (add <kbd>Shift</kbd> for Modified) |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd> | Format both documents |
| <kbd>Ctrl</kbd>+<kbd>F</kbd> | Filter fields (<kbd>Esc</kbd> clears it); in a large file, find text |
| <kbd>F3</kbd>, <kbd>Shift</kbd>+<kbd>F3</kbd> | Next and previous match in a large file |
| <kbd>Ctrl</kbd>+<kbd>,</kbd> | Options |

## Problems

- If the settings file cannot be read, it is kept under another name and the app starts with its defaults. A single setting that is not understood falls back to its default and leaves the others alone; the file as it was is kept as `settings.unreadable-1.json`.
- If Diffract stops unexpectedly, it writes what happened to `crash.txt`. That file has no documents in it, but an error message can quote a few characters.
- Both are in Diffract's configuration folder: `%APPDATA%\Diffract` on Windows, `~/Library/Application Support/Diffract` on macOS, `~/.config/Diffract` on Linux.

## Limits

- The table shows the first 80 columns, and offers the largest 500 arrays.
- The editors mark up to 50,000 lines with differences.
- Large files list the 200 fields that differ most. The full report has all.
- Documents may be nested up to 4,000 levels.
- Large files must be UTF-8 to be read and searched. The first 100,000 matches are listed; all are counted. Up to 64 MB can be copied at once.
- In large-file mode one record may be up to 32 MB, and comments are not supported between array elements.
