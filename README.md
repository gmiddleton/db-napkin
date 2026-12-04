# DB Napkin

[![Build](https://github.com/gmiddleton/db-napkin/actions/workflows/build.yml/badge.svg)](https://github.com/gmiddleton/db-napkin/actions/workflows/build.yml)
[![Latest release](https://img.shields.io/github/v/release/gmiddleton/db-napkin?label=download)](https://github.com/gmiddleton/db-napkin/releases/latest)

A quick, native scratchpad for sketching database designs: the digital version of drawing tables on a napkin during a meeting. Type column names into a grid, turn them into tables, and connect related columns, such as a foreign key and the key it references. It opens instantly and saves as you go.

![Sketching a star schema in DB Napkin: four dimension tables and a fact table are typed in, connected column to column, then moved around the sheet](docs/demo.gif)

## Download

| | |
| --- | --- |
| **Debian / Ubuntu** | [db-napkin_amd64.deb](https://github.com/gmiddleton/db-napkin/releases/latest/download/db-napkin_amd64.deb), then `sudo apt install ./db-napkin_amd64.deb` |
| **macOS** (Apple Silicon and Intel) | [DB-Napkin.dmg](https://github.com/gmiddleton/db-napkin/releases/latest/download/DB-Napkin.dmg), then drag DB Napkin to Applications |

The .deb runs on Debian 12+ and Ubuntu 22.04+. Installing it also removes the old Electron-based `napkin` package if you have it.

The Mac app isn't signed with an Apple Developer ID, so the first time you open it macOS blocks it. Go to **System Settings → Privacy & Security** and click **Open Anyway**.

Every build is also available from the [Actions tab](https://github.com/gmiddleton/db-napkin/actions/workflows/build.yml), on each run's summary page.

## Sketching a schema

![A star schema: dim_date, dim_customer, dim_product and dim_store above a fact_sales table, each dimension key connected to its column in fact_sales](docs/schema.png)

1. Type the table's column names across a row, and a row or two of example data underneath if you like. A name in the cell above makes a good table title.
2. Select the cells and press **Make table** (`Ctrl`/`⌘` + `T`). With one cell selected, it uses the filled block around it. The first row becomes the coloured header; pick another colour from the swatches.
3. To connect two columns, click one (any cell in the column will do), press **Connect** (`Ctrl`/`⌘` + `L`), then click the other. The line runs from header to header. A table can have as many connections as you need. **Remove links** removes the lines attached to the selected columns.
4. Use **B** (`Ctrl`/`⌘` + `B`) for emphasis, such as table titles.
5. To move a table, drag it by its outer border (the cursor turns into a hand), or hold `Alt` (`⌥` on a Mac) and drag it from anywhere inside. Its name, colours and connections go with it, and a dashed outline shows where it will land: green when the spot is free, red when something is in the way. `Alt` (`⌥` on a Mac) + arrows nudges the selected table one cell at a time.

![Connecting fact_sales.store_key to dim_store.store_key: a dashed preview line runs between the two column headers](docs/connecting.png)

Zoom works like LibreOffice Calc: −/+, `Ctrl`/`⌘` + `=`/`-`/`0`, `Ctrl`/`⌘` + scroll or a trackpad pinch all step through fixed zoom levels, keeping the top-left cell in place. Drag a column header's edge to widen it.

Open [docs/examples/star-schema.napkin](docs/examples/star-schema.napkin) to try the sketch above.

## Saving

- **New**, **Open…** and **Save** (`Ctrl`/`⌘` + `N` / `O` / `S`; **Save as** is `Shift` + `Ctrl`/`⌘` + `S`). Sketches are `.napkin` files: readable JSON, so they diff well in Git.
- **Autosave** is the checkbox next to Save, on by default:
  - Once a napkin has a file, changes are written to it about a second after you stop typing.
  - A napkin you haven't saved yet is kept anyway, and DB Napkin reopens it next time you start it.
  - With autosave off, DB Napkin asks before discarding unsaved changes.
- **Export… → Excel file** (`Ctrl`/`⌘` + `E`) writes an .xlsx with the bold text, table colours and column widths. Connections aren't exported.
- **Export… → Copy as Mermaid diagram** (`Ctrl`/`⌘` + `Shift` + `M`) copies the tables and connections as a [Mermaid](https://mermaid.js.org/) diagram, to paste into GitHub, GitLab, Notion or any docs that render Mermaid. It's exactly what's on the napkin: each table's name and column names, and a line for each connection labelled with the column it joins on. The example above comes out as:

  ```mermaid
  classDiagram
      class dim_date {
          date_key
          date
      }
      class dim_customer {
          customer_key
          name
      }
      class dim_product {
          product_key
          name
      }
      class dim_store {
          store_key
          city
      }
      class fact_sales {
          sale_id
          date_key
          customer_key
          product_key
          store_key
          amount
      }
      fact_sales -- dim_date : date_key
      fact_sales -- dim_customer : customer_key
      fact_sales -- dim_product : product_key
      fact_sales -- dim_store : store_key
  ```
- Copy pastes into docs and chat as a table, with header colours; paste accepts tab-separated text from spreadsheets. Pasting within the napkin keeps the colours, bold and connections: copy a table (or just a coloured header cell) and paste it elsewhere to duplicate it.

## Updates

When DB Napkin starts, it asks GitHub whether there's a newer release. That's one small request to `api.github.com`; nothing about you or your napkins is sent. If there is a newer version, a bar appears above the toolbar with **Update now**:

- **Debian / Ubuntu** (installed from the .deb): downloads the new package and installs it with apt. Your desktop asks for your password, as for any system update.
- **macOS** (the app in Applications): downloads the new version and replaces the app.
- **Anything else** (for example built from source): opens the release page.

Then **Restart now** reopens what you were working on in the new version. If anything goes wrong, the bar says why and links to the download page.

To turn the check off, set `"check_updates": false` in `settings.json` (in `~/.local/share/db-napkin/` on Linux, `~/Library/Application Support/db-napkin/` on a Mac).

## Keyboard

| Key | Does |
| --- | --- |
| Any character | Starts typing into the cell |
| `F2` / double-click | Edits the cell's current text |
| `Enter` / `Tab` | Commits and moves down / right (`Shift` goes back) |
| `Esc` | Cancels the edit, or cancels Connect |
| Arrows, `Shift` + arrows | Move, extend the selection |
| `Home` | Go to column A, or to A1 from column A |
| `Ctrl`/`⌘` + `Home`, `Ctrl`/`⌘` + `End` | Go to A1, go to the last cell in use |
| `Delete` / `Backspace` | Clears the selected cells, and removes any table selected whole, including its name if it has one (with its connections) |
| `Ctrl`/`⌘` + `T` | Make table |
| `Ctrl`/`⌘` + `L` | Connect the selected column to the next one you click |
| `Alt`/`⌥` + arrows | Move the selected table one cell |
| `Alt`/`⌥` + drag | Move a table from anywhere inside it |
| `Ctrl`/`⌘` + `Shift` + `M` | Copy the tables and connections as a Mermaid diagram |
| `Ctrl`/`⌘` + `Z`, `Shift`+`Z` or `Y` | Undo, redo |

## Build it yourself

Needs a recent Rust (1.95 or newer) and a C linker. The Rust that Debian and Ubuntu package is older than that, so install it through rustup, which is also in apt:

```bash
sudo apt install rustup build-essential && rustup default stable
```

If you installed `cargo` from apt before, installing `rustup` replaces it.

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

GitHub Actions builds both packages for every push and pull request. To publish a release, bump `version` in `Cargo.toml` and push to `main`.

## How it's built

Rust with [egui](https://github.com/emilk/egui): one native binary of about 15 MB, drawn on the GPU, with no web engine. Excel export uses [rust_xlsxwriter](https://github.com/jmcnamara/rust_xlsxwriter).

- `src/sheet.rs`: cells, bold, tables and connections (no UI)
- `src/app.rs`: the window, grid, toolbar and keyboard
- `src/editor.rs`: typing inside a cell
- `src/doc.rs`: `.napkin` files, autosave session and settings
- `src/export.rs`: Excel export
- `src/mermaid.rs`: Copy as Mermaid diagram
- `src/update.rs`: the update check and installer
- `assets/`: IBM Plex fonts (SIL Open Font License) and the icon
- `docs/`: README images and an example napkin
