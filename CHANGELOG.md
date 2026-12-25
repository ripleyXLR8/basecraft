# Changelog

All notable changes to BaseCraft are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-25

First public version, covering the work from 2026-11-27 to 2026-12-25.
An early test version: work on copies of your files.
BaseCraft is an independent desktop database that opens and saves `.fmp12`
files; it is not affiliated with Claris.

Measured state (counts asserted by tests, see the linked pages):

- Calculation functions: 220 implemented, 16 partial, of 236
  ([COVERAGE.md](docs/COVERAGE.md)); 1,934 of 1,987 oracle expressions give
  FileMaker Pro 26's result.
- `Get()` flags: 135 implemented, 3 partial, of 138.
- Script steps: 162 implemented, 15 partial, 45 that return FileMaker's own
  desktop error by design (AI, server, plug-ins, iOS), of 222.
- Script triggers: 22 of 26. Layout object kinds: 15 full, 4 partial, of 19.
  Field control styles: 5 full, 2 partial, of 7. Error codes: 63 of 300 raised.
- Usable from the UI: 65 of 86 user capabilities (20 partial, 1 missing;
  [USABILITY.md](docs/USABILITY.md)).
- Windows compared with FileMaker Pro 26 and visually verified: 92 of 110
  ([VISUAL.md](docs/VISUAL.md)).

### Added

#### File and schema

- Read and write `.fmp12` files (HBAM7): tables, fields, field options,
  relationships, value lists, custom functions, scripts, layouts, themes,
  accounts and privilege sets. FileMaker Pro 26 opens the files written.
- Saves as FileMaker does: each commit or dialog OK is written to the open
  file in place, page by page (`in_place_saves=false` or the CLI's
  `--whole-file` writes a whole new file instead).
- Launch Center: create a blank file, convert CSV, tab text or Excel, open
  recent and favourite files.
- File › Manage › Database: tables, fields of every type, auto-enter,
  validation and storage options, calculation and summary fields,
  relationships list and graph (drag, resize, collapse, edit links).
- File › Manage: Value Lists (including lists from another file), Custom
  Functions, Security (accounts, privilege sets, extended privileges), Layouts,
  Themes, Custom Menus, Containers, External Data Sources (in part).
- Tables of another FileMaker file (File › Manage › External Data Sources,
  then Specify Table in the relationships graph): their fields and records show
  on layouts, in portals, calculations, finds and sorts, under the other file's
  own accounts and privileges. Copied formulas, the XML copy and the design
  report name their fields.
- Records of another file's table can be edited, created (from a portal's empty
  row too), duplicated, reverted and deleted one at a time, by hand or by
  script. The commit writes the other file, under its own privileges, field
  validation and auto-enter options; a file that is read-only, in use, open in
  another window or changed since it was read is left as it is, with an alert,
  and so are the other files of the same commit.
- Save a Copy As (copy, compacted, clone, self-contained, encrypted), Save a
  Copy as XML, Recover and consistency check.
- Encryption at rest: encrypted files open with their password and are saved
  encrypted; secure and open external container storage.
- Remote files: work on a file hosted by FileMaker Server through its Data
  API (File › Open Remote, `basecraft-cli`).

#### Layouts

- Layout mode: tool palette, Inspector, Objects pane, rulers and guides,
  arrange (group, align, distribute, order, lock, rotate), undo and redo.
- Object kinds: fields with every control style, text, shapes, pictures,
  portals, tab and slide controls, popovers, button bars, buttons, web
  viewers, charts.
- Charts drawn as the file describes, the same in Browse, Preview, PDF and
  Layout mode (there with sample data): background, legend position, frame
  and colours, major grid, X label angle, shaded and 3D styles, pie values and
  percentages, bubbles' own X, radius and label data. Chart Setup › Styles
  edits them and leaves every other byte as stored. A half-transparent
  colour stored in a file prints opaque. The size of bubbles saved by earlier
  BaseCraft versions shows as their radius data and moves there when edited.
