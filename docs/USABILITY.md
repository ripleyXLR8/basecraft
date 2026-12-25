# Usability: what a user can do today

**Usable: 65 of 86 capabilities** (✅ only; 20 🟡 partial and 1 ❌ missing count as not usable) · recounted 2026-12-15, after QA round 2 (ranked work list: [GAPS.md](GAPS.md))

Progress was tracked per specification, and no test walked a user's path: a user once
could not create fields because the Manage Database dialog did not exist, and nothing
caught it. This page counts what a user can do **through the UI**, not what the engine
can do. It is checked two ways:

* **The journey** (`crates/app/src/journey_tests.rs`, `cargo test -p basecraft journey`):
  one kittest that builds a file from nothing with menus, dialogs, clicks and typing
  only, then saves, closes and reopens it. A step the UI cannot do is a `missing("…")`
  that fails the test with the capability's name. Today it passes with no gap.
* **The feature journeys** (`crates/app/src/journey2_tests.rs`, same command): one
  kittest per feature added in December 2026, each from Launch Center › Create › Blank,
  through menus, dialogs, clicks and typing, then closed and reopened from Recent where
  the feature is stored (see « QA 2026-12-15 » below).
* **The core journeys** (`crates/app/src/journey3_tests.rs`, same command): one kittest
  per everyday task on the older features (schema, records, find, sort, views, import
  and export, scripts, layouts and parts, Preview, accounts, copies and Recover), each
  from Launch Center › Create › Blank (see « QA 2026-12-15, round 2 » below).
* **The menus**: `crates/app/tests/app01/known.tsv` (every difference from FileMaker's
  menu bars, with its reason) and `crates/app/tests/app01/greyed_with_selection.tsv`
  (every item still greyed in Layout mode with a field, a portal or a button selected).
  Both are tests: an item greyed anew fails until it is listed with a reason.

✅ works from the UI · 🟡 works with a real limit (named in Gap) · ❌ missing

## The journey, step by step

