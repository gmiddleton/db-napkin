# Napkin

A bare-bones spreadsheet for sketching database tables in meetings. It does three things:

- **Zoom**: − / + buttons, `Ctrl`/`⌘` + `=` / `-` / `0`, or `Ctrl`/`⌘` + scroll (pinch on a Mac trackpad).
- **Bold**: the **B** button or `Ctrl`/`⌘` + `B`.
- **Make table**: select cells and click **Make table**. The first row becomes the header. With one cell selected, the filled block around it is used.

Plus the basics you'd expect: undo/redo, copy/paste (pastes cleanly into docs and chat), drag column edges to resize, **Clear sheet**, and **Export .xlsx** (`Ctrl`/`⌘` + `E`), which keeps the bold, table colours and column widths.

Nothing is saved automatically. Closing the window throws the sheet away. Export first if you want to keep it.

## Keyboard

| Key | Does |
| --- | --- |
| Any character | Starts typing into the cell |
| `F2` / double-click | Edits the cell's current text |
| `Enter` / `Tab` | Commits and moves down / right |
| `Esc` | Cancels the edit |
| Arrows, `Shift` + arrows | Move, extend the selection |
| `Delete` / `Backspace` | Clears the selected cells |
| `Ctrl`/`⌘` + `Z`, `Shift`+`Z` or `Y` | Undo, redo |

## Install

Download from the [latest release](https://github.com/gmiddleton/napkin/releases/latest), under **Assets**. Built files aren't kept in the repo itself.

**Debian**

```bash
sudo apt install ./napkin_1.0.1_amd64.deb
```

Napkin then appears in your app launcher.

On Ubuntu 23.10 or later, and distributions based on it, the package adds an AppArmor profile so Napkin's sandbox can start. If Napkin still closes straight away, run it from a terminal (`napkin`) to see why. As a fallback, this makes it use the setuid sandbox helper instead:

```bash
sudo chmod 4755 /opt/Napkin/chrome-sandbox
``` You can also run `Napkin-1.0.1.AppImage` directly with no install: `chmod +x` it first.

**macOS**

Open the `.dmg` (`-arm64` for Apple Silicon, the other one for Intel) and drag Napkin to Applications. The app isn't signed with an Apple Developer ID, so the first time you open it macOS blocks it. Go to **System Settings → Privacy & Security** and click **Open Anyway**. Or clear the download flag once:

```bash
xattr -cr /Applications/Napkin.app
```

## Build the .deb yourself

On Debian, from a clone of this repo. It needs Node.js 18 or newer: on Debian 12, `sudo apt install nodejs npm`.

```bash
./scripts/build-deb.sh
```

That builds `dist/napkin_1.0.1_amd64.deb` and prints the install command. To build and install in one go:

```bash
./scripts/build-deb.sh --install
```

## Other builds

Needs Node.js 18 or newer.

```bash
npm ci
```

```bash
npm start
```

Packages go to `dist/`:

```bash
npm run dist:linux
```

```bash
npm run dist:mac
```

The Mac build has to run on a Mac. To build both without one, push a version tag and GitHub Actions builds everything and attaches it to a release:

```bash
git tag v1.0.1 && git push --tags
```

## Layout

- `src/index.html`, `src/styles.css`, `src/renderer.js`: the sheet itself.
- `src/main.js`: window, menus, the save dialog.
- `src/xlsx.js`: Excel export ([ExcelJS](https://github.com/exceljs/exceljs)).
- `src/fonts/`: IBM Plex, bundled so it works offline (SIL Open Font License).