- Parts and Part Setup, Layout Setup, New Layout/Report with the report
  assistant, label and envelope layouts, Set Tab Order on the layout.
- Conditional formatting, hide-object-when, merge fields, symbols and layout
  calculations, object and layout script triggers.
- Themes and styles: BaseCraft's own theme on new layouts; styles of existing
  files drawn; Save as New Style and theme management.

#### Browse/Find

- Browse mode in form, list and table views; several windows; status
  toolbar; right-click context menus.
- Records: new, duplicate, delete, commit, revert; portals with a creation
  row; Replace Field Contents; Find/Replace, Find Again; spelling; whole-record
  copy; styled text from the Format menu and the formatting bar.
- Find mode with requests, operators and omit; constrain, extend, modify last
  find; Quick Find; saved and recent finds; Sort Records; Show All / Omit /
  Show Omitted Only.
- Import records (tab, CSV, merge, Excel, XML, folders, FileMaker files;
  ODBC through a system DSN) and export records (text formats, Excel, XML).
- Import records into a new table: « New Table » in the import mapping's target
  menu makes a table named after the source, with a field per column. An import
  with a value past repetition 255, which a file cannot store, is refused.
- Clipboard exchange with FileMaker Pro on Windows (its clipboard formats).
- Web viewers in Browse mode (WebView2, WKWebView, WebKitGTK 4.1) with the
  `FileMaker.PerformScript` bridge.

#### Scripts

- Script Workspace: create, edit and delete scripts and steps with their
  options, script folders, copy and paste as FileMaker's XML.
- Script engine with call stack, variables, error capture, transactions and
  record locks; scripts run from menus, buttons and triggers.
- Script Debugger and Data Viewer.
- Custom menus and menu sets in Browse, Find and Preview modes.
- Add-ons: install, uninstall, create.

#### Calculations

- Calculation engine with FileMaker's syntax, stored and unstored
  calculations, dependency-ordered recalculation, repetitions, custom
  functions, ExecuteSQL (joins, subqueries, UNION, system tables), JSON,
  text, number, date/time, trigonometry, financial, container, design and
  `Get()` functions; formulas shown and typed in the active locale (French
  function names in the French interface).
- Locale handling: the file's own date, time and number formats; collation
  for the 54 index languages.

#### Output

- Preview mode with pagination: sub-summaries, grand summaries, footers,
  page breaks, sliding objects, page numbers.
- The Print Setup and Print script steps restore their stored paper and
  orientation.
- PDF output (File › Print, Save Records as PDF, script steps, CLI) with the
  installed TrueType fonts, or egui's bundled fonts as a fallback.
- Save Records as Excel, Snapshot Links, Send Mail, Database Design Report
  (HTML and XML).

#### Other

- `basecraft-cli`: JSON command line for scripts and AI agents (create files,
  edit the schema, read, find, sort and edit records, import, export, print to
  PDF), and an MCP server (`basecraft-cli mcp`).
- Web version (WebAssembly) at https://ripleyxlr8.github.io/basecraft/: files
  stay on the user's machine; Save downloads the file.
- French and English interfaces.

### Fixed

- Compared with FileMaker Pro 26 on 2026-12-25:
  - Go to Portal Row reaches a portal's creation row, and Set Field there creates a related record instead of writing over the last one. Set Field creates a missing related record. Revert Record brings back a deleted portal row. Revert Transaction keeps the script's found set. Duplicate Record on a portal row copies the related record.
  - FileMaker no longer crashes in Save a Copy as XML on a file in which BaseCraft created a layout, and its Recover no longer reports a problem in such layouts. For a file made before this fix, run FileMaker's Recover.
  - Value lists made in BaseCraft keep their name and source in FileMaker. Sorts and finds stored in scripts work there.
  - Finds and the word index split words as FileMaker does (`06-01`, `12:30` and `7/8` are one word; `1.5` and `l'eau` are one in English, two in French), and punctuation typed in a criterion must be in the text.
  - Go to Related Record on the layout's own table keeps the found set; without « Show only related records », a record outside the found set shows all records.
  - The consistency check no longer reports sound FileMaker files as damaged.