| # | Step | Result |
|---|------|--------|
| 1 | Launch Center › Create › Blank | ✅ (named and written at creation, then Manage Database opens) |
| 2 | File › Manage › Database…: tables Clients and Factures; Nom (text), Id (number, serial); ClientId, Montant, Total (summary, total of Montant); NomMaj = Upper ( Nom ); Clients::Id = Factures::ClientId with creation on the Factures side; OK | ✅ |
| 3 | File › Manage › Value Lists…: a custom list | ✅ |
| 5 | Script Workspace: Set Error Capture [On], Set Variable $$p = Get ( ScriptParameter ), Go to Record [Next], Show Custom Dialog; a folder, the script moved into it; Save | ✅ (done before step 4, so the button can name the script) |
| 4 | Layout mode on Clients: Nom, Id, NomMaj placed; a portal onto Factures with Montant; a field as a pop-up menu on the value list; a button running the script with a parameter; a tab control with two tabs; Layouts › Save Layout | ✅ |
| 6 | Browse: two clients typed; two invoices through the portal's creation row; a value picked from the pop-up | ✅ |
| 7 | Find mode: a client by name; Show All; Sort Records (descending) | ✅ |
| 8 | Click the button: `$$p` is set (the custom dialog's OK clicked) | ✅ |
| 9 | File › Manage › Layouts…: duplicate the layout, delete the copy | ✅ |
| 10 | File › Save (names the new file), File › Close (no question: written), reopen from Launch Center › Recent: schema, records, related records, value list, layout objects, script and folder are all there | ✅ |

One boundary: the OS file dialog of a first Save is a native window a kittest cannot
drive; the test gives Save the path a user would type there.

Bugs the journey found, fixed with it:

* Edit Relationship, Sort Records and Portal Setup showed only the first three fields of
  their lists (a scroll area in a row one line tall): Id, Nom and Montant could not be
  seen without scrolling a three-line box.
* Sort Records: Descending after Move did nothing (the moved field was not selected).
* Buttons in Browse mode had no accessible name (screen readers, UI tests).
* File › Save did not add the file to Recent, so a new file could not be reopened from
  the Launch Center.

## Capabilities

### File and schema

| Capability | Status | Where in the UI | Gap |
|------------|:------:|-----------------|-----|
| Create a blank file | ✅ | Launch Center › Create › Blank | « Enregistrer sous » first; the file is written at once, its table named after it; Manage Database opens on Fields |
| Create a file from CSV, tab text or Excel | ✅ | Launch Center › Create › Convert | |
| Open a file | ✅ | File › Open…, Open Recent, Launch Center › Recent / Favorites | |
| Save the file | ✅ | by itself, as FileMaker (STO-05): each commit, Manage dialog OK, layout or script save is written at once; File › Save names a new file | |
| Close a file with unsaved changes | ✅ | File › Close, quitting | a file on disk is already written; a new, read-only or browser file asks Save / Don't Save / Cancel (🔸 wording) |
| Save a copy (copy, compacted, clone, self-contained, encrypted) | ✅ | File › Save a Copy As… | |
| Tables: create, rename, delete | ✅ | File › Manage › Database… › Tables | |
| Fields: create, change, duplicate, delete, every type | ✅ | Manage Database › Fields | |
| Field options: auto-enter, validation, storage | ✅ | Manage Database › Fields › Options… | |
| Calculation fields | ✅ | Manage Database › Fields (Calculation) › Specify Calculation | |
| Summary fields | ✅ | Manage Database › Fields (Summary) | |
| Relationships: pairs, create / delete / sort options | ✅ | Manage Database › Relationships › Add Relationship / Edit Relationship… | |
| Relationships graph | ✅ | Manage Database › Relationships | boxes to drag, resize and collapse, links drawn between fields, double-click to edit a link |
| Value lists | ✅ | File › Manage › Value Lists…; a list of another file through « Add FileMaker Data Source… » in its file popup | a list from another file shows that file's values as they were when the file opened |
| Accounts and privilege sets | ✅ | File › Manage › Security… | enforced in the app, script steps and `basecraft-cli`, finds and calculations included; « Records via this layout » for all layouts or one (GAPS.md) |
| Change the account password | ✅ | File › Change Password… | |
| Custom functions | ✅ | File › Manage › Custom Functions… | |
| External data sources | 🟡 | File › Manage › External Data Sources… | FileMaker sources are added, edited and deleted; Specify Table offers their files' tables, whose fields and records show in relationships, layouts, portals, calculations (copied and pasted ones, the XML copy and the design report included), finds and sorts (the other file's own login and privileges apply; not in the web version); its records are edited, created, duplicated, reverted and deleted one at a time, and each commit writes that file, several files only when all can be written (Import, Replace, Relookup, Delete All / Delete Found, Truncate, containers and globals of its tables stay refused); ODBC: the panel and DSN chooser only, an ODBC source is not saved |
| Container storage settings | 🟡 | File › Manage › Containers… | base folder and thumbnails work; Transfer Data… stays greyed (REC-08 v1.7) |
| File options (open layout, triggers, spelling, text) | ✅ | File › File Options… | |
| Encryption at rest | ✅ | File › Save a Copy As… (encrypted), password at open | |
| Recover a damaged file | ✅ | File › Recover… (desktop) | |
| Share or host a file | ❌ | File › Sharing (greyed) | no server |

### Layouts

