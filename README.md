<p align="center">
  <img src="assets/icon/basecraft-256.png" width="128" height="128" alt="BaseCraft icon: a stack of record cards on a purple tile">
</p>

<h1 align="center">BaseCraft</h1>

<p align="center">
  <b>Databases you design, browse and script; an open-source desktop database built from scratch in pure Rust.</b>
</p>

<p align="center">
  Tables, relationships, layouts, calculations, scripts, find and sort, in a familiar
  workflow with Browse, Find, Layout and Preview modes. It opens and saves FileMaker
  <code>.fmp12</code> files, runs natively on Windows, macOS and Linux, and in the browser
  through WebAssembly.
</p>

<p align="center">
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-7040aa?style=flat-square&logo=rust&logoColor=white">
  <img alt="Runs on Windows, macOS, Linux and the web" src="https://img.shields.io/badge/runs%20on-Windows%20%C2%B7%20macOS%20%C2%B7%20Linux%20%C2%B7%20Web-8a5cc2?style=flat-square">
  <img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-7040aa?style=flat-square">
  <img alt="Agent-drivable over MCP and CLI" src="https://img.shields.io/badge/agents-MCP%20%C2%B7%20CLI-8a5cc2?style=flat-square">
  <br>
  <a href="https://github.com/ripleyXLR8/basecraft/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/ripleyXLR8/basecraft/actions/workflows/ci.yml/badge.svg"></a>
  <a href="#progress-to-10"><img alt="Progress to 1.0" src="https://img.shields.io/badge/progress%20to%201.0-87%25-orange?style=flat-square"></a>
</p>

<p align="center">
  <a href="https://ripleyxlr8.github.io/basecraft/"><b>Try BaseCraft in your browser</b></a> ·
  <a href="PROGRESS.md">Progress</a> ·
  <a href="docs/FORMAT.md">The .fmp12 format</a> ·
  <a href="#command-line-for-scripts-and-ai-agents">CLI and MCP</a>
</p>

<p align="center">
  <a href="#status">Status</a> ·
  <a href="#progress-to-10">Progress to 1.0</a> ·
  <a href="#clean-room-rework">Clean room</a> ·
  <a href="#command-line-for-scripts-and-ai-agents">Command line</a> ·
  <a href="#web-version">Web version</a> ·
  <a href="#install">Install</a> ·
  <a href="#try-it">Try it</a> ·
  <a href="#testing">Testing</a>
</p>

> 🇫🇷 *BaseCraft est une recréation libre, en Rust, de FileMaker Pro 26 :
> lecture et écriture des fichiers `.fmp12`, moteur de calcul, scripts,
> layouts et interface. Avancement détaillé dans [PROGRESS.md](PROGRESS.md).*

> **Not affiliated with Claris.** FileMaker is a trademark of Claris
> International Inc. BaseCraft contains no Claris code, binaries, artwork,
> themes, templates or documentation text. File-format compatibility comes
> from reverse engineering done for interoperability.

## Status

Early development. See **[PROGRESS.md](PROGRESS.md)** for the live feature matrix.

