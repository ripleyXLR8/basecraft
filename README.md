<p align="center">
  <img src="assets/icon/basecraft-256.png" width="128" height="128" alt="BaseCraft icon: a stack of record cards on a purple tile">
</p>

<h1 align="center">BaseCraft</h1>

<p align="center">
  <b>A free, open-source desktop database that opens and saves FileMaker <code>.fmp12</code> files.</b><br>
  Design tables and layouts, browse records, write scripts. Built from scratch in Rust.
</p>

<p align="center">
  <a href="https://ripleyxlr8.github.io/basecraft/"><img alt="Try it in your browser" src="https://img.shields.io/badge/Try%20it-in%20your%20browser-7040aa?style=for-the-badge"></a>
  <a href="https://github.com/ripleyXLR8/basecraft/releases/latest"><img alt="Download for Windows, macOS and Linux" src="https://img.shields.io/badge/Download-Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-7040aa?style=for-the-badge"></a>
</p>

<p align="center">
  <a href="#progress-to-10"><img alt="Progress to 1.0" src="https://img.shields.io/badge/progress%20to%201.0-86%25-orange?style=flat-square"></a>
  <a href="https://github.com/ripleyXLR8/basecraft/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/ripleyXLR8/basecraft?style=flat-square&color=8a5cc2"></a>
  <a href="https://github.com/ripleyXLR8/basecraft/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/ripleyXLR8/basecraft/ci.yml?branch=main&style=flat-square&label=checks"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-7040aa?style=flat-square"></a>
</p>

<p align="center">
  <a href="#what-you-can-do">What you can do</a> ·
  <a href="#install">Install</a> ·
  <a href="#progress-to-10">Progress</a> ·
  <a href="#command-line-for-scripts-and-ai-agents">Command line and AI agents</a> ·
  <a href="#take-part">Take part</a> ·
  <a href="#documentation">Documentation</a>
</p>

<p align="center">
  <img src="assets/screenshots/browse.png" width="820" alt="BaseCraft in Browse mode: a customer's record and the list of their orders">
</p>

> [!WARNING]
> **This is an early test version: open copies of your files, never the originals.**
> Use version 0.1.7 or later. Earlier versions have faults that can damage a file or lose data.

<details>
<summary><b>Did you save a file with version 0.1.6 or earlier? Read this first.</b></summary>

- **Version 0.1.6 and earlier: calculation fields that you made or changed with BaseCraft have the option "Do not evaluate if all referenced fields are empty" the wrong way round, and FileMaker can't read new records with an id above 2,113,663.** Version 0.1.7 fixes both for what you make from now on. Check that option in Manage Database. Such records are written correctly once you change them; it is safer to import them again.
- **Version 0.1.5 and earlier: when FileMaker changes a file that BaseCraft has saved, it can store what it adds in the wrong place, and the file can then no longer be read. FileMaker also refuses a file after BaseCraft has renamed one of its scripts.** Version 0.1.6 fixes both. Before you change such a file in FileMaker, change anything in it with 0.1.6 first. That doesn't repair a file that FileMaker has already changed.
- **Version 0.1.4 and earlier: a layout made with BaseCraft opens as an empty page in FileMaker, and deleting a record can delete every record of a table joined by a relationship without a match criterion.** Version 0.1.5 fixes both, and repairs those layouts the next time it saves the file.
- **Version 0.1.3 and earlier: saving a record you have edited can change the stored results of its number, date and time calculations, and erases those your account may not see.** Version 0.1.4 fixes this.
- **Do not save FileMaker files that contain pictures or other files with BaseCraft 0.1.2 or earlier, or with the web version before 30 December 2026.** In a table where FileMaker has numbered an embedded container 128 or higher, saving removes that container's content without a message. If you have saved such a file, go back to a copy made before. Version 0.1.3 fixes this.

</details>

> 🇫🇷 *BaseCraft est une recréation libre, en Rust, de FileMaker Pro 26 :
> lecture et écriture des fichiers `.fmp12`, moteur de calcul, scripts,
> modèles et interface, en français ou en anglais.*

## What you can do

| | |
|---|---|
| 🗂️ **Design** | Tables, fields, relationships, value lists, layouts, themes and custom menus |
| 🔎 **Work with records** | Browse, Find, Layout and Preview modes; Form, List and Table views; sort, portals, containers, charts |
| 🧮 **Calculate** | The functions and syntax of FileMaker's formulas, ExecuteSQL and JSON included |
| ⚙️ **Automate** | Scripts, triggers, a debugger and the Data Viewer |
| 🔄 **Exchange** | Import and export Excel, CSV, XML and FileMaker files; print and save as PDF |
| 🤖 **Drive it from outside** | A JSON command line, and an MCP server for AI agents |

<p align="center">
  <img src="assets/screenshots/layout.png" width="820" alt="The same page in Layout mode: the fields, the page and the Inspector">
</p>

