# DB Napkin

[![Build](https://github.com/gmiddleton/db-napkin/actions/workflows/build.yml/badge.svg)](https://github.com/gmiddleton/db-napkin/actions/workflows/build.yml)
[![Latest release](https://img.shields.io/github/v/release/gmiddleton/db-napkin?label=download)](https://github.com/gmiddleton/db-napkin/releases/latest)

A quick, native scratchpad for sketching database designs: the digital version of drawing tables on a napkin during a meeting. Type column names into a grid, turn them into tables, and connect related columns, such as a foreign key and the key it references. It opens instantly and saves as you go.

![Adding a fact table to a star schema in DB Napkin: fact_sales is typed in below four dimension tables, made into a table and given a colour, then connected column to column to each dimension's key, while the Mermaid preview beside the sheet draws the diagram as it grows](docs/demo.gif)

## Download

| | |
| --- | --- |
| **Linux** (Snap: Ubuntu, Fedora, Mint, Manjaro and more, on Intel/AMD and ARM) | [Get it from the Snap Store](https://snapcraft.io/db-napkin), or `sudo snap install db-napkin`. It's also in Ubuntu's App Center |
| **Debian / Ubuntu** | [db-napkin_amd64.deb](https://github.com/gmiddleton/db-napkin/releases/latest/download/db-napkin_amd64.deb), then `sudo apt install ./db-napkin_amd64.deb` |
| **macOS** (Apple Silicon and Intel) | [DB-Napkin.dmg](https://github.com/gmiddleton/db-napkin/releases/latest/download/DB-Napkin.dmg), then drag DB Napkin to Applications |
| **Windows** (64-bit) | [DB-Napkin.exe](https://github.com/gmiddleton/db-napkin/releases/latest/download/DB-Napkin.exe): just run it, there is nothing to install |

The snap updates itself in the background. The .deb runs on Debian 12+ and Ubuntu 22.04+. Installing it also removes the old Electron-based `napkin` package if you have it.

### Debian / Ubuntu: install with apt

To get DB Napkin from its own apt repository instead, add the repository:

```bash
sudo curl -fsSLo /etc/apt/sources.list.d/db-napkin.sources https://gmiddleton.github.io/db-napkin/apt/db-napkin.sources
```

Then install it:

```bash
sudo apt update && sudo apt install db-napkin
```

After that, new versions arrive with your other system updates (`sudo apt upgrade`, or the Software Updater). The `.sources` file includes the key that the repository is signed with, so there's no separate key to download. To stop getting updates from the repository, delete `/etc/apt/sources.list.d/db-napkin.sources`.

The Mac app isn't signed with an Apple Developer ID, so the first time you open it macOS blocks it. Go to **System Settings → Privacy & Security** and click **Open Anyway**.

The Windows program isn't signed either, so the first time you run it Windows shows "Windows protected your PC". Click **More info**, then **Run anyway**.

Every build is also available from the [Actions tab](https://github.com/gmiddleton/db-napkin/actions/workflows/build.yml), on each run's summary page.

## Sketching a schema

![A star schema: dim_date, dim_customer, dim_product and dim_store above a fact_sales table, each dimension's underlined primary key connected to its column in fact_sales, where the lines end in crow's feet, and the same schema drawn as a Mermaid diagram on the right](docs/schema.png)

1. Type the table's column names across a row, and a row or two of example data underneath if you like. A name in the cell above makes a good table title.
2. Select the cells and press **Make table** (`Ctrl`/`⌘` + `T`). With one cell selected, it uses the filled block around it. The first row becomes the coloured header; pick another colour from the swatches.
3. To connect two columns, click one (any cell in the column will do), press **Connect** (`Ctrl`/`⌘` + `L`), then click the other. The line runs from header to header. A table can have as many connections as you need. **Remove links** removes the lines attached to the selected columns.
4. To mark a table's primary key, select the column and choose **Table → Primary key** (`Ctrl`/`⌘` + `K`). The column's name is underlined. Select several columns for a key made of more than one.
5. To show which side of a connection is the "many" side, select the column at that end and choose **Links → Many on this side**. The line ends in a crow's foot there, instead of a dot.

   ![Marking primary keys: dim_date's date_key is made the key from the Table menu and the other tables' keys with Ctrl+K, so their names are underlined and marked PK in the diagram. Then the four key columns of fact_sales are selected and marked Links, Many on this side, and their lines end in crow's feet](docs/demo-keys.gif)

6. Use **B** (`Ctrl`/`⌘` + `B`) for emphasis, such as table titles.
7. To move a table, drag it by its outer border (the cursor turns into a hand), or hold `Alt` (`⌥` on a Mac) and drag it from anywhere inside. Its name, colours and connections go with it, and a dashed outline shows where it will land: green when the spot is free, red when something is in the way. `Alt` (`⌥` on a Mac) + arrows nudges the selected table one cell at a time.

   ![Moving tables: fact_sales is dragged down by its border, then dim_store is dragged beside it while holding Alt, and the connections follow them](docs/demo-move.gif)

### Changing a table

- **Typing next to a table extends it.** Type in the cell just right of a table to add a column, or just below it to add a row. If you meant to write beside the table instead, Undo puts the table back and keeps what you typed.

  ![Typing weekday in the cell to the right of dim_date's header adds a column to the table, and the Mermaid diagram gains the column too](docs/demo-extend.gif)

- **Table → Insert column / Insert row** adds empty columns or rows inside the table, on either side of the selection. Select several cells to insert that many. **Delete column** and **Delete row** take them out. The rest of the table closes up, and its connections follow their columns. Right-clicking a cell opens the same menu.
- A table only grows into empty space. If something is in the way, DB Napkin says so; move the table (or what's next to it) first.
- **Table → Remove table** turns it back into plain cells and keeps the text.

Zoom works like LibreOffice Calc: −/+, `Ctrl`/`⌘` + `=`/`-`/`0`, `Ctrl`/`⌘` + scroll or a trackpad pinch all step through fixed zoom levels, keeping the top-left cell in place. Drag a column header's edge to widen it.

Open [docs/examples/star-schema.napkin](docs/examples/star-schema.napkin) to try the sketch above.

## Saving

- **New**, **Open** and **Save** (`Ctrl`/`⌘` + `N` / `O` / `S`; **Save as** is `Shift` + `Ctrl`/`⌘` + `S`). Sketches are `.napkin` files: readable JSON, so they diff well in Git. The **Open** menu also lists the napkins you had open lately.
- **Open** also takes a `.sql` file of `CREATE TABLE` statements, and lays its tables out on a new napkin: column names and types in the headers, primary keys underlined, foreign keys connected. See [SQL](#sql) below.
- **Autosave** is the checkbox next to Save, on by default:
  - Once a napkin has a file, changes are written to it about a second after you stop typing.
  - A napkin you haven't saved yet is kept anyway, and DB Napkin reopens it next time you start it.
  - With autosave off, DB Napkin asks before discarding unsaved changes.
- **Export… → Image** saves a picture of the napkin as a `.png`, or as an `.svg` that stays sharp at any size: the tables, text and connections as you drew them, on white and without the grid. **Copy as image** puts the same picture on the clipboard, to paste into a document, chat or slide.
- **Export… → Excel file** (`Ctrl`/`⌘` + `E`) writes an .xlsx with the bold text, table colours and column widths. Connections aren't exported.
- **The Mermaid preview** on the right draws the diagram as you work: a box per table with its columns and their types, and a line per connection, with `1` and `*` at the ends you marked. The **Text** tab shows the Mermaid text itself, and **Copy as Mermaid** copies that text. It's drawn by DB Napkin in Mermaid's class-diagram style, so the spacing and line routes can differ a little from what Mermaid's own renderer makes of the same text. The preview is on by default; hide it with its ✕ or **Export… → Mermaid preview** (`Ctrl`/`⌘` + `Shift` + `P`), and bring it back the same way. Drag its left edge to resize it; a wider pane draws the diagram larger. The choice to show it is remembered.
- **Export… → Copy as Mermaid diagram** (`Ctrl`/`⌘` + `Shift` + `M`) copies the tables and connections as a [Mermaid](https://mermaid.js.org/) diagram, to paste into GitHub, GitLab, Notion or any docs that render Mermaid. It's exactly what's on the napkin: each table's name and columns, and a line for each connection labelled with the column it joins on. A column's type is shown in capitals where you wrote one in its header (`total: numeric(10, 2)` shows as `total NUMERIC`; sizes are left off, as Mermaid reads brackets as a method), and primary keys are marked `PK`, and a connection with a "many" side is written `"*" -- "1"`. The example above comes out as:

  ```mermaid
  classDiagram
      class dim_date {
          date_key PK
          date
      }
      class dim_customer {
          customer_key PK
          name
      }
      class dim_product {
          product_key PK
          name
      }
      class dim_store {
          store_key PK
          city
      }
      class fact_sales {
          sale_id PK
          date_key
          customer_key
          product_key
          store_key
          amount
      }
      dim_date "1" -- "*" fact_sales : date_key
      dim_customer "1" -- "*" fact_sales : customer_key
      dim_product "1" -- "*" fact_sales : product_key
      dim_store "1" -- "*" fact_sales : store_key
  ```
- Copy pastes into docs and chat as a table, with header colours; paste accepts tab-separated text from spreadsheets. Pasting within the napkin keeps the colours, bold and connections: copy a table (or just a coloured header cell) and paste it elsewhere to duplicate it.

## SQL

**Export… → Copy as SQL** copies the tables as `CREATE TABLE` statements, ready to paste into a database tool:

```sql
CREATE TABLE users (
    id integer PRIMARY KEY,
    email text
);

CREATE TABLE orders (
    id integer PRIMARY KEY,
    user_id integer,
    total numeric(10, 2),
    FOREIGN KEY (user_id) REFERENCES users (id)
);
```

- **Types.** Write a column's type after a colon in its header, such as `total: numeric(10, 2)`, or right-click the column's header and choose **Data type** (or **Table → Data type**) to pick a common one: it writes the colon and type for you, for every selected column at once. Without one, the type is guessed from the example rows underneath: whole numbers are `integer`, `2.50` is `numeric`, `2025-01-01` is a `date`, `true`/`false` is `boolean`, and anything else is `text`. A column with no examples takes the type of the column it's connected to.
- **Primary keys** are the columns marked with **Table → Primary key**.
- **Foreign keys** come from the connections. The "many" end is the foreign key. If neither end is marked, the foreign key is the end that isn't a primary key, or else the column you started the connection from.
- Names are made safe for SQL: `order items` becomes `order_items`, and a word SQL reserves, such as `order`, is quoted.

Going the other way, **Open** a `.sql` file to turn its `CREATE TABLE` statements into a napkin. It reads column names and types, primary keys and foreign keys (including ones added with `ALTER TABLE`), and ignores everything else, such as indexes and inserts. The new napkin isn't saved anywhere until you save it. Try it with [docs/examples/bookshop.sql](docs/examples/bookshop.sql).

## Updates

When DB Napkin starts, it asks GitHub whether there's a newer release. That's one small request to `api.github.com`; nothing about you or your napkins is sent. If there is a newer version, a bar appears above the toolbar with **Update now**:

- **Debian / Ubuntu** (installed from the .deb): downloads the new package and installs it with apt. Your desktop asks for your password, as for any system update. If you added the apt repository, `apt upgrade` and the Software Updater also install new versions, so you can use either.
- **macOS** (the app in Applications): downloads the new version and replaces the app.
- **Windows, and anything else** (for example built from source): opens the release page, where you download the new version.

A Flatpak or snap doesn't check: Flathub or the Snap Store keeps it up to date.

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
| `Ctrl`/`⌘` + `K` | Mark the selected columns as the primary key, or unmark them |
| `Ctrl`/`⌘` + `L` | Connect the selected column to the next one you click |
| Right-click | The Table menu: insert or delete columns and rows |
| `Alt`/`⌥` + arrows | Move the selected table one cell |
| `Alt`/`⌥` + drag | Move a table from anywhere inside it |
| `Ctrl`/`⌘` + `Shift` + `M` | Copy the tables and connections as a Mermaid diagram |
| `Ctrl`/`⌘` + `Shift` + `P` | Show or hide the Mermaid preview |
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

Flatpak, installed for you (needs `flatpak-builder`):

```bash
./scripts/build-flatpak.sh
```

Snap (needs `snapcraft`): run `snapcraft pack` in the repository. [docs/flathub-and-snap.md](docs/flathub-and-snap.md) covers publishing both.

macOS disk image (on a Mac, with the Xcode command line tools):

```bash
./scripts/build-mac.sh
```

On Windows, `cargo build --release` makes `target\release\db-napkin.exe`, which runs on its own.

GitHub Actions builds all three for every push and pull request. To publish a release, bump `version` in `Cargo.toml` and push to `main`. The apt repository is then rebuilt with the new .deb; [docs/apt-repository.md](docs/apt-repository.md) explains how it's set up.

## How it's built

Rust with [egui](https://github.com/emilk/egui): one native binary of about 25 MB, drawn on the GPU, with no web engine. Excel export uses [rust_xlsxwriter](https://github.com/jmcnamara/rust_xlsxwriter), and PNG export draws the SVG with [resvg](https://github.com/linebender/resvg).

- `src/sheet.rs`: cells, bold, tables, keys and connections (no UI)
- `src/app.rs`: the window, grid, toolbar and keyboard
- `src/editor.rs`: typing inside a cell
- `src/doc.rs`: `.napkin` files, autosave session and settings
- `src/export.rs`: Excel export
- `src/mermaid.rs`: Copy as Mermaid diagram, and the model the preview is drawn from
- `src/diagram.rs`: lays out the drawn Mermaid preview
- `src/sql.rs`: Copy as SQL, and opening `.sql` files
- `src/image.rs`: PNG and SVG export
- `src/lines.rs`: where the connection lines run
- `src/names.rs`: table and column names for the exports
- `src/update.rs`: the update check and installer
- `assets/`: IBM Plex fonts (SIL Open Font License) and the icon
- `docs/`: README images and an example napkin
