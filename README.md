# DB Napkin

A quick, native scratchpad for sketching database designs, the digital version of drawing tables on a napkin during a meeting.

Type column names into a grid, turn them into tables, and draw lines between related columns (a foreign key to the column it references). There are no schemas to declare, no diagram layout to fight, no forms. It opens instantly, and your sketch is saved as you go.

```
 users                         orders
┌──────────┬─────────┐        ┌──────────┬─────────┐
│ column   │ type    │        │ column   │ type    │
├──────────┼─────────┤        ├──────────┼─────────┤
│ id       │ bigint  │◀──┐    │ id       │ bigint  │
│ email    │ text    │   └────│ user_id  │ bigint  │
└──────────┴─────────┘        └──────────┴─────────┘
```

## Sketching a table

1. Type a table name, then the column names and types underneath, one row per column. Use any layout you like, such as `column | type | notes`.
2. Select the cells and click **Make table** (with one cell selected, it uses the filled block around it). The first row becomes a coloured header row; pick a different colour from the swatches.
3. To link two columns, select one, click **Connect** (`Ctrl`/`⌘` + `L`) and click the other. The line is routed around the tables. **Remove links** deletes the lines attached to the selected cells.
4. Use **B** (`Ctrl`/`⌘` + `B`) for emphasis, such as the table name or the primary key.

Zoom with − / +, `Ctrl`/`⌘` + `=` / `-` / `0`, `Ctrl`/`⌘` + scroll, or pinch on a trackpad. Drag a column header's edge to widen it.

## Saving

- **New**, **Open…** and **Save** (`Ctrl`/`⌘` + `N` / `O` / `S`; **Save as** is `Shift` + `Ctrl`/`⌘` + `S`). Sketches are `.napkin` files: readable JSON, so they diff well in Git.
- **Autosave** is on by default (toggle it in the status bar):
  - Once a napkin has a file, changes are written to it about a second after you stop typing.
  - A napkin you haven't saved yet is kept anyway, and DB Napkin reopens it next time you start it.
  - With autosave off, DB Napkin asks before discarding unsaved changes.
- **Export .xlsx** (`Ctrl`/`⌘` + `E`) writes an Excel file with the bold text, table colours and column widths. Lines between cells aren't exported.
- Copy pastes into docs and chat as a table; paste accepts tab-separated text from spreadsheets.

## Keyboard

| Key | Does |
| --- | --- |
| Any character | Starts typing into the cell |
| `F2` / double-click | Edits the cell's current text |
| `Enter` / `Tab` | Commits and moves down / right (`Shift` goes back) |
| `Esc` | Cancels the edit, or cancels Connect |
| Arrows, `Shift` + arrows | Move, extend the selection |
| `Delete` / `Backspace` | Clears the selected cells |
| `Ctrl`/`⌘` + `Z`, `Shift`+`Z` or `Y` | Undo, redo |
| `Ctrl`/`⌘` + `L` | Connect the selected cell to the next one you click |

## Install

Download from the [latest release](https://github.com/gmiddleton/db-napkin/releases/latest), under **Assets**.

**Debian / Ubuntu**

```bash
sudo apt install ./db-napkin_2.0.0_amd64.deb
```

DB Napkin then appears in your app launcher (or run `db-napkin`, optionally with a `.napkin` file). Installing it removes the old Electron-based `napkin` package if you have it.

**macOS**

Open `DB-Napkin-2.0.0.dmg` and drag DB Napkin to Applications. It runs on Apple Silicon and Intel Macs. The app isn't signed with an Apple Developer ID, so the first time you open it macOS blocks it. Go to **System Settings → Privacy & Security** and click **Open Anyway**.

## Build it yourself

Needs Rust 1.89 or newer and a C linker. On Ubuntu 26.04 or later, both come from apt:

```bash
sudo apt install cargo build-essential
```

On Debian and older Ubuntu releases the packaged Rust is too old, so install it through rustup (also in apt):

```bash
sudo apt install rustup build-essential && rustup default stable
```

Then:

```bash
cargo run --release
```

Debian/Ubuntu package (add `--install` to install it straight away):

```bash
./scripts/build-deb.sh
```

macOS disk image (on a Mac, with the Xcode command line tools):

```bash
./scripts/build-mac.sh
```

To publish a release for both, bump `version` in `Cargo.toml`, push, then on GitHub go to **Actions → Build → Run workflow**.

## How it's built

Rust with [egui](https://github.com/emilk/egui): one native binary of about 15 MB, drawn on the GPU, with no web engine. Excel export uses [rust_xlsxwriter](https://github.com/jmcnamara/rust_xlsxwriter).

- `src/sheet.rs`: cells, bold, tables and lines (no UI)
- `src/app.rs`: the window, grid, toolbar and keyboard
- `src/doc.rs`: `.napkin` files, autosave session and settings
- `src/export.rs`: Excel export
- `assets/`: IBM Plex fonts (SIL Open Font License) and the icon