- Finds, sorts, summaries, calculations, value lists and ExecuteSQL no longer use values the account may not see, as observed in FileMaker Pro 26.
- Deleting a record whose related records the account may not delete is refused (200) and deletes nothing. A record the account may not view can no longer be edited, opened or duplicated.
- « Records via this layout » is enforced and can be set in Manage Security: check it in limited privilege sets made with earlier versions, whose layouts may show « <No Access> » until it is set.
- Import leaves out the fields the account may not modify; Save Records as Excel leaves out hidden records.
- A crash in the middle of a save no longer leaves a file half written: the next opening in BaseCraft gives the state before or after that save. A `.basecraft-journal` file stands next to the database while it is being written.
- Accounts and privileges are enforced on every path that changes or gives out data: deletions, imports, Replace, Relookup, exports, PDF, Table view, value lists, Data API step, `basecraft-cli`, Layout mode, Script Workspace and Save a Copy as XML. Read-only accounts can write global fields.
- Large files: List, Table, Form and Preview, finds and sorts on related fields, update imports, exports with summaries and deletions no longer read the whole table again for each record. Summary fields show their value on layouts.
- Entry: typing after Tab or New Record no longer goes into another record in List view and portals; shortcuts end the field first; sorting keeps the current record; portals with a scroll bar scroll; Omit Multiple refuses a number too large. Portal lines are validated, committed and reverted with their record. Revert Record removes a new record.
- Reverting a record whose OnRecordRevert script deletes it no longer writes its values over the next record. A deletion the account may not do leaves the record open.
- Scripts started from a portal row read, change and delete that row's record, also with filtered or sorted portals and two portals on the same table occurrence.
- LookupNext, GetField with a repetition, GetRecordIDsFromFoundSet on related records, and several calculation error codes.
- Damaged files give an error or open instead of crashing or freezing BaseCraft.
- A save that fails (full disk, locked file) leaves the original file as it was, in the app and in `basecraft-cli`. Changes another program made to an open file are not written over. Save a Copy, New, Recover and exports no longer replace an open database. `basecraft-cli recover` without `-o` does not write over an earlier recovered file.
- Scripts: Delete Record, Delete All Records and Delete Portal Row delete the related records the relationships say, and give 200 without the privilege. Another layout and back keeps the found set, sort and current record. A reverted transaction gives each window its found set back. Revert Record no longer undoes what an earlier script or the user had committed.
- Set Field on a related record keeps the parent record open; both are validated, committed or reverted together.
- Go to Related Record reads « Show only related records » from the right option bit. A script made in BaseCraft before this fix with that box ticked now reads as « Use external table's layouts »: tick the box again.
Fixes found by the user-journey tests (USABILITY.md, QA 2026-12-15) and
issue #1, among others:

- Edit Relationship, Sort Records and Portal Setup showed only three fields
  of their lists.
- Popovers: the buttons inside them were drawn in the theme's default
  button style (white box, grey border, dark text) because a layout's own
  named styles stored as a long value (`[L].[33]`) were not read; they are
  now read, and saved back the same way. A popover whose « Show title bar »
  is cleared (option bit 2, matched with FileMaker Pro 26) no longer shows
  a « Popover » title bar over its first button; the bar follows that
  option, not whether a title exists, in Browse mode and in the setup
  panels.
- A button with an icon and a plain text label (no label calculation)
  showed its icon without its label in Browse mode.
- Buttons kept their normal look under the pointer unless their own
  style had a hover rule; they now take the hover and pressed looks of
  their theme and named style too (the buttons inside a popover).
- A narrow button's one-word label was cut between two letters (« Id »
  drawn « I »); it now runs into the padding when it fits inside the
  border.