| Capability | Status | Where in the UI | Gap |
|------------|:------:|-----------------|-----|
| Layout mode, place fields | ✅ | View › Layout Mode; Field tool › Specify Field | |
| Text, lines, rectangles, rounded rectangles, ovals | 🟡 | tool palette; Insert › Graphic Object; Inspector › Appearance › Corner radius | Insert › Graphic Object › Line / Rectangle / Rounded Rectangle / Oval make the object at once, Text arms the text tool with an insertion point (LAY-14 v1.1); the shape tool's menu offers Rectangle, Rounded Rectangle, Oval, the text tool's Text, Merge Field, Layout Calculation; corner radius per corner, drawn in every mode; Insert › Picture… takes PNG, JPEG and GIF, embedded only |
| Portals | ✅ | Portal tool › Portal Setup; Format › Portal Setup… | the Portal tool's setup asks only the table and rows; sort, filter and the other options through Format › Portal Setup… afterwards |
| Tab controls | ✅ | Tab control tool › Tab Control Setup | |
| Slide controls, popovers, button bars | ✅ | their tools and setup dialogs; Insert › Popover Button / Button Bar / Slide Control make the object at once with its floating setup panel, which Format › Popover Button Setup / Button Bar Setup / Slide Control Setup reopen | inserted at APP-09 v1.2's sizes, right of the layout with no click yet; Show Popover is enabled but does nothing (its effect is 🔸); the popover's side and the bar's orientation are shown but not stored (no storage in the spec) |
| Buttons that perform a script with a parameter | ✅ | Button tool › Button Setup › Perform Script › Specify Script | |
| Web viewers, charts | ✅ | their tools and setup dialogs; Chart Setup › Styles: style, colour theme, background, legend, grid; label angle in Axis Options; Data Source: each bubble series' X, radius and label data | charts drawn in Layout mode with sample data; most colour themes draw as Earth, no gradients, fonts or number formats, half-transparent colours print opaque (GAPS B13) |
| Field control styles (pop-up, drop-down, checkboxes, radio buttons, calendar) | ✅ | Insert › Field/Control › …; Inspector › Data › Control style; checkbox and radio sets laid out down the columns, as wide as their widest item, cut at the right edge, in every mode and in print | box size and column gap not measured |
| Manage layouts: new, duplicate, delete, reorder, folders | ✅ | File › Manage › Layouts…; Layouts › New Layout/Report… | |
| Go to a layout by number in Layout mode | ✅ | Layouts › Go to Layout › Go to… | |
| Layout setup (views, layout script triggers) | ✅ | Layouts › Layout Setup… | |
| Parts | ✅ | Layouts › Part Setup…; Insert › Part… | |
| Themes | 🟡 | Layouts › Change Theme…; Inspector › Styles; File › Manage › Themes… | Change Theme, Import Themes, Save as New Style / Theme, Rename Theme, Manage Themes (import, rename, duplicate, delete, set as default) work; Delete Style, Revert Theme Changes and Save Changes to Theme work (LAY-04 v1.4); Save Changes to Current Style greyed, Rename Style does nothing |
| Text formatting (font, size, style) | 🟡 | Inspector › Appearance (layout text); Format › Font / Size / Style / Alignment / Line Spacing / Text Color and View › Formatting Bar (field text in Browse mode, APP-11) | styled field values are stored, drawn and printed; every style acts, also at the insertion point for the next typing, and copies as RTF; every style and justify survives save and reopen (APP-11 v1.2); a record holding both members of a pair and Decrease Size are 🔸; the Format menu's text items stay greyed in Layout mode; the *Other…* dialogs are greyed |
| Arrange: group, align, distribute, resize, order, lock, rotate | ✅ | Arrange menu | Group, Ungroup, Add to Group, Remove from Group (a second click selects a member, LAY-14); nested groups untested |
| Conditional formatting | ✅ | Format › Conditional Formatting… | |
| Tab order | ✅ | Layouts › Set Tab Order… | as FileMaker: a floating panel and an arrow on each field, popover button and slide control; click the arrows in turn or type a number in one; Add remaining / Remove / Clear All; Browse mode's Tab follows it, looping and skipping hidden fields (LAY-06 §2.2) |
| Object script triggers | ✅ | Format › Set Script Triggers… (and the field context menu), Inspector › Data › Script Triggers | both edit the same triggers: per event a script, parameter and modes; one object selected |
| Merge fields, symbols, layout calculations | 🟡 | Insert menu; typing `<<Field>>` | every symbol (Other Symbol… lists the `Get` names), Merge Field…, Merge Variable and Layout Calculation… work, at the insertion point or in a new text object; merge fields typed by name work; Layout mode shows symbols by number; « Calcul »'s result type is not stored (🔸) |
| Guides, Objects pane, format painter, object style copy | 🟡 | View › Objects, Rulers, Guides; Edit, Format menus | Objects pane works; guides dragged from the rulers are saved with the layout, View › Guides › Show Guides; Copy / Paste Object Style, Revert Style Changes and Format Painter (LAY-14); Snap to Guides and Dynamic Guides are on by default (LAY-14 v1.2); Dynamic Guides draws nothing (🔸) |
| Undo and redo in Layout mode | ✅ | Edit › Undo / Redo | |
| Page margins and page breaks in Layout mode | 🟡 | View › Page Breaks; Layouts › Layout Setup… › Printing | the printable width of the Print Setup page as a dotted line; no horizontal page lines (🔸 LAY-14); Page Margins greyed as in FileMaker (LAY-14) |
| Several Inspectors, Accessibility Inspector | 🟡 | View › Inspectors › New Inspector, Accessibility Inspector | floating, in Layout mode, kept across restarts; one extra Inspector; the Accessibility Inspector's values are not stored |
| Go to another mode from Layout mode | ✅ | View menu; Ctrl+B, Ctrl+F, Ctrl+U | Browse, Find and Preview, after the save question (APP-01 §2.3) |