| Area | State |
|------|-------|
| `.fmp12` reading: sectors, byte code, text, tables, fields, records | ✅ |
| `.fmp12` reading: field options, relationships, scripts, value lists, layouts, calculations | ✅ (verified against FileMaker's XML) |
| Calculation engine (`crates/calc`): 220 full + 16 partial of 236 functions ([COVERAGE.md](docs/COVERAGE.md)); 1,934 of 1,987 oracle expressions match FileMaker Pro 26 | 🚧 |
| Data engine (`crates/engine`): records, find, sort, calculated fields | 🚧 |
| GUI (egui): Browse, Find, Layout and Preview modes; 65 of 86 user capabilities usable from the UI ([USABILITY.md](docs/USABILITY.md)) | 🚧 |
| `.fmp12` writing: new files, schema, layouts, scripts and records, saved in place page by page; FileMaker Pro opens the files written | 🚧 |
| Look of the windows next to FileMaker Pro 26 ([VISUAL.md](docs/VISUAL.md)) | Visually verified: 92 of 110 windows |

## Progress to 1.0

**Estimated overall progress: ~87 %** (▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓░░░) · revised 2026-12-16

This is a weighted estimate over the milestones that make up version 1.0 (a
faithful single-user FileMaker Pro). Server hosting (M9) is excluded. The
earlier figure (~96 %) counted features as done once they worked; this one is
anchored on the measured coverage below and leaves room for what has never
been compared with FileMaker Pro (look of layouts, print output, data engine
edge cases). Details live in [PROGRESS.md](PROGRESS.md).

| Milestone | Weight | Done | Basis |
|-----------|-------:|-----:|-------|
| M0 Bootstrap | 2 | 100 % | |
| M1 Read `.fmp12` | 15 | 95 % | schema, scripts, layouts checked against FileMaker's XML on 66 templates |
| M2 Calculation engine | 12 | 92 % | 220 full + 16 partial of 236 functions; 1,934 of 1,987 oracle rows |
| M3 Data engine | 12 | 88 % | find/sort/summaries spec-backed; validation, lookups, relookup and import walked through the UI (QA round 2) |
| M4 GUI (browse/find/views) | 15 | 84 % | 92 of 110 windows visually verified against FileMaker Pro; 65 of 86 capabilities usable from the UI |
| M5 Script engine | 12 | 88 % | 162 full + 15 partial of 222 steps (45 more give FileMaker's own desktop error); 135 + 3 of 138 `Get` flags; 22 of 26 triggers (the 4 others are FileMaker Go events) |
| M6 Layout mode | 10 | 85 % | 15 + 4 of 19 object types, 5 + 2 of 7 control styles; groups, guides, format painter, tab order, themes |
| M7 Write `.fmp12` | 10 | 85 % | FileMaker Pro opens the files written; saves write the open file in place, page by page, as FileMaker does (STO-05 v1.1, the default; `in_place_saves=false` in the settings file or CLI `--whole-file` writes a whole new file instead) |
| M8 Import/export, print, security… | 12 | 74 % | printing hands a PDF to the OS (no direct printer output); import cannot create a new table; 63 of 300 error codes raised |

The clean-room rework (below) is a second, separate measure: how much of the
code is re-derived from black-box specifications. 129 of 132 milestones are
specified, and 128 are already integrated (fully or in part) into the engine.

## Clean-room rework

BaseCraft is being re-derived, milestone by milestone, from specifications
written only from black-box observation of FileMaker Pro. A separate analyst
writes each spec. It is reviewed, then implemented by a fresh agent that sees
only the spec, and finally integrated into the engine. Details and rules:
[docs/CLEANROOM.md](docs/CLEANROOM.md).

**Specified: 128 of 132 milestones** (▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓░) · started 2026-11-28

**Usable: 65 of 86 capabilities** through the UI, checked by a from-scratch user
journey test: [docs/USABILITY.md](docs/USABILITY.md)

| Milestone | Spec | Clean crate | Integrated |
|-----------|------|-------------|:----------:|
| CAL-15 Date and time | ✅ v1.3 | ✅ `cal15`: 1143 vectors | ✅ |
| LOC-01 File locale | ✅ v1.3 | ✅ `locale`: all vectors | 🟡 partial: file locale for conversions and `Evaluate`; typed formulas read with the active locale from the file's Data entry choice (system locale fixed at fr-FR, no File Options dialog) |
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
| SCH-03 Field options | ✅ v1.3 | ✅ `fmstore`: 237 checks; O39–O43 kittests | 🟡 reading; option words, side keys and auto-enter lists written by `set_options` (bits outside SCH-03 kept in `fmp12`); v1.3 *Calcul* dialog: context (`05` key `04`), table menu, *Pas de calcul si…* (W5 `0020`), storage options, syntax errors with the faulty part selected |
| REC-03b Index upkeep | ✅ v1.0 | ✅ `fmstore`: 15 checks | ✅ record saves |
| CAL-42a Stored formulas: structure | ✅ v1.0 | ✅ `fmformula` | 🟡 `fmp12::calc` reads every stored formula and checks and writes `05`; `06` and forms outside the spec on the earlier codec |
| CAL-42b Stored formulas: codes | ✅ v1.0 | ✅ `fmformula`: 230 functions, 138 Get | 🟡 through CAL-42a; codes outside §4 on the earlier codec |
| SCH-04 Occurrences and relationships | ✅ v1.7 | ✅ `fmstore`: 44 checks | 🟡 `fmp12` reading; the graph's boxes, display states and drawing order (v1.4 §2.7, G01–G06) read and written by Manage Database; v1.5 §2.8: « Sélectionner la table » on a double-clicked box gives an occurrence another base table (name made unique, « T2 2 »; V20–V22); v1.6: « Modifier le lien » lists a match field the new table lacks as « <inconnu> » and opens normally (V23); v1.7 §2.9: the field-use tree `03/11/01/0E` is never patched: an edit that can change dependencies (field created, deleted or redefined, relationship added, edited or deleted, base table changed) drops the affected tables' nodes for FileMaker to rebuild (U02–U04), and BaseCraft computes dependencies from the formulas, so a file without the tree opens and recalculates (U05, U06) |
| CAL-10a Text functions (core) | ✅ v1.0 | ✅ `cal01`: 892 rows | ✅ `calc` |
| CAL-10b Values, words, filters | ✅ v1.0 | ✅ `cal01`: 550 rows | ✅ `calc` |
| CAL-12 Number functions | ✅ v1.0 | ✅ `cal01`: 314 rows | 🟡 `calc` (not Pi, SetPrecision) |
| CAL-17 Logical functions | ✅ v1.0 | ✅ `cal01`: 303 rows | 🟡 If/Case/Choose, While, Evaluate, IsValid… on cal01 |
| REC-03c Full weight table | ✅ v1.0 | ✅ `fmcollate` | ✅ `calc`, `engine`, `fmp12` |
| FND-01 Find requests | ✅ v1.1 | ✅ `fmfind`: 186 vectors | ✅ `engine` |
| FND-04 Record sort | ✅ v1.0 | ✅ `fmfind`: 73 vectors | ✅ `engine` |
| FND-03 Related finds | ✅ v1.0 | ✅ `fmfind`: 41 vectors | ✅ `engine` |
| FND-05 Found sets | ✅ v1.0 | ✅ `fmfind`: 34 vectors | ✅ `engine` |
| SCH-06 Value lists | ✅ v1.3 | ✅ `fmstore`: 35 vectors + V30–V33 | 🟡 reading, creating, `ValueListItems` through `fmstore`: all three options in byte 2, custom lists' empty lines kept (rename, change, delete kept in `fmp12`) |
| SCH-07 Custom functions | ✅ v1.0 | ✅ `fmstore` + `fmformula` + `cal01` | 🟡 `fmp12` reading |
| REC-06 Serials and UUIDs | ✅ v1.3 | ✅ `fmstore` + `cal01` | ✅ `engine` (creation, commit, duplicate, `0C` on save), app, scripts, `Get ( UUID )`; v1.3 `Length` of a text serial in a number field not yet (needs cal01's number to keep its typed text) |
| REC-02 Global fields | ✅ v1.3 | ✅ `fmstore` + `fmfind` | ✅ `t/08` read and written by `fmstore`, no record opening, unstored calculations, relationships (a typed global on field exit), finds; « Ne pas évaluer… » honoured in every context |
| REC-07 Locking and transactions | ✅ v1.5 | ✅ `fmstore` | ✅ `script` (revert on error by the v1.3 rule, editor check, locks between windows, Revert and Open options, errors at commit; records copied at Open Transaction; v1.5: the Script Workspace adds Open Transaction with its Commit Transaction) |
| SCR-01 Script storage | ✅ v1.1 | ✅ `fmstore` | 🟡 branch positions, stored sort orders, name index keys |
| SCR-02 Script execution | ✅ v1.1 (§2.6 Script Debugger) | ✅ `fmstore::runtime` | ✅ call stack, variables (`callstack`); Script Debugger: Pause on Error, Set Next Step |
| SCR-03 / SCR-05 Errors | ✅ v1.0 | ✅ `fmstore::runtime` | 🟡 `LastError`, error capture, alerts, the error state around trigger scripts (`callstack`) |
| SCR-10 Control steps | ✅ v1.0 | ✅ `fmstore` | ✅ |
| SCR-14 Records steps | ✅ v1.0 | ✅ `fmstore` | 🟡 New, Duplicate, Open, Delete, Revert; Commit's « skip validation »; Set Field By Name's names (`recordsteps`) |
| CAL-33 / CAL-36 Get functions | ✅ v1.0 | ✅ `cal01` | ✅ `calc`: result types and outside-a-script values from `cal01`, the record, window and script values from `engine` and `script` |
| CAL-16 Aggregate functions | ✅ v1.0 | ✅ `cal01` | 🟡 Sum, Count, Average, StDev…, List, Last on cal01; Min/Max calc's |
| CAL-18 JSON functions | ✅ v1.3 | ✅ `cal01` | ✅ `calc` |
| SCR-13 / SCR-15 Fields and found-set steps | ✅ v1.0 | ✅ `fmstore` | 🟡 Omit Multiple's count, stored sort orders and find requests, Modify Last Find (`foundsteps`); Replace Field Contents' serials (`fieldsteps`); where insert steps write (`editsteps`) |
| LAY-01 Layouts and parts | ✅ v1.5 | ✅ `fmstore` | 🟡 reading (catalogue order, entries, property block, theme, parts) through `fmstore`; parts, part lists, width and the layout trigger count written by `fmstore` (catalogue edits, menu set and print settings still `fmp12`) |
| SCR-11 Navigation steps | ✅ v1.1 | ✅ `fmstore` | 🟡 Go to Record's destination (`foundsteps`); Go to Layout, Portal Row, Object and Related Record rules (`navsteps`) |
| REC-04 Number and date index keys | ✅ v1.0 | ✅ `fmstore` | 🟡 record saves (fr-FR keys) |
| REC-08 Containers | ✅ v1.6 | ✅ `fmstore` | 🟡 record values (hex ids), new streams (PNG, JPEG, GIF, `DPI_`), key 04 MD5 and dedupe, renamed files, GetAsText of open storage, base folder from catalogue 38, `D8` on new entries, by-reference lines, GetContainerAttribute storage types; File › Manage › Containers (base folder, thumbnails option) |
| STO-05 Consistent writing | ✅ v1.1 | ✅ `fmstore` | ✅ in place by default (app and CLI `--in-place`); check at an unclean opening with `Recuperer.log`, damaged files refused; opt-out `in_place_saves=false` / `--whole-file`; encrypted files and the web build are written whole |
| SCR-21 / 20 / 16 Misc, menu, window steps | ✅ SCR-21 v1.2, SCR-16 v1.4 | ✅ `fmstore` | 🟡 Show/Hide, View As, zoom levels; the window a step names, Move/Resize geometry, Show Custom Dialog's input commit, new window names, Resize to Fit (`windowsteps`); v1.2: New Window's style value and options dialog, clipboard `NewWndStyles`, the four styles run (Floating on top, Dialog and Card disable their parent, Card borderless, centred and dimming), `Get ( WindowStyle )`; v1.3: clipboard `WindowArrangement` / `ScrollOperation`, Arrange All Windows (tile horizontally, vertically, cascade) and Scroll Window (Home, End, Page Up/Down) run; SCR-16 v1.4: Go to Related Record's new-window style (same options dialog, clipboard, run), the two steps' option in bytes 22–23 with flags 0002 (a new step none); SCR-21 v1.1: Show Custom Dialog's three input fields, variable targets and password option stored, edited, copied and pasted, and run; SCR-21 v1.2: Show Custom Dialog at run time (inputs stacked 1→3 under their labels and preloaded with their targets' values, button 1 rightmost and default, a « valider » button sets every target, variables and the password in clear, another sets none; the password input shows bullets and gives accessibility no text) |
| SCH-05 External data sources | ✅ v1.4 | ✅ `fmstore` | 🟡 Manage External Data Sources (list, add), Open File / Close File on a source (`resolve_paths`, hidden opens, a window without « masqué » that Close File closes, `DatabaseNames`, `WindowNames` of every file in stacking order, in scripts and calculation fields); not editing or deleting a source |
| SCR-17 File steps | ✅ v1.0 | ✅ `fmstore` | 🟡 Write and Read formats, what a read takes (`datasteps`) |
| APP-02 File options | ✅ v1.1 | ✅ `fmstore` | ✅ key `02 18` read and written through `fmstore` (File Options dialog, the 32-byte form), the named open layout, hidden toolbars, default fields, file triggers |
| FND-06 Summary fields | ✅ v1.1 | ✅ `fmfind` + `fmstore` | 🟡 `engine` |
| CAL-20 Design functions | ✅ v1.0 | ✅ `cal01` | 🟡 `calc` (partial: name and ID lists, value list items, field functions; not LayoutObjectNames, RelationInfo) |
| CAL-11 Text formatting | ✅ v1.1 | ✅ `cal01` | ✅ `calc` |
| CAL-13 / 14 Trigonometry and finance | ✅ v1.1 | ✅ `cal01` | ✅ `calc` |
| CAL-19 Containers and encodings | ✅ v1.3 | ✅ `cal01` | 🟡 `calc` (encodings, digests and ReadQRCode) |
| CAL-21 Miscellaneous functions | ✅ v1.1 | ✅ `cal01` | 🟡 `calc` (path conversion) |
| CAL-41a ExecuteSQL (part 1) | ✅ v1.1 | ✅ `cal01` | ✅ `calc` |
| LAY-03 Field data formats | ✅ v1.2 | ✅ `cal01` + `fmstore` | ✅ yes: key 13 read and written by `fmstore`, every format shown by `cal01::display` (dates of non-French files kept) |
| LAY-05 Conditional formatting and hiding | ✅ v1.1 | ✅ `fmstore` + `cal01` | 🟡 `print` / `app`: effects, last-wins stack and value conditions on the stored operand; fill kept under mask bit 4 |
| LAY-06 / 09 Anchoring, tab order, merge fields | ✅ v1.0 (LAY-09 v1.5) | ✅ `fmstore` + `cal01` | 🟡 `fmp12` / `engine` / `print`: anchor bits, merge field references, numbered symbols, Insert › Page Number Symbol with nothing selected (a new `{{1015}}` text object), Tab skips hidden fields, the placeholder bit (7.1 = 8: merged and symbols replaced only with it; `<TextObj flags>` on copy and paste); no window-size moves yet |
| IO-03 XML export and import | ✅ v1.2 | ✅ `fmstore` | 🟡 partial: `engine` FMPXMLRESULT export; XML import (app, Import Records step, CLI) reads FMPXMLRESULT with `fmstore::xmlimport` (717/718) |
| IO-04 Import between FileMaker files | ✅ v1.0 | ✅ `fmstore` | 🟡 partial: `script` Import Records option bits and map codes |
| PRN-01 Pagination and preview | ✅ v1.9 | ✅ `fmstore` | ✅ `print` (preview and PDF pages through `fmstore::paginate`: fit rule, footers, summaries, page breaks, hide when printing, slide left; A4 PDF; Print dialog: found set, current record or blank record, first page number) |
| LAY-07 Views and preview mode | ✅ v1.0 | ✅ `fmstore` | 🟡 partial: stored views through `fmstore::layouts::Views`, View As cycling, preview pages in scripts (not `Get ( PageNumber )` after leaving Preview) |
| IO-02 Excel export and import | ✅ v1.3 | ✅ `fmstore` | 🟡 partial: `engine` .xlsx export and import (not the sheet/title/author options or layout columns) |
| CAL-32 Layout and window Get functions | ✅ v1.0 | ✅ `fmstore`, `cal01` | 🟡 partial: `script` window geometry, content size and window states through `cal01` (not WindowStyle, WindowDesktop*, WindowUUID, menu set, printer) |
| SCH-08 Custom menus | ✅ v1.5 | ✅ `fmstore` | 🟡 a custom set's menu bar in Browse, Find and Preview modes (menus filtered by *Inclure dans le mode*), the file default set (new files have it), `Get ( CustomMenuSetName )`, Install Menu Set (runs, clipboard XML, stored record), the standard command ids of the *Edition* / *Affichage* copies (items run by id), Manage Custom Menus' menus tab (*Créer…* empty or from *Edition* / *Affichage*, *Modifier…*: name, title, modes), set names in Layout Setup and Manage Layouts; not the menu sets tab nor the item editor |
| STO-07 Save a Copy As | ✅ v1.1 | ✅ `fmstore` | 🟡 partial: the app's File › Save a Copy As (each type), the script step and `basecraft-cli save-copy` write `fmstore::copies::save_copy`'s copy, compacted copy, clone and self-contained copy (external container data stays outside) |
| CHT-01 Charts | ✅ v1.0 | ✅ `fmstore` | ✅ yes: Chart tool and Chart Setup through `fmstore::charts` (default block, type, source, titles, series, legend, grid, pie options, related table and sort); Browse, Preview and PDF from `series_related` |
| CHT-02 Chart settings block | ✅ v1.3 | ✅ `fmstore` | ✅ yes: with CHT-01; text styles, colours and number formats kept, not edited |
| LAY-04 Styles and themes | ✅ v1.2 | ✅ `fmstore` | ✅ yes: BaseCraft's theme on new layouts, Save as New Style through `save_style_to_theme`; Layout, Browse and Preview draw our themes' styles from `fmstore::themes` (FileMaker's own themes in existing files still through `fmp12::theme`; no states in our theme grammar). v1.2: objects' override blocks by part and state (field 5.1, clipboard `LocalCSS` both ways), hover / pressed / focus / placeholder overrides drawn in Browse mode, the Inspector's style and theme menus (Restaurer modif. dans Style, a theme style applied, Enreg. sous nv thème…, Renommer thème…) |
| IO-07 Save a Copy as XML | ✅ v1.2 | ✅ `fmstore` | 🟡 partial: the app's Tools › Save a Copy as XML…, the script step (code 3), `basecraft-cli save-xml` and MCP `save_xml` write `fmstore::xmlcopy::save_as_xml`'s document, calculation texts from BaseCraft's formula decompiler (no options dialog in the app; the CLI's headless step writes it too) |
| FND-02 Finds on numbers, dates and times | ✅ v1.0 | ✅ `fmfind` | ✅ yes: `engine`, the find steps and the app's Find mode use `FindError::code()`: 400 (criterion refused) keeps the found set, 401 (nothing found) |
| CAL-34 Field and object Get functions | ✅ v1.0 | ✅ `fmstore`, `cal01` | 🟡 partial: `script` active field, object, portal row, selection and record through `cal01` (fields a script entered) |
| PRN-02 PDF output | ✅ v1.5 | ✅ `fmstore` | ✅ yes: File › Print, Save Records as PDF, `print-pdf` and MCP `print_pdf` draw `fmstore::pdf` shapes (paths, styled runs, images, icons) and write them with `fmstore::pdf`; the old writer is deleted. Charts are vector shapes, not `ChartImage`. Fonts: installed TrueType faces, else egui's bundled Ubuntu Light / Hack (always on the web) ; « Numéroter les pages à partir de » N prints page position + N − 1 on every page (F23: Print dialog, and the stored N of the Save Records as PDF and Print steps); the steps' stored page numbering and page range (v1.5, F25–F29: step 144's parts `0001`, `0004`–`0006`, Print's value `88` block `Comm`, printer blocks kept as read, never made up) pasted, copied and used by a script run; the Save Records as PDF step's source and appearance (found set, current record, blank record as formatted / boxes / underlines / placeholder) stored, pasted, copied and used by a script run (F24) |
| SCR-23 PDF script steps | ✅ v1.0 | ✅ `fmstore` | ✅ yes: script steps 243–247 build the PDF with `fmstore::pdfsteps::PdfDoc`; not a PDF gives 830 |
| STO-06 Verify and Recover | ✅ v1.0 | ✅ `fmstore` | 🟡 partial: the app's File › Recover… (desktop), `basecraft-cli check` / `recover` and MCP `check_file` / `recover_file` run `fmstore::recover`, write `Recuperer.log` and never touch the source (French alerts only; the check at an unclean opening is STO-05's) |
| APP-04 Undo and Redo | ✅ v1.2 | ✅ `fmstore` | ✅ yes: Edit › Undo / Redo labels from `fmstore::undo`; Browse typing, cut and paste per field being edited (egui's TextEdit undo bypassed, emptied on leaving the field); Layout mode Nouveau / Déplacer / Supprimer and the named §2.3.1 steps (Redimensionner, Aligner, Associer, Réorganiser, Verrouiller, Formatage for every property change), kept over Browse; step 45 on the same history |
| APP-06 Manage Value Lists dialogs | ✅ v1.0 | — (UI) | ✅ yes: File › Manage › Value Lists… creates, edits, duplicates and deletes lists (custom values or fields), written on OK; another file's list and language re-sort greyed |
| APP-07 Portal setup and portals in Browse mode | ✅ v1.0 | — (UI) | 🟡 partial: « Table externe » (occurrence, sort, filter, rows 1–1000) written through the layout writer; row selection and Ctrl+E deletion of the related record; creation row; deletion / scroll bar / row-state options greyed (storage unknown) |
| APP-08 Manage Layouts and Part Setup | ✅ v1.0 | — (UI) | ✅ yes: File › Manage › Layouts… (Ctrl+Alt+T): layouts, folders and separators in order, duplicate after, delete, new folder / separator / layout after the selection, menu check box, search, ▲ ▼ and drag, Open in a new window; Layouts › Part Setup…: create, change kind, reorder, delete parts, sub-summary above / below; part options greyed |
| APP-09 Button, tab control and slide control setup | ✅ v1.0 | — (UI) | 🟡 partial: button popover (styles, label, icon, Aucune action / Action unique / Exécuter script with « Définir le script »), tab control dialog (calculated names, create / rename / delete, front tab, justification, width), slide control panel count in the Inspector; Format › Button / Tab Control / Slide Control Setup; one-step editor without parameters, script parameter not written, tab settings applied but not stored |
| APP-10 Context menus | ✅ v1.1 | — (UI) | 🟡 partial: right-click menus on fields (Browse, Find), the record's and the request's empty area, Layout mode's field and text objects, part labels (*Elément…* edits that part) and background, each item the menu bar's command, shortcuts only on the size items, *Coller* following the clipboard, a right-click on another field entering it; text formatting, colours, sort by value list, quick chart, find from a field, Copy Record/Request and Send Mail greyed |
| LAY-08 Rendering in Browse mode | ✅ v1.1 | ✅ `fmstore` | 🟡 partial: Browse mode draws fields, text, rectangles, lines, ovals, pictures and portals from `fmstore::render`'s display list; a field's editor sits on its text box. Tab controls, popovers, slide controls, web viewers, charts, buttons and styled text keep the app's own painting |
| IO-06 Folder import | ✅ v1.0 | ✅ `fmstore` | ✅ File › Import Records › Folder…, the Import Records step and `basecraft-cli import <folder>` list the folder with `fmstore::folderimport` |
| LAY-11 Labels and envelopes | ✅ v1.3 | ✅ `fmstore` | ✅ yes: Layouts › New Layout/Report › Labels (J8159 or Other) and Envelopes; Layout Setup › Printing written through `set_print_setup` |
| LAY-12 New Layout/Report and the Report assistant | ✅ v1.0 | ✅ `fmstore` | ✅ yes: the dialog's « Modèle n°N », device type rows (Continue greyed until a printer type is picked), Width / Height; the 8-screen Report assistant and its *Rubrique* picker; the report layout (header labels and date, one leading sub-summary per category, body, List view) and its 3-step script with a stored sort; sub-summary bands before each group in List view and Preview when sorted by the break field. 🔸 not built: subtotal / grand total parts, footer and other header items, run automatically, the printer report |
| APP-01 Standard windows and menus | ✅ v1.1 | — (UI) | 🟡 `app`: menu bar of each mode from one table (labels, order, separators, shortcuts, greyed not removed), checked against annexes A–D v1.1 (File › Manage, File › Récent); toolbar and layout bar per mode; items BaseCraft cannot do yet are greyed (`crates/app/tests/app01/known.tsv`) |
| LOC-02 Languages | ✅ v1.0 | ✅ `fmlocale`, `fmstore` | 🟡 partial: new fields take the file locale's index language (application language not fed to `fmlocale`) |
| LAY-10 Button icons | ✅ v1.1 | ✅ `fmstore` | ✅ yes: icon library and field 16 written through `fmstore`, segment edges, icons drawn from `svg_icon_paths`; `PLACEHOLDER_SVG` and the user's SVGs only |
| APP-03 Preferences | ✅ v1.1 | — | 🟡 app only: the five tabs' settings and defaults in BaseCraft's settings file; recent files list, default fields of new files, automatic layout saves, startup file applied |
| APP-05 Manage Database dialog | ✅ v1.1 | — (UI) | 🟡 `app`: File › Manage › Database… (Ctrl+Shift+D, Layout mode's Manage button): Tables, Fields (8 types, Ctrl+letter, Options… for auto-enter, validation, storage, calculation, summary), occurrences and relationships as a list, « Modifier le lien » (several pairs, create / delete / sort options per side); a working copy committed on OK through `reload_schema`; APP-05's messages; no Copy/Paste, Import, Print, graph |
| CAL-37 Device and hardware Get functions | ✅ v1.0 | ✅ `cal01` | ✅ `script` screen, modifier keys and NIC addresses through `cal01`; UUIDNumber from `cal01` |
| LOC-03 Spelling | ✅ v1.1 | ✅ `fmstore` | ✅ yes: Edit › Spelling (Check Selection / Record / All, Select Dictionaries, Edit User Dictionary with Import / Export), File › File Options › Spelling, underline while typing. No dictionary is shipped: pick a word list (one word per line) in Select Dictionaries; the user dictionary is `User.upr` in BaseCraft's settings folder |
| CAL-23 Japanese functions | ✅ v1.1 | ✅ `cal01` | ✅ all 12 on `cal01` through `calc`, no wrappers left (v1.1: J16–J19) |
| SCR-18 Account script steps (envelope) | ✅ v1.0 | ✅ `fmstore` | — |
| FND-07 Quick Find | ✅ v1.1 | ✅ `fmfind`, `fmstore` | ✅ yes: the Browse toolbar box (shown only when the layout has Quick Find on) and step 150 run `fmfind::quick_find` over the layout's included fields (related ones too); 400/401 keep the found set, 401 shows the no-records alert; Layout Setup « Activer la recherche rapide » (F1) and « Réinitialiser la recherche rapide »; Inspector › Data › Behavior « Inclure la rubrique dans la recherche rapide » (8.1 bit 8000 and object flag 00400000), undone as Formatage |
| CAL-22 Mobile functions (desktop) | ✅ v1.0 | ✅ `cal01` | ✅ `calc`: the five Mobile functions are `cal01`'s |
| FND-08 Saved and recent finds | ✅ v1.1 | ✅ `fmstore` | 🟡 partial: finds performed in the app and by Perform Find are recorded in the file (`02/5d/10`) with `fmstore::savedfinds`; Records › Saved Finds lists saved finds and the 10 newest recent finds by label, runs them (a saved find moves to the top), clears the recent list for the session; Save Current Find… proposes the label as name; Edit Saved Finds… (menu and step 149) lists, orders, deletes and edits (Edit… reopens the save dialog on that find); Advanced… opens Find Requests (Action / Criteria list, New/Edit/Duplicate/Delete) and Edit Find Request (Action, Field / Criteria list, occurrence and fields, Repetition, Criteria, Insert Operator, Add/Change/Remove), the edits saved into the find (v1.1); the Quick Find magnifier opens the in-memory Quick Find history (Recent Finds, newest first, Clear Recent Searches), apart from the recent finds. Gaps: the manager's New… and Duplicate greyed; the omit action's label, the history's length and lifetime not specified; recent finds reach the disk with the next File › Save |
| ADD-01 Add-ons | ✅ v1.0 | ✅ `fmstore` | ✅ yes: Tools › Create Add-on… and step 96 into BaseCraft's `Extensions` folder (or one you pick); Tools › Add-ons… installs and uninstalls |
| ADD-02 Theme packages | ✅ v1.0 | ✅ `fmstore` | ✅ yes: Change Theme… with Import Themes… (personal themes only; Cancel undoes, OK applies) |
| ADD-03 Starter templates | ✅ v1.0 | — | ✅ yes: Launch Center › Create › BaseCraft's own Contacts and Tasks templates |
| NET-06 fmp:// URLs (local) | ✅ v1.0 | ✅ `fmstore` | — |
| NET-05 Web Viewer (local content) | ✅ v1.0 | ✅ `fmstore` | — |
| NET-03 Insert from URL | ✅ v1.1 | ✅ `fmstore` | 🟡 step 160 through `fmstore::urlfetch`: URL encoding (1630 for a space when off), FileMaker's default headers, the cURL options NET-03 tried (`--form`, `--fail`, `--data-raw` new), storage by target (charset, binary by type then content: 507 / 17, container names), NET-03's error codes (401 1627, `--show-error` 1631 with the body, `--fail` 1631, timeout 1629, schemes 5 / 1630 / 1631), `file:` URLs. Gaps: header names lower case in `-D` / `-I` text; with encoding off `"<>\^`{}` go encoded |
| CAL-38 Network and server Get functions | ✅ v1.0 | ✅ `cal01` | ✅ `calc`: local-file values from `cal01`, SystemIPAddress from the machine's list filtered by `cal01` |
| IO-08 FileMaker clipboard formats | ✅ v1.0 | ✅ `fmstore` | 🟡 partial (no Manage Database or Manage Value Lists dialog yet): Copy / Paste in Manage Custom Functions, the Script Workspace and Layout mode go through `fmstore::clipboard`; on Windows BaseCraft ↔ FileMaker copy/paste works through the registered `Mac-XM??` formats (see [Clipboard](#clipboard)) |
| PLG-01 Plug-in envelope | ✅ v1.0 | ✅ `fmstore` | — |
| PLG-02 Plug-in installation | ✅ v1.1 | ✅ `fmstore`, `cal01` | — |
| SEC-01 Accounts and authentication | ✅ v1.7 | ✅ `fmstore`: 7 password vectors, 7 `0A` vectors, RFC HMAC/PBKDF2 vectors, I01–I06 (tag `04`, verifier tail), L12–L26 and a write round trip | ✅ accounts read, checked and written through `fmstore::accounts` (verifier with or without its tail, tag `04`, the guest's own verifier, numbers never reused, `0A` in local time); login dialog with the guest button, 4 attempts (wrong old passwords in the change dialog count), forced-change dialog, expiry by calendar days; Re-Login to an inactive account gives 210; account steps give 6 on a read-only file, as their last check; Change Password's dialog pre-filled with the step's passwords, the fields at OK count (Cancel 1); a differing confirmation shows the mismatch alert and keeps the dialog, a wrong old password (212) or new = old (209) closes it with no alert; *Qualité* by a rule with the spec's properties (exact formula unknown). The old account writer is deleted. Refused, not guessed: 128 accounts or more, files without a seed (`02/05` ≤ 10); v1.7: File Options › *Connexion via* can be unticked (the file loses its stored account name, key `10` of `17/01/01`), and the next opening shows « Ouvrir "<file>" » with the operating system's user name and the credential manager box off and inert (no password is stored); File › *Modifier mot de passe…* is the step's dialog for the current account |
| SEC-02 Privilege sets | ✅ v1.2 | ✅ `fmstore`, `fmp12` (S20–S22 round trips) | 🟡 Manage Security: *Enregistrements* drop-down and *Privilèges personnalisés d'accès aux enregistrements* (per table and [Toute nouvelle table]: *Affichage*, *Edition*, *Création*, *Suppression*, *Accès aux rubriques*; « limité… » opens *Calcul* with the Boolean notes (the calculation stored with the set) or the per-field list modifiable / lecture seule / accès refusé), applied in Browse (view, edit, create, delete, read-only and no-access fields); *Modifier le privilège étendu* (`17/03/05/<id>` from 12); new sets get `fmreauthenticate10`; the S23 alert for a full access account without password. Record rights keep the existing bit order (create 7–6, view 5–4, edit 3–2, delete 1–0; agrees with §2.7's `55`, `10`, `1001`) and the existing stored limited calculations (written, read, evaluated, in the digest); field access `aucune` (only presumed `00`) is refused with a message |
| SEC-03 Encryption at rest | ✅ v1.0 | ✅ `fmstore::ear`: E01–E03 vectors, the repo's three encrypted fixtures, damaged page, re-encryption and full-page round trips | ✅ every encrypted file opened, checked and saved through `fmstore::ear` (verifier, keys, HMAC-SHA256 checks, AES-256-CBC pages, 4 044-byte relayout); the old `fmp12::ear` is deleted. Saves keep the salt and draw new IVs |
| SEC-04 Secure container storage | ✅ v1.0 | ✅ `fmstore::containers`: U01, U03, U05 vectors, the repo's secure fixtures (plain and at rest), insert / share / read / release round trip | ✅ secure files found at their SEC-04 path from key `04`, encrypted and decrypted through `fmstore::containers`; the old MD5 folder scan (`secure_files`) and fmp12's AES code are deleted |
| SEC-06 File access protection (envelope) | ✅ v1.0 | ✅ `fmstore` | — |
| REC-05 On-disk indexes | ✅ v1.2 | ✅ `fmstore` | ✅ yes: every save of the app, CLI and MCP rebuilds the indexes of edited tables with `fmstore::index::rebuild_indexes` (REC-05 §2.4 full rebuild; dropped with W4 cleared when a value has no key; multi-line texts keyed once per line by fmstore) |
| SCR-04 Layout and object triggers | ✅ v1.1 | ✅ `fmstore` | 🟡 read and written by `fmstore`; modes checked for object triggers, OnLayoutExit before leaving (cancellable); the firing itself is still the app's and the script engine's |
| CAL-41b ExecuteSQL (part 2) | ✅ v1.2 | ✅ `cal01` | ✅ `calc` |
| IO-01 Text import and export | ✅ v1.1 | ✅ `fmstore` | 🟡 partial: `engine` tab, CSV and merge export and import (not character sets or step options) |
| SCR-12 / 19 Editing and spelling steps | ✅ v1.1 | ✅ `fmstore` | 🟡 Set Selection's range, Cut, Copy, Clear and Paste on the selection (`editsteps`), Undo/Redo's action |
| CAL-40 Custom function evaluation | ✅ v1.0 | ✅ `cal01` | ✅ custom functions on cal01's evaluator through `calc`; parse cache |
| CAL-30 Session and account Get functions | ✅ v1.1 | ✅ `cal01`: G01–G07, G10–G12, G14, G15, G19, G20 | ✅ `engine`, `script`, `calc` through `cal01`'s rules: the name as typed, `[Guest]`, account types, English standard set names, sorted keywords, [Full Access] inside full-access scripts but not their sub-scripts, days left by 24-hour periods (-1 without expiry), empty session id and group, PersistentID from the machine's SMBIOS UUID; 212 for the guest by name |
| CAL-31 / 35 / 39 Get functions | ✅ v1.2 | ✅ `cal01` | 🟡 partial: `calc` through `cal01` with the machine's values (clock, folders, system, free disk space, cache file numbered per file opening); FileLocaleElements is cal01's; FileName/Path/Size only in scripts and the Data Viewer |
| LAY-02 Layout objects | ✅ v1.19 | ✅ `fmstore` | 🟡 v1.19: *Défini par calcul* in Browse mode, its calculation stored at `05/<id>/92`, copied and pasted as `<CanEntryCalc>` after `</FieldObj>`, set in the Inspector through Specify Calculation and evaluated when the field is entered (X47; 🔸 Find mode's, the `0D` display-cache copy not written); v1.17: drop-down lists, pop-up menus, checkbox and radio button sets set to *Sélectionnable uniquement* or *Visualisable uniquement* never change the field (selectable only: entered by a click, the drop-down still opens its list), a field's value list in the clipboard XML (`ValueList`, `DDRInfo` › `ValueList`); v1.15: a field object's clipboard form (`Bounds`, `FieldObj` with its seven attributes, `Name`, `Styles`, `PlaceholderText`, `DDRInfo`), the placeholder bits corrected (`0x20000` = has one, `0x10000` = not in Find mode), the scroll bar's style 68 on edit boxes only, Tab / Return typing a tab / a new line when their option is off, the magnifier beside the Find-mode placeholder; v1.14: a script button's « current script » option (16.3.2, `<CurrentScript>`, copied and pasted, applied while a script is paused), grouped text buttons; reading (object block, stacking order, records, texts and styled texts, names, calculations, tab order) through `fmstore`; adding, moving, resizing and deleting objects, texts, names, the field index, `0A`, `08` and the tab order written by `fmstore` (a new object's record is built on a prototype by `fmp12`, 🔸 its other fields; paragraph runs still `fmp12`) |
| IO-05 ODBC import | ✅ v1.2 | ✅ `fmstore` | 🟡 File › Import Records › ODBC Data Source… (data source list, account, SQL query builder, mapping without preview), the Import Records step (802 / 1408, credentials as literals) and `basecraft-cli import --odbc-dsn`; values converted by column type (`engine::odbc`). The step's stored form and its clipboard XML are `fmstore::odbcimport`: Copy and Paste in the Script Workspace carry it, a pasted step is stored like one set up in the dialogs. Its line names the table, method and character set, and its query is cut to the pane's width, the line wrapping part by part |

The specs found 3 bugs in the old date code, and integration found cases the
specs had missed. These were sent back to the analyst, without the expected
results, and observed again. Next: schema and records (SCH, REC).

## Clipboard

Copy and Paste of custom functions (Manage Custom Functions, Ctrl+C / Ctrl+V on
the list), scripts and steps (Script Workspace) and layout objects (Layout mode)
use FileMaker's clipboard formats (`Mac-XMFN`, `Mac-XMSC`, `Mac-XMSS`, `Mac-XML2`:
a length and an `fmxmlsnippet` XML document). A name already taken gets « 2 »;
pasted formulas are read with the active locale, and one that does not parse is
kept as a comment `/*…*/`. Fields, tables and value lists have the same Copy and
Paste underneath, but BaseCraft has no Manage Database or Manage Value Lists
dialog yet.

On the system clipboard:
* BaseCraft ↔ FileMaker (Windows): works both ways. Copy writes FileMaker's
  registered format (`Mac-XM??`) and the snippet's XML as text; Paste (Ctrl+V,
  or Edit › Paste in Layout mode) reads FileMaker's formats first. FileMaker's
  Copy puts no text on the clipboard, so there BaseCraft pastes on the release
  of Ctrl+V: release V before Ctrl.
* BaseCraft to BaseCraft: works (an internal clipboard also keeps the format;
  layout objects keep every kind of object).
* BaseCraft to a text editor: Copy also puts the snippet's XML on the clipboard as text.
* Text to BaseCraft: a `<fmxmlsnippet …>` copied as text (from an editor, or a tool
  that converts FileMaker's formats to text) is pasted with Ctrl+V.
* Linux, macOS and the web build: text only (no exchange with FileMaker).

## ODBC import

File › Import Records › ODBC Data Source… reads the rows of an SQL query from a
data source name (DSN) of the system's ODBC driver manager, as FileMaker does
(IO-05): the data source list (name and driver), the account, then the SQL query
builder (SELECT, WHERE and ORDER BY tabs, or the query typed), then the field
mapping, where the source fields are the result's column labels. Numbers take the
file's decimal separator, typed dates, times and timestamps become the file's,
text going into a date, time or timestamp field is read as typed entry (kept as
text when it cannot be), NULL is empty. The Import Records step with an ODBC
source runs without its dialog: 802 when the data source cannot be opened, 1408
when the driver rejects the query; a query with no row leaves an empty found set.
The step keeps the user name and password as calculation text, so in clear, as
FileMaker does; copied, it puts FileMaker's step XML on the clipboard, and that
XML pasted back is stored as FileMaker stores it. Windows builds always
have it (odbc32 ships with Windows). Linux and macOS builds leave it out by
default, so they keep running without the driver manager; to have it, install
unixODBC and build with the `odbc` feature:

```sh
sudo apt install unixodbc-dev               # Debian, Ubuntu (to run only: libodbc2)
brew install unixodbc                       # macOS
cargo build --release -p basecraft --features odbc
```

## Known limitations

- **Encrypted files** (encryption at rest) open with their encryption password (the
  app asks for it; `basecraft-cli` reads `BASECRAFT_ENCRYPTION_PASSWORD` or, with
  `--encryption-password`, stdin) and are saved encrypted again with the same
  password; File › Save a Copy Without Encryption writes a decrypted copy. Encrypting
  a plain file from the app, and AES-128 files (which FileMaker's tools do not make),
  are not supported (FORMAT.md §17).
- **Accounts and privilege sets** are read, enforced and written (File › Manage ›
  Security, `accounts`/`privileges` commands); external-server and OAuth accounts
  are listed but cannot log in, and "Run script with full access privileges" is
  not honoured yet. Opening a protected file always needs its account name and
  password: BaseCraft has no way around them.

## Web viewers

On Windows, macOS and Linux, web viewers show their page in Browse mode, with
Set Web Viewer, Perform JavaScript in Web Viewer and the `FileMaker.PerformScript`
bridge (when the web viewer allows JavaScript to perform scripts). Windows uses
the Microsoft Edge WebView2 runtime, already present on Windows 10 and 11. In
the web version a web viewer is a sandboxed iframe (the bridge and Perform
JavaScript work for `data:text/html` pages only, browsers keep other sites out
of reach).

Linux needs WebKitGTK 4.1, to build and to run (the .deb asks for it; the
AppImage and the tar.gz do not bring it):

```sh
sudo apt install libwebkit2gtk-4.1-dev      # Debian, Ubuntu (to run only: libwebkit2gtk-4.1-0)
sudo dnf install webkit2gtk4.1-devel        # Fedora (to run only: webkit2gtk4.1)
```

Linux webviews are X11 child windows. Under a Wayland session BaseCraft's window
is a Wayland window and web viewers stay a box with their address; to see the
pages, run it on XWayland: `env -u WAYLAND_DISPLAY basecraft`.

## Command line for scripts and AI agents

`basecraft-cli` drives BaseCraft without a GUI. Every command prints **JSON**,
so tools and AI agents can read the results directly. Nothing is written to disk unless
you pass `-o <out.fmp12>` or `--in-place`; without them, writes are dry runs.
`--in-place` writes the file it opened as FileMaker does: only the pages that
changed, in place (a `.basecraft-journal` file stands next to it during the
write, so that a crash is undone at the next opening). `--whole-file` writes it as a whole new file
instead. A file left open by a crash is checked when opened (lines appended to
`Recuperer.log` next to it) and refused when the check finds damage: use
`recover`. The app saves in place too; `in_place_saves=false` in its settings
file (`%APPDATA%\BaseCraft\preferences.txt`, `~/.config/basecraft/preferences.txt`)
makes it write whole files.

```sh
basecraft-cli info    Contacts.fmp12                       # tables, fields, relationships, layouts, value lists
basecraft-cli records Contacts.fmp12 Contacts --find "First Name=ad" --sort "Last Name:desc" --limit 20
basecraft-cli eval    Contacts.fmp12 'Upper ( ${Last Name} )' --table Contacts --record 2
basecraft-cli new     Contacts.fmp12 Contacts "First Name=Ada" "Last Name=Lovelace" -o out.fmp12
basecraft-cli set     Contacts.fmp12 Contacts 2 "Company=Navy" --in-place
basecraft-cli delete  Contacts.fmp12 Contacts 2 --in-place
basecraft-cli scripts Contacts.fmp12                       # scripts and their steps
basecraft-cli run-script Contacts.fmp12 "Sort by Name" --layout "Contact List" [--param P] [--answer 2] [-o out.fmp12]
basecraft-cli save-copy Contacts.fmp12 -o Copy.fmp12 [--kind copy|compacted|clone|self-contained]
basecraft-cli save-xml Contacts.fmp12 -o Contacts.xml       # Save a Copy as XML (structure)
basecraft-cli check Contacts.fmp12            # consistency check, appends Recuperer.log
basecraft-cli recover Contacts.fmp12 [-o out.fmp12] [--mode rebuild|logical|asis] [--no-schema] [--no-structure] [--no-indexes] [--indexes-later] [--keep-cache]
```

* `records` uses FileMaker's find syntax (`=`, `==`, `*`, `<`, `>`, ranges `a...b`,
  `--omit` requests) and FileMaker's sort.
* `new` applies auto-enter options (serials, UUIDs, timestamps). `new` and `set` report
  validation failures in `validation_errors`.
* In `eval`, field names that contain spaces go between `${…}`.
* **Session mode** keeps a file open and reads one JSON command per line on stdin, replying
  with one JSON line each:

```sh
basecraft-cli session Contacts.fmp12
{"cmd":"records","args":["Contacts","--find","Company=Navy"]}
{"cmd":"set","args":["Contacts","1","Company=Army"]}
{"cmd":"save","args":["-o","out.fmp12"]}
{"cmd":"quit"}
```

Files written by the CLI open in FileMaker Pro 26.

### Manage Database: new files, tables, fields, relationships and value lists

```sh
basecraft-cli new-file   Shop.fmp12 --table Customers               # a new, empty database
basecraft-cli schema add-table   Shop.fmp12 Orders --in-place         # table + occurrence + layout
basecraft-cli schema add-field   Shop.fmp12 Orders Id --type number --serial 1 --unique --in-place
basecraft-cli schema add-field   Shop.fmp12 Orders Amount --type number --range 0:10000 --in-place
basecraft-cli schema add-field   Shop.fmp12 Orders Label --calc '"#" & Id & " " & Amount' --in-place
basecraft-cli schema add-field   Shop.fmp12 Orders Total --summary total:Amount --in-place
basecraft-cli schema set-options Shop.fmp12 Orders Amount --not-empty --index all --in-place
basecraft-cli schema rename      Shop.fmp12 field Orders Amount Price --in-place
basecraft-cli schema rename      Shop.fmp12 table Orders Sales --in-place
basecraft-cli schema delete      Shop.fmp12 field Sales Label --in-place
basecraft-cli schema delete      Shop.fmp12 table Sales --in-place
```

```sh
# Customers (Id, Name, Limit) and Orders (CustomerId, Amount, Date):
basecraft-cli schema add-occurrence   Shop.fmp12 Orders "Big orders" --in-place      # another occurrence of Orders
basecraft-cli schema add-relationship Shop.fmp12 Customers Orders "Id = CustomerId" \
    --create-right --delete-right --sort-right Date:desc --in-place
basecraft-cli schema add-relationship Shop.fmp12 Customers "Big orders" "Id = CustomerId" "Limit < Amount" --in-place
basecraft-cli schema set-relationship Shop.fmp12 Customers Orders --no-delete-right --in-place
basecraft-cli schema add-field        Shop.fmp12 Orders CustomerName --lookup Customers::Name --if-no-match value:? --in-place
basecraft-cli schema add-valuelist    Shop.fmp12 Sizes S M L --in-place
basecraft-cli schema add-valuelist    Shop.fmp12 Customers --from-field Customers::Id --second Customers::Name --second-only --in-place
basecraft-cli schema add-field        Shop.fmp12 Orders Size --in-list Sizes --max-chars 1 --message "S, M or L" --in-place
basecraft-cli schema rename           Shop.fmp12 occurrence "Big orders" Large --in-place
basecraft-cli schema delete           Shop.fmp12 relationship Customers Large --in-place   # also: occurrence, valuelist
```

* Field options: `--type text|number|date|time|timestamp|container`, `--comment`;
  `--calc FORMULA` (`--unstored`) or `--summary total|average|count|minimum|maximum|stdev|fraction|list:Field`;
  auto-enter `--serial NEXT`, `--stamp creation-date|creation-time|creation-timestamp|creation-name|creation-account`
  (or `modification-…`), `--auto-calc FORMULA` (`--replace`, `--always-evaluate`), `--constant VALUE`,
  `--prohibit-modification`; validation `--not-empty`, `--unique`, `--existing`, `--range LOW:HIGH`,
  `--validate FORMULA`, `--always-validate`, `--strict` (no override), `--in-list VALUELIST`,
  `--max-chars N`, `--message TEXT` (or `--message-calc FORMULA`); serial `--increment N`;
  lookups `--lookup Occurrence::Field` (`--lookup-from Occurrence`, `--if-no-match
  none|lower|higher|value:TEXT`, `--copy-empty`); summaries `--running`, `--restart-by Field`,
  `--weighted-by Field`, `--subtotal-by Field`; storage `--global`, `--repetitions N`,
  `--index none|minimal|all`, `--no-auto-index`. With `set-options`, `--name NEW` renames and
  `--no-<option>` turns an option off.
* Relationships join two table occurrences with one or more `Field op Field` arguments, the
  operator being `=`, `≠` (`!=`), `<`, `≤` (`<=`), `>`, `≥` (`>=`) or `×` (`x`). Options per
  side: `--create-left/right`, `--delete-left/right`, `--sort-left/right Field[:desc]`
  (repeated); `set-relationship` takes the same arguments (new predicates replace the old
  ones) and `--no-…`. As in FileMaker, two occurrences have at most one relationship and the
  graph has no cycles: relate a new occurrence instead.
* Value lists take custom values as arguments, or `--from-field Occurrence::Field` with
  `--second Occurrence::Field`, `--second-only`, `--sort-second`, `--related-from Occurrence`.
* Lookups copy when the match field changes (`set`, `new`, scripts) as in FileMaker, and
  deleting a record deletes the related records its relationships say to delete.
* Calculations use FileMaker's syntax (fields of other tables as `Occurrence::Field`) and are
  compiled the way FileMaker stores them, so FileMaker evaluates them.
* A new table gets a table occurrence and an empty layout of the same name. Deleting a table
  also deletes its occurrences and their relationships.

### Import, export and PDF

```sh
basecraft-cli export    Contacts.fmp12 Contacts -o out.csv --field "First Name" --field "Phone Numbers::Number" --sort "Last Name"
basecraft-cli import    Contacts.fmp12 Contacts people.xlsx --names --mode update --match Email --add-remaining -o out.fmp12
basecraft-cli print-pdf Contacts.fmp12 "Contact List" -o list.pdf --paper a4 --landscape --sort Initial
```

* `export` writes the found set (`--find`, `--omit`, `--sort`) as `csv`, `tab`, `mer`
  (Merge), `xml` (FMPXMLRESULT), `xlsx` or `json`, chosen by `--format` or the `-o`
  extension. Without `-o`, text formats are returned in `content`. `--field` picks
  fields (`Occurrence::Field` for related fields; default: every field). `--formatted`
  exports values in the file's display formats instead of as stored. As in FileMaker,
  returns inside fields become vertical tabs, and repetitions and related records are
  joined with the group separator (ASCII 29).
* `import` reads `csv`, `tab`, `mer` or `xlsx`. `--names` takes field names from the
  first row (columns map by name); `--map Field` (repeated) maps columns in order.
  `--mode add` (default), `update` (records of the found set whose `--match` fields
  equal the row's; `--add-remaining` adds the others) or `replace` (row *n* into
  record *n* of the found set). Auto-enter applies unless `--no-auto-enter`;
  validation failures are reported, and records failing a field that validates
  "always" are skipped. Like `new`, it writes only with `-o` or `--in-place`.
* `import … feed.xml --xsl transform.xsl` applies an XSL style sheet (a file or an
  `http(s)://` URL) to an XML source first; its result must be FMPXMLRESULT
  (another grammar, FMPDSORESULT included, is error 717; malformed XML 718).
* `import Contacts.fmp12 Contacts photos/` imports a folder (FileMaker's folder
  import): one record per picture, sorted by name, with the source fields
  `Image`, `Nom du fichier`, `Chemin d'accès au fichier`, `Miniature d'image`
  (`--map` in that order). `--reference` stores `image:/…` references instead of
  the pictures, `--subfolders` adds the subfolders' files, `--text-files` imports
  `.txt` files (`Texte`, name, path). `skipped_files` counts the files of the
  other kind.
* `import Contacts.fmp12 Contacts --odbc-dsn Sales --odbc-user me --odbc-sql "SELECT …"`
  imports an ODBC query's rows (column names map by name). The password comes from
  `BASECRAFT_ODBC_PASSWORD`, else a prompt on a terminal; it is never a command-line
  argument (`--odbc-password` is refused). Windows builds have ODBC; on Linux and
  macOS build `basecraft-cli` with `--features odbc` (see [ODBC import](#odbc-import)).
* `print-pdf` lays the layout out as Preview mode does (header and footer on every
  page, body per record, sub-summaries for the sorted break fields, grand summaries,
  summary fields) on `--paper letter|a4`, `--landscape`, `--margin` points.

### MCP server (Claude and other AI agents)

`basecraft-cli mcp [file.fmp12]` is a [Model Context Protocol](https://modelcontextprotocol.io)
server on stdio. It exposes these tools:

* `open_file`, `new_file`, `describe_database`;
* `find_records`, `evaluate`;
* `create_record`, `update_record`, `delete_record`;
* `create_table`, `create_field` (types, calculations, summaries, auto-enter, lookups, validation, storage);
* `create_occurrence`, `create_relationship`, `create_valuelist`;
* `list_scripts`, `run_script`;
* `export_records`, `import_records`, `print_pdf`;
* `save_file`;
* `remote_command` (a hosted file, see below).

Changes stay in memory until `save_file` is called.

### Remote files (FileMaker Server, Data API)

BaseCraft can also work on a file hosted by FileMaker Server, through the
server's [Data API](https://help.claris.com/en/data-api-guide/). In the app,
**File › Open Remote…** asks for the host, the database, an account and its
password. Browse, Find, sort, List and Table views then work on the hosted
records, and committed changes go straight back to the server.
**File › Perform Script on Server…** runs the file's scripts there. Layout
mode, schema changes and Manage Security are not available for a hosted file,
because the Data API does not offer them.

From the command line, `--remote` takes the place of the file. The password
comes from an environment variable (`--password-env`) or from stdin
(`--password-stdin`), so it never appears on the command line:

```sh
read -rs FMS_PASSWORD && export FMS_PASSWORD          # typed, not echoed
R="--remote https://fms.example.com/Contacts --account api --password-env FMS_PASSWORD"
basecraft-cli info       $R                                          # layouts, fields, scripts
basecraft-cli records    $R "Contact List" --sort "Last Name:desc" --limit 20
basecraft-cli find       $R "Contact List" --find "City=Paris" --omit "Status=Closed"
basecraft-cli new        $R "Contact List" "First Name=Ada" "Last Name=Lovelace"
basecraft-cli set        $R "Contact List" 12 "Company=Navy" --mod-id 3   # refused if changed since
basecraft-cli delete     $R "Contact List" 12
basecraft-cli run-script $R "Send Reminders" --layout "Contact List" --param 7
```

* The account's privilege set needs the **fmrest** extended privilege
  ("Access via FileMaker Data API"). `basecraft-cli privileges set file.fmp12
  "Set" --extended fmrest --in-place` grants it before hosting.
* Certificates are checked. `--insecure` (or the app's checkbox) accepts a
  self-signed certificate, with a warning. Use it only for your own test
  servers.
* Records are addressed by layout, as in the Data API; `recordId` and `modId`
  come back with each record. FileMaker's error codes are kept (`212` wrong
  password, `9` no access, `306` record changed by someone else…).
* Not in the web version yet.

```sh
cargo install --path crates/cli                      # installs basecraft-cli
claude mcp add basecraft -- basecraft-cli mcp         # Claude Code
```

Claude Desktop (`claude_desktop_config.json`):

```json
{ "mcpServers": { "basecraft": { "command": "basecraft-cli", "args": ["mcp"] } } }
```

## Web version

BaseCraft also runs in the browser (WebAssembly): **https://ripleyxlr8.github.io/basecraft/**.
Open or drop a `.fmp12` file. It stays on your machine, because everything runs
locally in the page. To build it yourself: `cd crates/app && trunk serve`.
A page cannot read the installed fonts, so the web version draws text in
egui's own font, and PDFs embed egui's bundled TrueType font (Ubuntu Light, Hack
for monospaced families); the desktop app draws (and embeds in PDFs) the fonts the
file asks for, with the same fallback when no TrueType face is installed.

## Layout of the repository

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
found sets, find, sort), `crates/script` (script engine) and the clean-room
crates (`fmstore`, `cal01`, `fmformula`, `find`, …; see [CLEANROOM.md](docs/CLEANROOM.md)).

## Install

Each [GitHub release](https://github.com/ripleyXLR8/basecraft/releases) carries
these files (`<v>` is the version), with a `SHA256SUMS.txt` to check them:

| Platform | Files |
|----------|-------|
| Windows x64, arm64 | `basecraft-<v>-windows-<arch>.msi` (installer), `basecraft-<v>-windows-<arch>-portable.zip` |
| macOS (Apple silicon and Intel) | `basecraft-<v>-macos-universal.dmg` |
| Linux x86_64, aarch64 | `basecraft-<v>-linux-<arch>.deb`, `.AppImage`, `.tar.gz` |

This is an early test version: open copies of your files, never the originals.

Every package holds the app (`basecraft`) and the command line (`basecraft-cli`).
The builds are not signed: Windows SmartScreen and macOS Gatekeeper warn on first
launch: on Windows, More info › Run anyway; on macOS, System Settings › Privacy &
Security › Open Anyway. The Linux builds need Ubuntu 24.04 or as recent a system
(glibc 2.39); the AppImage and the tar.gz also need WebKitGTK 4.1 (see
[Web viewers](#web-viewers)) and `libxkbcommon-x11`. The web
version needs no install.

## Try it

```sh
cargo run -p basecraft -- MyDatabase.fmp12   # GUI (set BASECRAFT_LANG=fr for French)
```

```sh
cargo run -p fmdump -- MyDatabase.fmp12 tables
cargo run -p fmdump -- MyDatabase.fmp12 records "Contacts"
cargo run -p fmdump -- MyDatabase.fmp12 chunks     # raw path/key/value dump
```

## Testing

```sh
cargo test --workspace
```

If FileMaker Pro is installed, some tests also run against its starter
templates. Point `FMP12_TEMPLATES` at a template folder to use another
location. Without them, those tests are skipped, as on CI.

## Related project: basecraft-server

[**basecraft-server**](https://github.com/ripleyXLR8/basecraft-server) is a separate project. It is a server that hosts `.fmp12` files for several users at once, and aims to work with FileMaker Pro and BaseCraft clients.

It is at an early stage: its progress is tracked in [its STATUS page](https://github.com/ripleyXLR8/basecraft-server/blob/main/docs/STATUS.md).

The two projects share no code.

To work today on a file hosted by FileMaker Server, use [Remote files](#remote-files-filemaker-server-data-api) above.

## Documentation

* [docs/FORMAT.md](docs/FORMAT.md): our specification of the `.fmp12` format.
* [docs/reference/](docs/reference): lists of calculation and `Get()` functions, used to measure coverage.
* [docs/CLEANROOM.md](docs/CLEANROOM.md): the clean-room rework, milestone by milestone, and its progress.

## Credits

The sector and byte-code layer is based on the public notes of
[fmptools](https://github.com/evanmiller/fmptools) (MIT) by Evan Miller.

## License

MIT, see [LICENSE](LICENSE).