It runs on Windows, macOS, Linux, and [in the browser](#web-version). A feature
may be there without behaving like FileMaker in every detail:
[what works from the app](docs/USABILITY.md) and [known gaps](docs/GAPS.md) say where it differs.

## Install

Take the file for your computer from the
[latest release](https://github.com/ripleyXLR8/basecraft/releases/latest)
(`<v>` is the version):

| Platform | Files |
|----------|-------|
| Windows x64, arm64 | `basecraft-<v>-windows-<arch>.msi` (installer), `basecraft-<v>-windows-<arch>-portable.zip` |
| macOS (Apple silicon and Intel) | `basecraft-<v>-macos-universal.dmg` |
| Linux x86_64, aarch64 | `basecraft-<v>-linux-<arch>.deb`, `.AppImage`, `.tar.gz` |

The builds are not signed, so the system warns at the first launch:

- **Windows:** More info › Run anyway.
- **macOS:** System Settings › Privacy & Security › Open Anyway.
- **Linux:** needs Ubuntu 24.04 or as recent a system (glibc 2.39); the AppImage and the tar.gz
  also need WebKitGTK 4.1 (see [Web viewers](docs/USING.md#web-viewers)) and `libxkbcommon-x11`.

<details>
<summary>More about the packages</summary>

- `SHA256SUMS.txt`, in each release, lets you check the files.
- Every package holds the app (`basecraft`) and the command line (`basecraft-cli`).
- The Windows installer and the macOS app add BaseCraft to « Open with » for `.fmp12` files and
  leave the program that opens them by a double-click as it is.
- The tests run on Windows x64, Linux x86_64 and macOS (Apple silicon). The arm64 and aarch64
  packages for Windows and Linux are built but not tested, and the web version is only compiled.

</details>

### Web version

**https://ripleyxlr8.github.io/basecraft/** needs no install. Open or drop a `.fmp12` file:
it stays on your machine, because everything runs locally in the page. The page can't read the
fonts installed on your computer, so texts look different from the desktop app.

## Progress to 1.0

**Estimated overall progress: ~86 %** (▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓░░░) · revised 2027-01-02

Version 1.0 means a faithful single-user FileMaker Pro; server hosting is not part of it.

| Of about 8,700 written rules on how FileMaker Pro behaves | 30 December 2026 | 2 January 2027 |
|---|---:|---:|
| followed exactly, or with a minor difference | 80 % | **86 %** |
| followed exactly | 70 % | **80 %** |

Every rule counts the same, common or rare, and some still have to be confirmed in
FileMaker Pro. What we are working on now is in the
[open issues](https://github.com/ripleyXLR8/basecraft/issues).

![Progress of BaseCraft, in three parts because the way of counting changed twice. Features that work: 34 % to 96 % on 27 and 28 November 2026. Features, stricter count: 83 % to 88 % from 1 to 29 December. Behaviour rules followed: 80 % on 30 December to 86 % on 2 January 2027.](assets/progress.png)

<details>
<summary><b>Features present, by milestone</b></summary>

The first figure (88 %) counted the features present, until 29 December: a less strict
measure. This table still gives it. Details are in [PROGRESS.md](PROGRESS.md).

| Milestone | Weight | Features present | | Basis |
|-----------|-------:|-----:|---|-------|
| M0 Bootstrap | 2 | 100 % | `██████████` | workspace, automatic checks, documents |
| M1 Read `.fmp12` | 15 | 95 % | `██████████` | schema, scripts, layouts checked against FileMaker's XML on 66 templates |
| M2 Calculation engine | 12 | 92 % | `█████████░` | [221 full + 15 partial of 236 functions](docs/COVERAGE.md); 2,003 of 2,022 test expressions give FileMaker Pro 26's result |
| M3 Data engine | 12 | 91 % | `█████████░` | find, sort and summaries follow written specifications; validation, lookups, relookup and import were walked through in the app |
| M4 GUI (browse/find/views) | 15 | 85 % | `████████░░` | [Visually verified: 92 of 110 windows](docs/VISUAL.md) against FileMaker Pro; [65 of 87 capabilities](docs/USABILITY.md) usable from the UI |
| M5 Script engine | 12 | 88 % | `█████████░` | 162 full + 15 partial of 222 steps (45 more give FileMaker's own desktop error); 135 + 3 of 138 `Get` flags; 22 of 26 triggers (the 4 others are FileMaker Go events) |
| M6 Layout mode | 10 | 88 % | `█████████░` | 15 + 4 of 19 object types, 5 + 2 of 7 control styles; groups, guides, format painter, tab order, themes |
| M7 Write `.fmp12` | 10 | 85 % | `████████░░` | FileMaker Pro opens the files written; a save changes the open file in place, page by page, as FileMaker does |
| M8 Import/export, print, security… | 12 | 78 % | `████████░░` | printing uses the Mac's own print dialog; on Windows and Linux it hands a PDF to the system's viewer; 101 of 300 error codes raised |

</details>

## Command line for scripts and AI agents

`basecraft-cli` drives BaseCraft without a window and answers in JSON. Nothing is written to
disk unless you ask for it with `-o` or `--in-place`.

```sh
basecraft-cli info    Contacts.fmp12                       # tables, fields, relationships, layouts
basecraft-cli records Contacts.fmp12 Contacts --find "First Name=ad" --sort "Last Name:desc" --limit 20
basecraft-cli eval    Contacts.fmp12 'Upper ( ${Last Name} )' --table Contacts --record 2
basecraft-cli mcp     Contacts.fmp12                       # MCP server, for Claude and other AI agents
```

The full guide is in **[docs/CLI.md](docs/CLI.md)**: designing a database, import, export and PDF,
the MCP tools, and files hosted by FileMaker Server.

## Take part

Trying BaseCraft on a copy of a real file, and telling us what differs from FileMaker, helps the
most. [CONTRIBUTING.md](CONTRIBUTING.md) lists the ways to help. To report or suggest something,
[open an issue](https://github.com/ripleyXLR8/basecraft/issues). If you want to support the
project, a star helps others find it.

<details>
<summary><b>Build it yourself</b></summary>

```sh
cargo run -p basecraft -- MyDatabase.fmp12   # the app (set BASECRAFT_LANG=fr for French)
cargo test --workspace                       # the tests
cd crates/app && trunk serve                 # the web version
```

If FileMaker Pro is installed, some tests also run against its starter templates. Point
`FMP12_TEMPLATES` at a template folder to use another location. Without them, those tests are
skipped, as on CI.

`fmdump` shows what a file holds:

```sh
cargo run -p fmdump -- MyDatabase.fmp12 tables
cargo run -p fmdump -- MyDatabase.fmp12 records "Contacts"
cargo run -p fmdump -- MyDatabase.fmp12 chunks     # raw path/key/value dump
```

</details>

### Layout of the repository

<details>
<summary>The folders and crates</summary>

```
crates/fmp12   .fmp12 (HBAM7) reader and writer
crates/app     the BaseCraft desktop application (egui)
crates/cli     basecraft-cli: JSON command line for scripts and AI agents
crates/print   Preview-mode pagination and PDF output
crates/remote  FileMaker Data API client (files hosted by FileMaker Server)
tools/fmdump   command-line inspector for .fmp12 files
tools/oracle   scripts that drive a real FileMaker Pro to produce test oracles
docs/          format specification and reference lists
```

Also: `crates/calc` (calculation language), `crates/engine` (records,
found sets, find, sort), `crates/xslt` (XSL style sheets for importing XML),
`crates/script` (script engine) and the clean-room crates (`fmstore`,
`cal01`, `fmformula`, `find`, …; see [CLEANROOM.md](docs/CLEANROOM.md)).

</details>

## Clean-room rework

BaseCraft is being re-derived from specifications that describe what FileMaker Pro does, never
how its code is written. Separate analysts write each one, mostly by observing FileMaker Pro from
the outside, and by disassembling a licensed copy only where observation is not enough. It is
reviewed, then implemented by a fresh agent that sees only the spec. The rules are in
[docs/CLEANROOM.md](docs/CLEANROOM.md).

**Integrated: 124 of 129 specifications**, fully or in part · started 2026-11-28

<details>
<summary><b>The specifications, one by one</b></summary>

| Milestone | Spec | Clean crate | Integrated |
|-----------|------|-------------|:----------:|
| CAL-15 Date and time | ✅ v1.3 | ✅ `cal15`: 1143 vectors | ✅ |
| LOC-01 File locale | ✅ v1.3 | ✅ `locale`: all vectors | 🟡 partial: file locale for conversions and `Evaluate`; typed formulas read with the active locale from the file's Data entry choice (system locale read from Windows; on macOS and Linux de-DE, en-US, fr-FR, ja-JP and 28 more regions, else the file's (day/month/year for an en-US file); numbers, dates and times typed under system formats are stored in the file's form; the CLI reads and writes in the file's formats) |
| CAL-02 Numbers and conversions | ✅ v1.4 | ✅ `cal02`: 923 cells | ✅ |
| CAL-01 Formula syntax | ✅ v1.1 | ✅ `cal01`: 472 vectors (v1.0) | ✅ every formula read through `cal01::parse` |
| CAL-04 Calculation errors | ✅ v1.1 | ✅ in `cal01`: 127 vectors (v1.0) | ✅ error values on cal01's evaluator; stored `?` |
| CAL-03 Evaluation and dependencies | ✅ v1.0 | ✅ `cal01` | 🟡 stored results and recalculation through `cal01::recalc`; auto-enter references |
| STO-01 File header | ✅ v1.1 | ✅ `fmstore`: 74 vectors | ✅ `fmp12` opening and writing |
| STO-02 Pages and chaining | ✅ v1.0 | ✅ `fmstore`: 39 vectors | ✅ `fmp12` reading |
| STO-03a Page instruction stream | ✅ v1.1 | ✅ `fmstore`: 37 vectors | 🟡 `fmp12` reading |
| STO-03b Key order and lookup | ✅ v1.0 | ✅ `fmstore`: 23 vectors + multi-level tests | 🟡 `fmp12` reading |
| STO-03c What FileMaker accepts and writes | ✅ v1.0 | ✅ `fmstore`: 42 vectors + random updates | ✅ `fmp12` writer |
| STO-04 Value encodings | ✅ v1.2 | ✅ `fmstore`: 83 vectors + E37–E39 | 🟡 `fmp12` text (one-character CJK texts kept); repetition keys of fields from 128 through `fmstore` |
| SCH-01 Tables | ✅ v1.0 | ✅ `fmstore`: 69 vectors | 🟡 reading, Manage Database's create / rename / delete (occurrence, layout and default fields kept in `fmp12`) |
| SCH-02 Fields | ✅ v1.0 | ✅ `fmstore`: 65 vectors | 🟡 reading; create, rename, delete, type change between text / number / date / time / timestamp (kind changes, type index key kept in `fmp12`) |
| REC-01 Record storage | ✅ v1.3 | ✅ `fmstore`: 16 vectors + V09–V31 | 🟡 reading through `fmstore::records` (compared on 71 010 records); record set, counter and `FC` (no cap at 255) in REC-01's form; ids from 16 512 in the 3-byte form (older `C0 xx` ids still read, legacy); record nodes kept in `fmp12` |
| REC-03a Index structure and keys | ✅ v1.0 | ✅ `fmstore`: 29 vectors | 🟡 text keys |
| SCH-03 Field options | ✅ v1.7 | ✅ `fmstore`: 237 checks; O39–O43 kittests; O56–O72 engine and script tests | 🟡 reading; option words, side keys and auto-enter lists written by `set_options` (bits outside SCH-03 kept in `fmp12`), serial on commit, last visited value and strict types included; v1.3 *Calcul* dialog: context (`05` key `04`), table menu, *Pas de calcul si…* (W5 `0020`), storage options, syntax errors with the faulty part selected; auto-enter on duplicates, emptied fields and imports |
| REC-03b Index upkeep | ✅ v1.0 | ✅ `fmstore`: 15 checks | ✅ record saves |
| CAL-42a Stored formulas: structure | ✅ v1.0 | ✅ `fmformula` | 🟡 `fmp12::calc` reads every stored formula and checks and writes `05`; `06` and forms outside the spec on the earlier codec |
| CAL-42b Stored formulas: codes | ✅ v1.0 | ✅ `fmformula`: 230 functions, 138 Get | 🟡 through CAL-42a; codes outside §4 on the earlier codec |
| SCH-04 Occurrences and relationships | ✅ v1.7 | ✅ `fmstore`: 44 checks | 🟡 `fmp12` reading; the graph's boxes, display states and drawing order (v1.4 §2.7, G01–G06) read and written by Manage Database; v1.5 §2.8: « Sélectionner la table » on a double-clicked box gives an occurrence another base table (name made unique, « T2 2 »; V20–V22); v1.6: « Modifier le lien » lists a match field the new table lacks as « <inconnu> » and opens normally (V23); v1.7 §2.9: the field-use tree `03/11/01/0E` is never patched: an edit that can change dependencies (field created, deleted or redefined, relationship added, edited or deleted, base table changed) drops the affected tables' nodes for FileMaker to rebuild (U02–U04), and BaseCraft computes dependencies from the formulas, so a file without the tree opens and recalculates (U05, U06) |
| CAL-10a Text functions (core) | ✅ v1.0 | ✅ `cal01`: 892 rows | ✅ `calc` |
| CAL-10b Values, words, filters | ✅ v1.0 | ✅ `cal01`: 550 rows | ✅ `calc` |
| CAL-12 Number functions | ✅ v1.0 | ✅ `cal01`: 314 rows | 🟡 `calc` (not Pi, SetPrecision) |
| CAL-17 Logical functions | ✅ v1.0 | ✅ `cal01`: 303 rows | 🟡 If/Case/Choose, While, Evaluate, IsValid… on cal01 |
| REC-03c Full weight table | ✅ v1.0 | ✅ `fmcollate` | ✅ `calc`, `engine`, `fmp12` |
| FND-01 Find requests | ✅ v1.1, v1.6 (J20) | ✅ `fmfind`: 186 vectors | ✅ `engine` |
| FND-04 Record sort | ✅ v1.0 | ✅ `fmfind`: 73 vectors | ✅ `engine` |
| FND-03 Related finds | ✅ v1.0 | ✅ `fmfind`: 41 vectors | ✅ `engine` |
| FND-05 Found sets | ✅ v1.0 | ✅ `fmfind`: 34 vectors | ✅ `engine` |
| SCH-06 Value lists | ✅ v1.4 | ✅ `fmstore`: 35 vectors + V30–V33 | 🟡 reading, creating, `ValueListItems` through `fmstore`: all three options in byte 2, custom lists' empty lines kept (rename, change, delete kept in `fmp12`) |
| SCH-07 Custom functions | ✅ v1.0 | ✅ `fmstore` + `fmformula` + `cal01` | 🟡 `fmp12` reading |
| REC-06 Serials and UUIDs | ✅ v1.5 | ✅ `fmstore` + `cal01` | ✅ `engine` (creation, commit, duplicate, `0C` on save), app, scripts, `Get ( UUID )`; v1.3 `Length` of a text serial in a number field; serials on commit given before validation |
| REC-02 Global fields | ✅ v1.3 | ✅ `fmstore` + `fmfind` | ✅ `t/08` read and written by `fmstore`, no record opening, unstored calculations, relationships (a typed global on field exit), finds; « Ne pas évaluer… » honoured in every context |
| REC-07 Locking and transactions | ✅ v1.5 | ✅ `fmstore` | ✅ `script` (revert on error by the v1.3 rule, editor check, locks between windows, Revert and Open options, errors at commit; records copied at Open Transaction; v1.5: the Script Workspace adds Open Transaction with its Commit Transaction) |
| SCR-01 Script storage | ✅ v1.1, v1.3.2 | ✅ `fmstore` | 🟡 branch positions, stored sort orders, name index keys |
| SCR-02 Script execution | ✅ v1.3.1 (§2.6 Script Debugger, §2.6.1 breakpoints) | ✅ `fmstore::runtime` | ✅ call stack, variables (`callstack`); Script Debugger: Pause on Error, Set Next Step, breakpoints (saved in the file), Disable Script Triggers |
| SCR-03 / SCR-05 Errors | ✅ v1.0 | ✅ `fmstore::runtime` | 🟡 `LastError`, error capture, alerts, the error state around trigger scripts (`callstack`) |
| SCR-10 Control steps | ✅ v1.0 | ✅ `fmstore` | ✅ |
| SCR-14 Records steps | ✅ v1.1 | ✅ `fmstore` | 🟡 New, Duplicate, Open, Delete, Revert; Commit's « skip validation »; Set Field By Name's names (`recordsteps`) |
| CAL-33 / CAL-36 Get functions | ✅ v1.0 | ✅ `cal01` | ✅ `calc`: result types and outside-a-script values from `cal01`, the record, window and script values from `engine` and `script` |
| CAL-16 Aggregate functions | ✅ v1.0 | ✅ `cal01` | 🟡 all on cal01, Min and Max included |
| CAL-18 JSON functions | ✅ v1.3 | ✅ `cal01` | ✅ `calc` |
| SCR-13 / SCR-15 Fields and found-set steps | ✅ SCR-13 v1.6, SCR-15 v1.0 | ✅ `fmstore` | 🟡 Omit Multiple's count, stored sort orders and find requests, Modify Last Find (`foundsteps`); Replace Field Contents' serials (`fieldsteps`); where insert steps write (`editsteps`) |
| LAY-01 Layouts and parts | ✅ v1.5 | ✅ `fmstore` | 🟡 reading (catalogue order, entries, property block, theme, parts) through `fmstore`; parts, part lists, width and the layout trigger count written by `fmstore` (catalogue edits, menu set and print settings still `fmp12`) |
| SCR-11 Navigation steps | ✅ v1.1 | ✅ `fmstore` | 🟡 Go to Record's destination (`foundsteps`); Go to Layout, Portal Row, Object and Related Record rules (`navsteps`) |
| REC-04 Number and date index keys | ✅ v1.0 | ✅ `fmstore` | 🟡 record saves (keys in the file's formats; compared with FileMaker for a French file only) |
| REC-08 Containers | ✅ v1.9 | ✅ `fmstore` | 🟡 record values (hex ids), new streams (PNG, JPEG, GIF, `DPI_`), key 04 MD5 and dedupe, renamed files, GetAsText of open storage, base folder from catalogue 38, `D8` on new entries, by-reference lines, GetContainerAttribute storage types; File › Manage › Containers (base folder, thumbnails option) |
| STO-05 Consistent writing | ✅ v1.1 | ✅ `fmstore` | ✅ in place by default (app and CLI `--in-place`); check at an unclean opening with `Recuperer.log`, damaged files refused; opt-out `in_place_saves=false` / `--whole-file`; encrypted files and the web build are written whole |
| SCR-21 / 20 / 16 Misc, menu, window steps | ✅ SCR-21 v1.2, SCR-16 v1.4 | ✅ `fmstore` | 🟡 Show/Hide, View As, zoom levels; the window a step names, Move/Resize geometry, Show Custom Dialog's input commit, new window names, Resize to Fit (`windowsteps`); v1.2: New Window's style value and options dialog, clipboard `NewWndStyles`, the four styles run (Floating on top, Dialog and Card disable their parent, Card borderless, centred and dimming), `Get ( WindowStyle )`; v1.3: clipboard `WindowArrangement` / `ScrollOperation`, Arrange All Windows (tile horizontally, vertically, cascade) and Scroll Window (Home, End, Page Up/Down) run; SCR-16 v1.4: Go to Related Record's new-window style (same options dialog, clipboard, run), the two steps' option in bytes 22–23 with flags 0002 (a new step none); SCR-21 v1.1: Show Custom Dialog's three input fields, variable targets and password option stored, edited, copied and pasted, and run; SCR-21 v1.2: Show Custom Dialog at run time (inputs stacked 1→3 under their labels and preloaded with their targets' values, button 1 rightmost and default, a « valider » button sets every target, variables and the password in clear, another sets none; the password input shows bullets and gives accessibility no text) |
| SCH-05 External data sources | ✅ v1.9.1 | ✅ `fmstore` | 🟡 sources added, edited and deleted; Open File / Close File (hidden opens, `DatabaseNames`, `WindowNames`); the other file's tables shown and their records edited, replaced, relooked up, imported and deleted under its own privileges, cascading deletes through several files; protected files asked about at each opening; not ODBC sources, nor global fields of such a table |
| SCR-17 File steps | ✅ v1.0 | ✅ `fmstore` | 🟡 Write and Read formats, what a read takes (`datasteps`) |
| APP-02 File options | ✅ v1.1 | ✅ `fmstore` | ✅ key `02 18` read and written through `fmstore` (File Options dialog, the 32-byte form), the named open layout, hidden toolbars, default fields, file triggers |
| FND-06 Summary fields | ✅ v1.1 | ✅ `fmfind` + `fmstore` | 🟡 `engine` |
| CAL-20 Design functions | ✅ v1.0 | ✅ `cal01` | 🟡 `calc` (names and IDs, value list items, field functions, layout objects, RelationInfo; no file name for another file's occurrence, repetitions always vertical) |
| CAL-11 Text formatting | ✅ v1.1 | ✅ `cal01` | ✅ `calc` |
| CAL-13 / 14 Trigonometry and finance | ✅ v1.1 | ✅ `cal01` | ✅ `calc` |
| CAL-19 Containers and encodings | ✅ v1.5 | ✅ `cal01` | 🟡 `calc` (encodings, digests, ReadQRCode and GetTextFromPDF) |
| CAL-21 Miscellaneous functions | ✅ v1.1 | ✅ `cal01` | 🟡 `calc` (path conversion) |
| CAL-41a ExecuteSQL (part 1) | ✅ v1.1 | ✅ `cal01` | ✅ `calc` |
| LAY-03 Field data formats | ✅ v1.2 | ✅ `cal01` + `fmstore` | ✅ yes: key 13 read and written by `fmstore`, every format shown by `cal01::display` (dates of non-French files kept) |
| LAY-05 Conditional formatting and hiding | ✅ v1.1 | ✅ `fmstore` + `cal01` | 🟡 `print` / `app`: effects, last-wins stack and value conditions on the stored operand; fill kept under mask bit 4 |
| LAY-06 / 09 Anchoring, tab order, merge fields | ✅ v1.0 (LAY-09 v1.5) | ✅ `fmstore` + `cal01` | 🟡 `fmp12` / `engine` / `print`: anchor bits, merge field references, numbered symbols, Insert › Page Number Symbol with nothing selected (a new `{{1015}}` text object), Tab skips hidden fields, the placeholder bit (7.1 = 8: merged and symbols replaced only with it; `<TextObj flags>` on copy and paste); v1.11 §2.6: objects move and stretch with the window in Browse and Find mode (List view: across only), in portals (more rows), groups and button bars too; not in panels |
| IO-03 XML export and import | ✅ v1.2 | ✅ `fmstore` | 🟡 partial: `engine` FMPXMLRESULT export; XML import (app, Import Records step, CLI) reads FMPXMLRESULT with `fmstore::xmlimport` (717/718) |
| IO-04 Import between FileMaker files | ✅ v1.0 | ✅ `fmstore` | 🟡 partial: `script` Import Records reads a stored .fmp12 source (key `86`), containers with their files, option bits and map codes; per-field auto-enter options left |
| PRN-01 Pagination and preview | ✅ v1.13 | ✅ `fmstore` | ✅ `print` (Print Setup saved in the file; preview and PDF pages through `fmstore::paginate`: fit rule, footers, summaries, page breaks, hide when printing, sliding up and left; Table view's columns and rows; A4 PDF; Print dialog: found set, current record or blank record, first page number) |
| LAY-07 Views and preview mode | ✅ v1.0 | ✅ `fmstore` | 🟡 partial: stored views through `fmstore::layouts::Views`, View As cycling, preview pages in scripts (not `Get ( PageNumber )` after leaving Preview) |
| IO-02 Excel export and import | ✅ v1.5.1 | ✅ `fmstore` | 🟡 partial: `engine` .xlsx export and import (sheet, title, subject and author options, layout columns; fields in portals included) |
| CAL-32 Layout and window Get functions | ✅ v1.0 | ✅ `fmstore`, `cal01` | 🟡 partial: `script` window geometry, content size and window states through `cal01` (not PrinterName; CustomMenuSetName in scripts only) |
| SCH-08 Custom menus | ✅ v1.8 | ✅ `fmstore` | 🟡 a custom set's menu bar in Browse, Find and Preview modes (menus filtered by *Inclure dans le mode*), the file default set (new files have it), `Get ( CustomMenuSetName )`, Install Menu Set (runs, clipboard XML, stored record), the standard command ids of the *Edition* / *Affichage* copies (items run by id), Manage Custom Menus' menus tab (*Créer…* empty or from *Edition* / *Affichage*, *Modifier…*: name, title, modes), set names in Layout Setup and Manage Layouts; the menu sets tab and the item editor (command, sub-menu, separator, name, shortcut, Install If); items and menus are moved; an item's action step is kept and runs (not yet one that names a field or a layout) |
| STO-07 Save a Copy As | ✅ v1.1 | ✅ `fmstore` | 🟡 partial: the app's File › Save a Copy As (each type), the script step and `basecraft-cli save-copy` write `fmstore::copies::save_copy`'s copy, compacted copy, clone and self-contained copy (external container data stays outside); the step returns an error when the copy is not written |
| CHT-01 Charts | ✅ v1.0 | ✅ `fmstore` | ✅ yes: Chart tool and Chart Setup through `fmstore::charts` (default block, type, source, titles, series, legend, grid, pie options, related table and sort); Browse, Preview and PDF from `series_related` |
| CHT-02 Chart settings block | ✅ v1.8 | ✅ `fmstore` | ✅ yes: with CHT-01; text styles, colours and number formats kept, not edited |
| LAY-04 Styles and themes | ✅ v1.8, v1.9 §2.13 | ✅ `fmstore` | ✅ yes: BaseCraft's theme on new layouts, Save as New Style through `save_style_to_theme`; Layout, Browse and Preview draw the themes' styles through `fmp12::theme`; BaseCraft's themes are written in FileMaker's form by `fmstore::themes` (opened in FileMaker Pro 26), and older ones converted when the file is saved; v1.6: Save Changes to Current Style and Rename Style, held by the layout until its theme is saved. v1.2: objects' override blocks by part and state (field 5.1, clipboard `LocalCSS` both ways), hover / pressed / focus / placeholder overrides drawn in Browse mode, the Inspector's style and theme menus (Restaurer modif. dans Style, a theme style applied, Enreg. sous nv thème…, Renommer thème…); Format › Style on text objects and part of their text, Size › Other… and the Paragraph dialog (v1.7) |
| IO-07 Save a Copy as XML | ✅ v1.2 | ✅ `fmstore` | 🟡 partial: the app's Tools › Save a Copy as XML…, the script step (code 3), `basecraft-cli save-xml` and MCP `save_xml` write `fmstore::xmlcopy::save_as_xml`'s document, calculation texts from BaseCraft's formula decompiler (the app's dialog chooses files and catalogues; details, binary data and split files greyed; the CLI's headless step writes it too) |
| FND-02 Finds on numbers, dates and times | ✅ v1.0 | ✅ `fmfind` | ✅ yes: `engine`, the find steps and the app's Find mode use `FindError::code()`: 400 (criterion refused) keeps the found set, 401 (nothing found) |
| CAL-34 Field and object Get functions | ✅ v1.0 | ✅ `fmstore`, `cal01` | 🟡 partial: `script` active field, object, portal row, selection and record through `cal01` (fields a script entered) |
| PRN-02 PDF output | ✅ v1.5 | ✅ `fmstore` | ✅ yes: File › Print, Save Records as PDF, `print-pdf` and MCP `print_pdf` draw `fmstore::pdf` shapes (paths, styled runs, images, icons) and write them with `fmstore::pdf`; the old writer is deleted. Charts are vector shapes, not `ChartImage`. Fonts: installed TrueType faces, else egui's bundled Ubuntu Light / Hack (always on the web) ; « Numéroter les pages à partir de » N prints page position + N − 1 on every page (F23: Print dialog, and the stored N of the Save Records as PDF and Print steps); the steps' stored page numbering and page range (v1.5, F25–F29: step 144's parts `0001`, `0004`–`0006`, Print's value `88` block `Comm`, printer blocks kept as read, never made up) pasted, copied and used by a script run; the Save Records as PDF step's source and appearance (found set, current record, blank record as formatted / boxes / underlines / placeholder) stored, pasted, copied and used by a script run (F24) |
| SCR-23 PDF script steps | ✅ v1.0 | ✅ `fmstore` | ✅ yes: script steps 243–247 build the PDF with `fmstore::pdfsteps::PdfDoc`; not a PDF gives 830 |
| STO-06 Verify and Recover | ✅ v1.0 | ✅ `fmstore` | 🟡 partial: the app's File › Recover… (desktop), `basecraft-cli check` / `recover` and MCP `check_file` / `recover_file` run `fmstore::recover`, write `Recuperer.log` and never touch the source (alerts and log in the interface's language, English wording ours 🔸; the check at an unclean opening is STO-05's) |
| APP-04 Undo and Redo | ✅ v1.2 | ✅ `fmstore` | ✅ yes: Edit › Undo / Redo labels from `fmstore::undo`; Browse typing, cut and paste per field being edited (egui's TextEdit undo bypassed, emptied on leaving the field); Layout mode Nouveau / Déplacer / Supprimer and the named §2.3.1 steps (Redimensionner, Aligner, Associer, Réorganiser, Verrouiller, Formatage for every property change), kept over Browse; step 45 on the same history |
| APP-06 Manage Value Lists dialogs | ✅ v1.0 | — (UI) | ✅ yes: File › Manage › Value Lists… creates, edits, duplicates and deletes lists (custom values or fields), written on OK; another file's list and language re-sort greyed |
| APP-07 Portal setup and portals in Browse mode | ✅ v1.0 | — (UI) | 🟡 partial: « Table externe » (occurrence, sort, filter, rows 1–1000) written through the layout writer; row selection and Ctrl+E deletion of the related record; creation row; deletion, scroll bar, reset and row-state options stored; rows drawn with the theme's row, alternate and active looks (alternate rows counted from the first related record 🔸) |
| APP-08 Manage Layouts and Part Setup | ✅ v1.0 | — (UI) | ✅ yes: File › Manage › Layouts… (Ctrl+Alt+T): layouts, folders and separators in order, duplicate after, delete, new folder / separator / layout after the selection, menu check box, search, ▲ ▼ and drag, Open in a new window; Layouts › Part Setup…: create, change kind, reorder, delete parts, sub-summary above / below; part options greyed |
| APP-09 Button, tab control and slide control setup | ✅ v1.4 | — (UI) | 🟡 partial: vertical button bars, popover contents in the file and the clipboard XML, button popover (styles, label, icon, Aucune action / Action unique / Exécuter script with « Définir le script »), tab control dialog (calculated names, create / rename / delete, front tab, justification, width), slide control panel count in the Inspector; Format › Button / Tab Control / Slide Control Setup; the script parameter is stored; popovers open on their stored side as FileMaker places them (v1.3 §2.7); tab justification, width and shared style applied but not stored |
| APP-10 Context menus | ✅ v1.1 | — (UI) | 🟡 partial: right-click menus on fields (Browse, Find), the record's and the request's empty area, Layout mode's field and text objects, part labels (*Elément…* edits that part) and background, each item the menu bar's command, shortcuts only on the size items, *Coller* following the clipboard, a right-click on another field entering it; quick chart greyed |
| APP-13 Window menu, go-to dialogs, Inspectors | ✅ v1.5 | ✅ `fmstore` (label, title, help) | 🟡 partial: View › Show (four items), New Inspector, Accessibility Inspector; label, title and help given to screen readers and written by Save a Copy as XML; the « ? » button does nothing |
| LAY-08 Rendering in Browse mode | ✅ v1.1, v1.3 | ✅ `fmstore` | 🟡 partial: Browse mode draws fields, text, rectangles, lines, ovals, pictures and portals from `fmstore::render`'s display list; a field's editor sits on its text box. Tab controls, popovers, slide controls, web viewers, charts, buttons and styled text keep the app's own painting; shadows as measured (v1.3) |
| IO-06 Folder import | ✅ v1.0.1 | ✅ `fmstore` | ✅ File › Import Records › Folder…, the Import Records step and `basecraft-cli import <folder>` list the folder with `fmstore::folderimport` |
| LAY-11 Labels and envelopes | ✅ v1.3 | ✅ `fmstore` | ✅ yes: Layouts › New Layout/Report › Labels (J8159 or Other) and Envelopes; Layout Setup › Printing written through `set_print_setup` |
| LAY-12 New Layout/Report and the Report assistant | ✅ v1.0 | ✅ `fmstore` | ✅ yes: the dialog's « Modèle n°N », device type rows (Continue greyed until a printer type is picked), Width / Height; the 8-screen Report assistant and its *Rubrique* picker; the report layout (header labels and date, one leading sub-summary per category, body, the parts of the subtotals and grand totals, List view) and its 3-step script with a stored sort; sub-summary bands before each group in List view and Preview when sorted by the break field. 🔸 not built: footer and other header items, run automatically, the printer report |
| LAY-15 Drop-down lists and pop-up menus | ✅ v1.0 | — (UI) | ✅ yes: search in the open list, a pick goes to the next field, auto-complete, « Edit… » and « Other… » in Browse and Find mode, the options in the Inspector, in Table view's cells too |
| APP-01 Standard windows and menus | ✅ v1.1 | — (UI) | 🟡 `app`: menu bar of each mode from one table (labels, order, separators, shortcuts, greyed not removed), checked against annexes A–D v1.1 (File › Manage, File › Récent); toolbar and layout bar per mode; items BaseCraft cannot do yet are greyed (`crates/app/tests/app01/known.tsv`) |
| LOC-02 Languages | ✅ v1.0 | ✅ `fmlocale`, `fmstore` | 🟡 partial: new fields take the file locale's index language (application language not fed to `fmlocale`) |
| LAY-10 Button icons | ✅ v1.1 | ✅ `fmstore` | ✅ yes: icon library and field 16 written through `fmstore`, segment edges, icons drawn from `svg_icon_paths`; `PLACEHOLDER_SVG` and the user's SVGs only |
| APP-03 Preferences | ✅ v1.1 | — | 🟡 app only: the five tabs' settings and defaults in BaseCraft's settings file; recent files list, default fields of new files, automatic layout saves, startup file applied |
| APP-05 Manage Database dialog | ✅ v1.1 | — (UI) | 🟡 `app`: File › Manage › Database… (Ctrl+Shift+D, Layout mode's Manage button): Tables, Fields (8 types, Ctrl+letter, Options… for auto-enter, validation, storage, calculation, summary), occurrences and relationships on the graph (drag, resize, collapse, links drawn between fields), « Modifier le lien » (several pairs, create / delete / sort options per side); a working copy committed on OK through `reload_schema`; APP-05's messages; Copy / Paste of tables and fields; no Import, no Advanced…, graph zoom, notes and alignment tools inert |
| CAL-37 Device and hardware Get functions | ✅ v1.0 | ✅ `cal01` | ✅ `script` screen, modifier keys and NIC addresses through `cal01`; UUIDNumber from `cal01` |
| LOC-03 Spelling | ✅ v1.4 | ✅ `fmstore` | ✅ yes: Edit › Spelling (Check Selection / Record / All, Check Layout with Replace on the whole layout, Select Dictionaries, Edit User Dictionary with Import / Export), File › File Options › Spelling, underline while typing once there is a main dictionary. No dictionary is shipped: a Mac's own spelling checker is used, or pick a word list (one word per line, or a Hunspell `.dic`, base forms only) in Select Dictionaries; the user dictionary is `User.upr` in BaseCraft's settings folder, or a `.upr` file chosen or created there |
| CAL-23 Japanese functions | ✅ v1.1 | ✅ `cal01` | ✅ all 12 on `cal01` through `calc`, no wrappers left (v1.1: J16–J19) |
| SCR-18 Account script steps (envelope) | ✅ v1.0 | ✅ `fmstore` | — |
| FND-07 Quick Find | ✅ v1.1 | ✅ `fmfind`, `fmstore` | ✅ yes: the Browse toolbar box (shown only when the layout has Quick Find on) and step 150 run `fmfind::quick_find` over the layout's included fields (related ones too); 400/401 keep the found set, 401 shows the no-records alert; Layout Setup « Activer la recherche rapide » (F1) and « Réinitialiser la recherche rapide »; Inspector › Data › Behavior « Inclure la rubrique dans la recherche rapide » (8.1 bit 8000 and object flag 00400000), undone as Formatage |
| CAL-22 Mobile functions (desktop) | ✅ v1.0 | ✅ `cal01` | ✅ `calc`: the five Mobile functions are `cal01`'s |
| FND-08 Saved and recent finds | ✅ v1.1 | ✅ `fmstore` | 🟡 partial: finds performed in the app and by Perform Find are recorded in the file (`02/5d/10`) with `fmstore::savedfinds`; Records › Saved Finds lists saved finds and the 10 newest recent finds by label, runs them (a saved find moves to the top), clears the recent list for the session; Save Current Find… proposes the label as name; Edit Saved Finds… (menu and step 149) lists, orders, deletes and edits (Edit… reopens the save dialog on that find); Advanced… opens Find Requests (Action / Criteria list, New/Edit/Duplicate/Delete) and Edit Find Request (Action, Field / Criteria list, occurrence and fields, Repetition, Criteria, Insert Operator, Add/Change/Remove), the edits saved into the find (v1.1); the Quick Find magnifier opens the in-memory Quick Find history (Recent Finds, newest first, Clear Recent Searches), apart from the recent finds. Gaps: the omit action's label, the history's length and lifetime not specified; recent finds reach the disk with the next File › Save |
| ADD-01 Add-ons | ✅ v1.0 | ✅ `fmstore` | ✅ yes: Tools › Create Add-on… and step 96 into BaseCraft's `Extensions` folder (or one you pick); Tools › Add-ons… installs and uninstalls |
| ADD-02 Theme packages | ✅ v1.0 | ✅ `fmstore` | ✅ yes: Change Theme… with Import Themes… (personal themes only; Cancel undoes, OK applies) |
| ADD-03 Starter templates | ✅ v1.0 | — | ✅ yes: Launch Center › Create › BaseCraft's own Contacts and Tasks templates |
| NET-06 fmp:// URLs (local) | ✅ v1.0 | ✅ `fmstore` | — |
| NET-05 Web Viewer (local content) | ✅ v1.0 | ✅ `fmstore` | — |
| NET-03 Insert from URL | ✅ v1.1 | ✅ `fmstore` | 🟡 step 160 through `fmstore::urlfetch`: URL encoding (1630 for a space when off), FileMaker's default headers, the cURL options NET-03 tried (`--form`, `--fail`, `--data-raw` new), storage by target (charset, binary by type then content: 507 / 17, container names), NET-03's error codes (401 1627, `--show-error` 1631 with the body, `--fail` 1631, timeout 1629, schemes 5 / 1630 / 1631), `file:` URLs, form files and texts from variables, reply charsets. Gaps: header names lower case in `-D` / `-I` text; with encoding off `"<>\^`{}` go encoded |
| CAL-38 Network and server Get functions | ✅ v1.0 | ✅ `cal01` | ✅ `calc`: local-file values from `cal01`, SystemIPAddress from the machine's list filtered by `cal01` |
| IO-08 FileMaker clipboard formats | ✅ v1.0 | ✅ `fmstore` | 🟡 partial: Copy / Paste in Manage Custom Functions, Manage Database (tables, fields), the Script Workspace and Layout mode go through `fmstore::clipboard`; on Windows BaseCraft ↔ FileMaker copy/paste works through the registered `Mac-XM??` formats (see [Clipboard](docs/USING.md#clipboard)) |
| PLG-01 Plug-in envelope | ✅ v1.0 | ✅ `fmstore` | — |
| PLG-02 Plug-in installation | ✅ v1.1 | ✅ `fmstore`, `cal01` | — |
| SEC-01 Accounts and authentication | ✅ v1.7 | ✅ `fmstore`: 7 password vectors, 7 `0A` vectors, RFC HMAC/PBKDF2 vectors, I01–I06 (tag `04`, verifier tail), L12–L26 and a write round trip | ✅ accounts read, checked and written through `fmstore::accounts` (verifier with or without its tail, tag `04`, the guest's own verifier, numbers never reused, `0A` in local time); login dialog with the guest button, 4 attempts (wrong old passwords in the change dialog count), forced-change dialog, expiry by calendar days; Re-Login to an inactive account gives 210; account steps give 6 on a read-only file, as their last check; Change Password's dialog pre-filled with the step's passwords, the fields at OK count (Cancel 1); a differing confirmation shows the mismatch alert and keeps the dialog, a wrong old password (212) or new = old (209) closes it with no alert; *Qualité* by a rule with the spec's properties (exact formula unknown). The old account writer is deleted. Refused, not guessed: 128 accounts or more, files without a seed (`02/05` ≤ 10); v1.7: File Options › *Connexion via* can be unticked (the file loses its stored account name, key `10` of `17/01/01`), and the next opening shows « Ouvrir "<file>" » with the operating system's user name and the credential manager box off and inert (no password is stored); File › *Modifier mot de passe…* is the step's dialog for the current account |
| SEC-02 Privilege sets | ✅ v1.2 | ✅ `fmstore`, `fmp12` (S20–S22 round trips) | 🟡 Manage Security: *Enregistrements* drop-down and *Privilèges personnalisés d'accès aux enregistrements* (per table and [Toute nouvelle table]: *Affichage*, *Edition*, *Création*, *Suppression*, *Accès aux rubriques*; « limité… » opens *Calcul* with the Boolean notes (the calculation stored with the set) or the per-field list modifiable / lecture seule / accès refusé), applied in Browse (view, edit, create, delete, read-only and no-access fields); *Modifier le privilège étendu* (`17/03/05/<id>` from 12); new sets get `fmreauthenticate10`; the S23 alert for a full access account without password. Record rights keep the existing bit order (create 7–6, view 5–4, edit 3–2, delete 1–0; agrees with §2.7's `55`, `10`, `1001`) and the existing stored limited calculations (written, read, evaluated, in the digest); field access `aucune` (only presumed `00`) is refused with a message |
| SEC-03 Encryption at rest | ✅ v1.0 | ✅ `fmstore::ear`: E01–E03 vectors, the repo's three encrypted fixtures, damaged page, re-encryption and full-page round trips | ✅ every encrypted file opened, checked and saved through `fmstore::ear` (verifier, keys, HMAC-SHA256 checks, AES-256-CBC pages, 4 044-byte relayout); the old `fmp12::ear` is deleted. Saves keep the salt and draw new IVs |
| SEC-04 Secure container storage | ✅ v1.0 | ✅ `fmstore::containers`: U01, U03, U05 vectors, the repo's secure fixtures (plain and at rest), insert / share / read / release round trip | ✅ secure files found at their SEC-04 path from key `04`, encrypted and decrypted through `fmstore::containers`; the old MD5 folder scan (`secure_files`) and fmp12's AES code are deleted |
| SEC-06 File access protection (envelope) | ✅ v1.0 | ✅ `fmstore` | 🟡 the other file's protection is read and asked about at each opening; the list of authorized files is neither trusted nor written |
| REC-05 On-disk indexes | ✅ v1.2 | ✅ `fmstore` | ✅ yes: every save of the app, CLI and MCP rebuilds the indexes of edited tables with `fmstore::index::rebuild_indexes` (REC-05 §2.4 full rebuild; dropped with W4 cleared when a value has no key; multi-line texts keyed once per line by fmstore) |
| SCR-04 Layout and object triggers | ✅ v1.1 | ✅ `fmstore` | 🟡 read and written by `fmstore`; modes checked for object triggers, OnLayoutExit before leaving (cancellable); the firing itself is still the app's and the script engine's |
| CAL-41b ExecuteSQL (part 2) | ✅ v1.2 | ✅ `cal01` | ✅ `calc` |
| IO-01 Text import and export | ✅ v1.4 | ✅ `fmstore` | 🟡 partial: `engine` tab, CSV and merge export and import (character sets chosen or guessed; not step options) |
| SCR-12 / 19 Editing and spelling steps | ✅ v1.1 | ✅ `fmstore` | 🟡 Set Selection's range, Cut, Copy, Clear and Paste on the selection (`editsteps`), Undo/Redo's action |
| CAL-40 Custom function evaluation | ✅ v1.0 | ✅ `cal01` | ✅ custom functions on cal01's evaluator through `calc`; parse cache |
| CAL-30 Session and account Get functions | ✅ v1.1 | ✅ `cal01`: G01–G07, G10–G12, G14, G15, G19, G20 | ✅ `engine`, `script`, `calc` through `cal01`'s rules: the name as typed, `[Guest]`, account types, English standard set names, sorted keywords, [Full Access] inside full-access scripts but not their sub-scripts, days left by 24-hour periods (-1 without expiry), empty session id and group, PersistentID from the machine's SMBIOS UUID; 212 for the guest by name |
| CAL-31 / 35 / 39 Get functions | ✅ v1.2 | ✅ `cal01` | 🟡 partial: `calc` through `cal01` with the machine's values (clock, folders, system, free disk space, cache file numbered per file opening); FileLocaleElements is cal01's; FileName/Path/Size only in scripts and the Data Viewer |
| LAY-02 Layout objects | ✅ v1.24 | ✅ `fmstore` | 🟡 v1.19: *Défini par calcul* in Browse mode, its calculation stored at `05/<id>/92`, copied and pasted as `<CanEntryCalc>` after `</FieldObj>`, set in the Inspector through Specify Calculation and evaluated when the field is entered (X47; 🔸 Find mode's, the `0D` display-cache copy not written); v1.17: drop-down lists, pop-up menus, checkbox and radio button sets set to *Sélectionnable uniquement* or *Visualisable uniquement* never change the field (selectable only: entered by a click, the drop-down still opens its list), a field's value list in the clipboard XML (`ValueList`, `DDRInfo` › `ValueList`); v1.15: a field object's clipboard form (`Bounds`, `FieldObj` with its seven attributes, `Name`, `Styles`, `PlaceholderText`, `DDRInfo`), the placeholder bits corrected (`0x20000` = has one, `0x10000` = not in Find mode), the scroll bar's style 68 on edit boxes only, Tab / Return typing a tab / a new line when their option is off, the magnifier beside the Find-mode placeholder; v1.14: a script button's « current script » option (16.3.2, `<CurrentScript>`, copied and pasted, applied while a script is paused), grouped text buttons; reading (object block, stacking order, records, texts and styled texts, names, calculations, tab order) through `fmstore`; adding, moving, resizing and deleting objects, texts, names, the field index, `0A`, `08` and the tab order written by `fmstore` (a new object's record is built on a prototype by `fmp12`, 🔸 its other fields; paragraph runs still `fmp12`) |
| IO-05 ODBC import | ✅ v1.2 | ✅ `fmstore` | 🟡 File › Import Records › ODBC Data Source… (data source list, account, SQL query builder, mapping without preview), the Import Records step (802 / 1408, credentials as literals) and `basecraft-cli import --odbc-dsn`; values converted by column type (`engine::odbc`). The step's stored form and its clipboard XML are `fmstore::odbcimport`: Copy and Paste in the Script Workspace carry it, a pasted step is stored like one set up in the dialogs. Its line names the table, method and character set, and its query is cut to the pane's width, the line wrapping part by part |

</details>

## Documentation

| | |
|---|---|
| [docs/USING.md](docs/USING.md) | Clipboard, ODBC import, web viewers, protected files, crash log |
| [docs/CLI.md](docs/CLI.md) | The command line, the MCP server and remote files |
| [docs/USABILITY.md](docs/USABILITY.md) | What can be done from the app, checked as a user would |
| [docs/GAPS.md](docs/GAPS.md) | Known differences from FileMaker |
| [docs/FORMAT.md](docs/FORMAT.md) | Our specification of the `.fmp12` format |
| [docs/reference/](docs/reference) | Lists of calculation and `Get()` functions, used to measure coverage |
| [CHANGELOG.md](CHANGELOG.md) | What changed in each version |
| [SECURITY.md](SECURITY.md) | How to report a security problem privately |

## Related project: basecraft-server

[**basecraft-server**](https://github.com/ripleyXLR8/basecraft-server) is a separate project. It is a server that hosts `.fmp12` files for several users at once, and aims to work with FileMaker Pro and BaseCraft clients.

It is at an early stage: its progress is tracked in [its STATUS page](https://github.com/ripleyXLR8/basecraft-server/blob/main/docs/STATUS.md).

The two projects share no code.

To work today on a file hosted by FileMaker Server, see [Remote files](docs/CLI.md#remote-files-filemaker-server-data-api).

## Credits

The sector and byte-code layer is based on the public notes of
[fmptools](https://github.com/evanmiller/fmptools) (MIT) by Evan Miller.

A big thank you to [@rhaksw](https://github.com/rhaksw), BaseCraft's first code
contributor: Table View, sliding and precise printing, report totals, the Mac
version (menu bar, print dialog, spelling, Finder, shortcuts), and careful bug
reports measured in FileMaker. Thank you to
[@GuenterBorg](https://github.com/GuenterBorg) for testing BaseCraft with real files
and reporting what differs.

## License

MIT, see [LICENSE](LICENSE).

**Not affiliated with Claris.** FileMaker is a trademark of Claris International Inc. BaseCraft
contains no Claris code, binaries, artwork, themes, templates or documentation text. File-format
compatibility comes from reverse engineering done for interoperability.