### Records

| Capability | Status | Where in the UI | Gap |
|------------|:------:|-----------------|-----|
| New, duplicate, delete records | ✅ | Records menu, status toolbar | |
| Type, commit, revert, undo | ✅ | fields; Records › Commit / Revert; Edit › Undo | |
| Related records in a portal (creation row, delete a row) | ✅ | portal rows; Records › Delete (Ctrl+E) | Tab stays in the row; lines are validated, committed and reverted with their record |
| Pick from a value list (pop-up, drop-down, checkboxes…) | ✅ | the field's control | |
| Form, list and table views | ✅ | View › View as …; status toolbar | Table view's column widths are kept for the session, not in the file |
| Replace Field Contents, Find/Replace | ✅ | Records › Replace Field Contents…; Edit › Find/Replace (Browse, Find, Layout) | texts and options kept for the session; Layout mode finds text objects, replaces nothing, « Search across / within » greyed; in Find mode the dialog opens but searches nothing (not observed) |
| Import records (file, folder, XML, ODBC) | 🟡 | File › Import Records (Browse) | add, update matching (= arrows) and replace into the current table, or add into « New Table » (named after the source, a field per column, its occurrence and layout; full access only); refused with a message when a value has more than 255 repetitions; the other tables are not in the target menu (🔸 not in the specs) |
| Export records | ✅ | File › Export Records… (Browse) | |
| Insert date, time, user name | 🟡 | Insert menu | Browse, Find and Layout mode (Layout: at the insertion point or in a new text object): all three |
| Copy a whole record | ✅ | Edit › Copy with no field active; record context menu › Copy Record | the field objects' values, tab-separated, top to bottom (SCR-12 §2.8) |
| Find Again, Replace & Find Again, Find Selected | ✅ | Edit › Find/Replace; Ctrl+G, Ctrl+Alt+G, Ctrl+Alt+H | from the selection, tab order then next records, wrapping; calculations searched, replacing in them refused with FileMaker's alert; a match in a calculation is not selected (APP-12) |
| Spelling | 🟡 | Edit › Spelling | Check Selection / Record / All and Correct Word… (Ctrl+Shift+Y, the word at the insertion point) work in Browse mode; Check Layout… checks the layout's text objects (Replace does not change them, labels are not re-measured) |

### Find and sort

| Capability | Status | Where in the UI | Gap |
|------------|:------:|-----------------|-----|
| Find mode: requests, operators, omit | ✅ | View › Find Mode; Requests menu | |
| Constrain, extend, modify last find | ✅ | Requests / Records menus | |
| Quick Find | ✅ | status toolbar | |
| Go to a request by number, revert a request | ✅ | Requests › Go to Request › Go to…, Revert Request… | |
| Saved and recent finds | ✅ | Records › Saved Finds | |
| Sort records | ✅ | Records › Sort Records… | |
| Show all, omit, show omitted only | ✅ | Records menu | |

### Scripts