- File › Save did not add a new file to Recent.
- An unstored calculation over related fields (such as `Count (
  Related::id )`) with « do not evaluate if all referenced fields are
  empty » showed no value: the related fields were read from no
  occurrence instead of the calculation's own.
- A line break typed inside quotes in a calculation (stored by FileMaker
  as a private character) now evaluates as FileMaker compiles it, a
  space, so ExecuteSQL queries written over several lines work.
- « Unsaved changes » showed after only moving between layouts when a
  layout's script cleared an already empty field: an empty value is no
  change.
- Dynamic menus: globals in layout calculations, buttons in portal rows and
  popovers. Go to Layout by name or number calculation read its
  calculation where FileMaker stores it, so menus whose buttons go to a
  layout named by a script parameter now work; a popover closes when its
  layout is left.
- Layout objects are stacked as FileMaker stacks them (the object list's
  stacking order), not in the order their records are stored: a button bar
  or other buttons in front of a background rectangle were drawn behind it,
  so side menus showed as an empty strip. Arrange's order is saved the same
  way.
- Objects inside a group or another container are stacked by the
  container's contents list, as FileMaker does: buttons and fields placed on
  a panel's background rectangle (a list's column-heading buttons, a form
  panel's fields) were drawn behind it and could not be clicked.
- A portal on the layout's own table occurrence (a master-detail list)
  shows the whole found set instead of only the current record, and a click
  on one of its rows makes that record the current one.
- Button icons written with the full SVG path syntax (relative commands,
  H / V, S, Q / T, arcs, numbers run together), group transforms and
  polygons are drawn; such icons (most imported ones) showed nothing.
- Scripts whose steps without parameters carry no step number (older files)
  no longer stop Save a Copy as XML, the command line's script runner and
  script copying; custom functions over 1000 bytes no longer read as empty.
- QA round 2: validation message, find with the file's locale, the Text tool,
  Part Definition boxes, New Record putting the typing into the new record's
  first field, among 11 bugs fixed.
- A record is committed by a click on the layout background; the Format menu
  keeps the selection.
- Large files: opening and saving read only what they need (a one-record
  save on a 36 MB file from 13 s to 0.6 s); in-place commits no longer
  corrupt index pages written in a non-shortest form; rewrites are refused
  when a table's leaf chain misses sectors.
- Screen readers: the controls of the Inspector and of Layout mode's toolbars,
  and the colours and boxes of the « Color » dialog, have names.
- Print's blank record printed nothing on a layout of another file's table.

### Known limitations

- No sharing or hosting: File › Sharing is greyed; FileMaker Server is
  reached only through the Data API (Remote files). A separate project,
  basecraft-server, is at an early stage.
- Printing hands BaseCraft's PDF to the OS viewer; printer and copies are
  chosen there. Page setup is not saved in the file and has no scale.
- No AI or model functions (GetEmbedding, GetTokenCount, ComputeModel,
  PredictFromModel, GetRAGSpaceInfo, …) and no AI script steps: they return
  FileMaker's own "not available" error. No iOS-only features (Live Text).
- Plug-ins: installation is recorded, but no native plug-in code is loaded.
- 21 of 86 user capabilities are partial or missing, among them External Data
  Sources (no import, replace or delete-all on another file's table; ODBC
  sources not saved), container Transfer Data, parts of Custom Menus, themes and text
  formatting in Layout mode (see [GAPS.md](docs/GAPS.md)).
- Encryption: encrypting a plain file from the app and AES-128 files are not
  supported. External-server and OAuth accounts cannot log in; "Run script
  with full access privileges" is not honoured.
- CryptEncrypt / CryptDecrypt use their own byte layout, not readable by
  FileMaker.
- Linux: web viewers need WebKitGTK 4.1 and an X11 or XWayland window; under
  Wayland they show a placeholder. The clipboard exchanges text only on Linux,
  macOS and the web.
- The builds are not code-signed.

[Unreleased]: https://github.com/ripleyXLR8/basecraft/commits/main