| Capability | Status | Where in the UI | Gap |
|------------|:------:|-----------------|-----|
| Create, edit, delete scripts; steps and their options | ✅ | Scripts › Script Workspace… | |
| Script folders | ✅ | Script Workspace › New Folder, ▲ ▼ | |
| Run scripts (menu, buttons, triggers) | ✅ | Scripts menu, buttons, Layout Setup / File Options triggers | |
| Debugger and Data Viewer | ✅ | Tools › Script Debugger / Data Viewer | |
| Script steps | 🟡 | Script Workspace palette | 162 full + 15 partial of 222 steps; 45 return FileMaker's own desktop error (AI, server, plug-ins, iOS) — see COVERAGE.md |
| Close the Script Workspace with unsaved changes | ✅ | its window's close box | asks Save / Don't Save / Cancel (🔸 wording); a saved script is at once in Specify Script |
| Custom menus | 🟡 | File › Manage › Custom Menus…; Layout Setup › Menu Set | custom menus can be created and edited (name, title, Install If, modes, items: command, sub-menu, separator, name, shortcut, action flag, Install If), menu sets created, edited, duplicated and deleted on the Custom Menu Sets tab, the file's default set chosen, a file's menu sets show in Browse / Find / Preview, and Tools › Custom Menus switches the window's set | the chosen action step is not kept (🔸), items cannot be moved, shortcuts are letters and digits only; the standard menus, their items and the names made (« Edition Copie », « Nouveau jeu de menus », « Sans titre ») are FileMaker French's in the English interface too (🔸 the English names were not observed) |

### Output

| Capability | Status | Where in the UI | Gap |
|------------|:------:|-----------------|-----|
| Preview mode | ✅ | View › Preview Mode | |
| Print | 🟡 | File › Print… (Browse, Preview) | BaseCraft's PDF handed to the OS viewer; its Print dialog picks records being browsed / current / blank and the first page number; printer and copies are the OS viewer's; a Print step's stored paper and orientation are used; greyed in Find and Layout mode (what FileMaker prints there is not specified) |
| Page setup (paper size, orientation) | 🟡 | File › Print Setup…, Preview toolbar | paper (A4, Letter, Legal, A3, A5) and orientation for Preview, Print and PDF; also set by the Print Setup step's stored setup; kept while the file is open, not saved in it; no printer choice or scale |
| Save records as PDF or Excel | ✅ | File › Save/Send Records As | |
| Save a copy as XML | ✅ | Tools › Save a Copy as XML… | |
| Snapshot links, send mail or link | 🟡 | File › Save/Send Records As › Snapshot Link…, File › Send › Mail…, File › Open… | a `.fmpsl` of the found set (Browse, Layout, Preview mode) and opening one in a new window with that found set, layout, view, sort and toolbar; Mail… builds `mailto:` URLs for the mail client (typed text or a field's values, one mail or one per record); no SMTP, no attachments, no current-record-only snapshot; Send › Link… greyed (not observed) |
| Database Design Report | 🟡 | Tools › Database Design Report… | HTML (overview, frameset, navigation, detail page with FileMaker's anchors) or XML (UTF-16 summary and `<file>_fmp12.xml`) for the open full-access files; the report leaves out the options the spec does not detail (field option attributes, privilege set options, layout options, theme styles) |

### Other

| Capability | Status | Where in the UI | Gap |
|------------|:------:|-----------------|-----|
| Several windows: new, hide, show, tile, cascade, pick | ✅ | Window menu | Bring All to Front does nothing (🔸 in APP-13) |
| Preferences | ✅ | Edit › Preferences… | « Add newly defined fields to current layout » is stored only (APP-03 §5): new fields are placed with the Field tool |
| French or English interface | ✅ | Edit › Preferences… › Language | |
| Add-ons: install, create | ✅ | Tools › Add-ons…, Tools › Create Add-on… | |
| Help pages, About box | 🟡 | Help menu, F1 | BaseCraft Help (F1), Product Documentation and Send Feedback open BaseCraft's repository pages; About BaseCraft shows the name, version, system and licence (closed with Escape or a click outside: it has no close button); Keyboard Shortcuts, Learning Resources and Check for Updates stay greyed (no page, no update check) |
| Web version | 🟡 | the browser build | Save downloads the file; web viewers are sandboxed iframes |

## QA 2026-12-15

About twenty features went in on 13–14 December, built from specifications and checked
by unit tests. `journey2_tests.rs` now walks each one through the UI (13 journeys),
and the real application was driven once through UI Automation (menus and dialogs of
those features, Browse and Layout mode): no panic.

Bugs found and fixed, each with its journey as regression test:

* **Format menu on a selection did nothing with the mouse** (Style, Size, Text Color,
  Other Color…): opening the menu takes the keyboard from the field, which then keeps
  only its insertion point; the command ran on an empty selection. The selection seen
  before the menu opened is used now (and kept by the Other Color dialog).
* **Other Color… grew every frame**: a vertical separator in an auto-sized window made
  it taller at each repaint, so its buttons slid away from the pointer.
* **A click on the layout outside every field did not commit the record** (FileMaker
  commits it; the record stayed open and unwritten until another action).
* **Popover buttons had no accessible name in Browse mode** (screen readers, UI tests),
  as buttons once had.

Test seams added: DDR, Snapshot Link, Export Field Contents and File › Open take the
tests' answer instead of opening the OS file dialog.

Left (not bugs, or not fixed here):

* Custom menus: French standard menu and command names in the English interface
  (🔸 English names not observed, see the Custom menus row).
* Insert › Field/Control with no point clicked first puts the field at x 20 and its
  label left of it, at a negative x, off the layout (🔸 placement without a point).
* Inserted objects (Graphic Object, Popover Button, Button Bar) all land at the same
  place when nothing was clicked: a user must move each before inserting the next.
* About BaseCraft has no close button (Escape or a click outside closes it).
* ~~The colour swatches of « Color » (Other Color…) have no accessible names~~ fixed: the
  swatches, colour field and number boxes are named, and so are the controls of the
  Inspector (each kind of object, four tabs) and the Layout-mode toolbars.
* In the real application, the buttons of dialogs in their own OS window were not
  found through UI Automation (their AccessKit tree); the main window's were.

## QA 2026-12-15, round 2

`journey3_tests.rs` walks the older core features as a user does (14 journeys), and
the real application was driven once through UI Automation (Create › Blank, two tables
and a relationship in Manage Database, fields dragged onto the layout, a portal, records
and portal rows, a find, a sort, an export): no panic.

Bugs found and fixed, each with its journey as regression test:

* **A custom validation message could not be saved**: Field Options compiled the typed
  message as a formula; OK failed with « La table indiquée est introuvable. » (French in
  the English interface). The box holds text now (a message made by a calculation in
  FileMaker is kept as its formula).
* **Find criteria were read in US formats**: in a D/M/Y file (every Create › Blank file)
  `15/1/1990` was refused and `1/2/2005` meant 2 January. Criteria and values are read
  in the active locale (LOC-01 §2.4.1). The refusal's alert was fmfind's French text
  with the field's id; it is in the interface's language, naming the field.
* **Import Field Mapping**: a click on an arrow's caption (« Import », « = ») did not
  cycle it, a click on the action's caption (« Add ») did not open its menu.
* **Layout mode, Text tool**: a click made « Text » but typing did nothing (the editor
  looked the new object up in the frame's old copy of the layout and stopped).
* **Part Definition's check boxes did nothing** (page break before / after, restart page
  numbers, break across pages): WPF check boxes never reported a change.
* **Dragging inside a slide control** took its front panel out of the control (the
  control was left with two panels, the third loose on the layout).
* **New Record entered no field**: what a user typed after Ctrl+N went nowhere (found
  in the real application).
* **Manage Security in English**: the built-in sets of a file made by FileMaker French
  showed « [Accès intégral] », « [Accès en lecture seule] »; the Records choices and the
  no-password alert were French only. A click on « New » under the accounts did nothing
  (its caption took it).
* **Accessibility names**: the close box of in-page windows (browser build), Browse
  mode's tabs and slide-control dots, and Preview's text (« Page {{1015}} » instead of
  « Page 2 ») were unnamed or misnamed.

Test seams added: Import, Export, Save as Excel / PDF, Save a Copy As and Recover take
the tests' file instead of the OS dialog; Browse mode's layout origin for the tests.

Left (not bugs, or not fixed here):

* « Add newly defined fields to current layout » is stored only (APP-03 §5).
* Import's target menu has the current table and « New Table », not the file's other tables.
* The Portal tool's setup has no sort or filter (Format › Portal Setup… has them).
* Manage Database's Options column shows no validation (only indexing, auto-enter).
* Show All Records unsorts (FND-05 §2.4 says creation order); « sorting keeps after
  Show All » is not FileMaker's behaviour there.
* Under system formats an impossible date (`30/2/1992`) is kept as typed, no alert
  (as observed, V64–V69).
* A pattern criterion matches whole words (`*e` finds words ending in e, FND-02).
* A drop-down list is a pick list without typing (FileMaker lets the user type).
* Strict data type and « On commit » serials are inert in Field Options (not written).
* Table view column widths are not kept in the file.
* Sort / Export's source menu reads `Current Layout (“  Name ”)` with FileMaker
  French's spaces in English too; Export's « Output file character set: » is cut.
* An empty portal creation row has no visual cue in Browse mode.
* In the real application the dialogs in their own OS window (Manage Database, Sort,
  Export…) have no UI Automation tree; they were driven by position.

## Sweep 2026-12-15, batch 2

What a user now meets, from the analyst's sweep answers:

* **Create › Blank** with a name such as « 2024 Sales #1 »: a table and a layout named
  « Table » (5 standard fields). Manage Database opens on Fields in a fresh file, then on
  the tab it was last left on (OK or Cancel).
* **Value lists**: a second Duplicate of `vl` is `vl Copie2`; Delete removes a list at once.
* **Custom menus**: new empty menus are `Sans titre`, `Sans titre 2`; Update stays greyed.
* **Containers**: Transfer Data… greyed on a local file.
* **Scripts**: Open Manage Database / Value Lists / Data Sources / Containers wait for the
  dialog and go on with error 0 after Cancel; Open Manage Layouts does not wait; Re-Login
  cancelled gives 1. With error capture off, Perform Script of a missing script shows
  « Ce script n'existe pas ou a été supprimé. » then the « Continuer l'exécution du script ? »
  question (Cancel halts), Set Field into a calculation field « … n'est pas modifiable. »;
  a validation error 503 shows nothing. `Get ( ScriptResult )` keeps its value after a
  sub-script without Exit Script.
* **Kept across restarts** (preferences): Layout mode's Page Breaks, Rulers and Grid,
  Browse mode's Ruler, a Clear Recent Finds (by file path). Find/Replace keeps its texts
  for the session only, and Match Case / Whole Word are off at each opening.
* **Layout mode**: New Layout/Report uses the file's default theme; a selected part goes
  with the Delete key (a part holding objects asks « Souhaitez-vous supprimer cet élément
  et tout ce qu'il contient ? »), Cut and Clear leave it.
* **Portals**: a new portal's setup has every option off (deletion too); Ctrl+E in a
  row of a portal that does not allow deletion asks about the whole parent record.

## Top gaps

1. ~~No text formatting from the menus~~: done in Browse mode (APP-11), with the formatting bar; Layout mode still uses the Inspector.
2. ~~No Print Setup~~: done (paper and orientation; not saved in the file).
3. ~~No whole-record copy~~: done (Edit › Copy with no field active).
4. ~~No Find Again / Replace & Find Again~~: done (APP-12).
5. ~~Merge Field…, Insert › Picture… and Insert › Field/Control greyed in Layout mode~~:
   done, with Format › Set Script Triggers….
6. **Partial Manage dialogs**: External Data Sources (ODBC sources not saved, no Import, Replace, Relookup or Delete All on another file's table), Containers
   (Transfer Data greyed), Custom Menus (no item moves, an item's action step not kept); Manage Themes done (LAY-04 v1.3).

The full ranked list is [GAPS.md](GAPS.md).
