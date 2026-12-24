# Coverage of FileMaker Pro 26

This audit compares the inventories of FileMaker Pro 26 under [docs/reference/](reference/)
(names and ids only) with what BaseCraft does today. It is an audit only: no gap below has
been filled. Every count is asserted by a test, so a change to the code or to a list fails a
test until this page and the test are updated together.

* **Implemented**: BaseCraft does what FileMaker does (checked against FileMaker where the
  test or the oracle says so).
* **Partial**: present, but stubbed, approximate, or ignoring some options.
* **Missing**: not done. Script steps that return FileMaker's own desktop error by design
  (AI, server, plug-ins, iOS) have their own column.

| Category | Reference | Total | Implemented | Partial | Missing | Test |
|----------|-----------|------:|------------:|--------:|--------:|------|
| Calculation functions | [functions.txt](reference/functions.txt) | 236 | 220 | 16 | 0 | `cargo test -p calc registry_coverage -- --nocapture` |
| `Get()` flags | [get_functions.txt](reference/get_functions.txt) | 138 | 135 | 3 | 0 | `cargo test -p script get_coverage -- --nocapture` |
| Script steps | [script_steps.txt](reference/script_steps.txt) | 222 | 162 | 15 | 0 (+45 desktop error) | `cargo test -p script step_coverage -- --nocapture` |
| Script triggers | [script_triggers.txt](reference/script_triggers.txt) | 26 | 22 | 0 | 4 | `cargo test -p basecraft trigger_coverage -- --nocapture` |
| Layout object kinds | [layout_objects.txt](reference/layout_objects.txt) | 19 | 15 | 4 | 0 | `cargo test -p basecraft layout_object_coverage -- --nocapture` |
| Field control styles | [control_styles.txt](reference/control_styles.txt) | 7 | 5 | 2 | 0 | `cargo test -p basecraft control_style_coverage -- --nocapture` |
| Error codes | [error_codes.txt](reference/error_codes.txt) | 300 | 63 raised | — | 237 never raised | `cargo test -p basecraft error_code_coverage -- --nocapture` |

Not inventoried: script step options (each step's parameters are covered step by step in
FORMAT.md §8 and PROGRESS.md M5), and File Options / Preferences (FileMaker 26 draws those
dialogs from compiled WPF resources, which have no plain list of settings).
Container storage (Field Options › Storage) is not a counted list either: embedded, open
external and secure external storage (with or without fewer folders, with or without
encryption at rest) are read and written as FileMaker writes them (FORMAT.md §13); only
open-storage folder calculations and base directories other than the first are not.

## How each list was made

* **Functions, `Get()` flags**: extracted from DBEngine.dll's strings in an earlier round
  (234 lines, `Status` twice, so 233 functions; DatabaseNames and WindowNames, written without
  parentheses, added later (SCH-05): 236 lines; 138 flags after the `Get ( flag )` header).
* **Script steps**: the reverse oracle (`tools/oracle/step_ids.py`): every step id of a
  template copy overwritten with 0…365 and the file exported as XML by FileMaker 26.
* **Script triggers**: the 26 trigger names in DBEngine.dll's string table (it also lists
  OnTimer and OnCallbackScript, which are not trigger events); ids from `fmp12::triggers`,
  decoded by setting each trigger in FileMaker 26. The test checks that both agree.
* **Layout object kinds, control styles**: the object and control style names in
  DBEngine.dll's string table; kinds and ids from FORMAT.md §10 (Concealed Edit Box: edit
  box flag 0x200000, found by setting bits in a copy and opening it in FileMaker 26).
* **Error codes**: the code column of Claris's public error code page, cross-checked
  against the English error messages DBEngine.dll carries (numbers only; the reserved
  range 5000–5499 left out).

The resource tables were read with REA's PE resource inspector (FMRSRC.dll) and a plain
string scan of DBEngine.dll, FMEngine.dll, ClientUI.dll and Support.dll; no code was
decompiled.

## Top gaps by likely user impact

1. **ExecuteSQL / ExecuteSQLe** run on the clean-room `cal01::sql` (CAL-41a/b, checked
   against FileMaker 26): joins, subqueries (correlated too), UNION, the functions, FQL
   errors, `alias.*`, text `+` / `-` and the FileMaker_Tables / Fields / BaseTables /
   BaseTableFields / ValueLists system tables; ModCount is 0 (what it counts is unknown).
2. **Checkbox sets and radio button sets**: their columns are not checked against
   FileMaker's (PROGRESS.md M4). In a new file (BaseCraft's plain theme) FileMaker 26
   draws the five field controls the designer places (FORMAT.md §14, New files).
3. **`Get()` flags a local solution still misses**: PersistentID (error 1225 where
   FileMaker answers); RecordModificationCount is written back on save (a record changed
   without a commit counts one); no Caps Lock in ActiveModifierKeys. The other missing
   flags belong to servers, FileMaker Go or plug-ins.
4. **CryptEncrypt / CryptDecrypt** use their own byte layout (not readable by FileMaker).
5. **Web viewers** show their page on Windows, macOS and Linux under X11 or XWayland
   (native webview: WebView2, WKWebView, WebKitGTK 4.1) and in the web
   version (a sandboxed `<iframe>` over the canvas: scripts and forms only, no same origin,
   no popups or top navigation), in the main window, and on Windows in the other OS
   windows too (the file's other windows, other files' windows; made in the window's
   first frame). On Windows menus and dialogs move the webviews out of their window
   rather than hide them: WebView2 never finishes making a webview while another is being made
   visible again. A placeholder box elsewhere: Linux when BaseCraft's window is a
   Wayland window — wry's child webviews need an X11 parent, `env -u WAYLAND_DISPLAY
   basecraft` runs it on XWayland —, and the other OS windows on macOS and Linux. On Linux the webviews are untested on a real
   desktop 🔸. A partly scrolled-away viewer
   is shrunk, not clipped, and viewers are hidden while a menu or modal dialog is open. In
   the web version the browser's cross-origin rules apply: the `FileMaker.PerformScript`
   bridge and Perform JavaScript in Web Viewer work only for `data:text/html` pages (the
   bridge is written into the page); other sites get no bridge, Perform JavaScript, Back
   and Forward do nothing there, Flush Web Viewer Cookies does nothing, sites that refuse
   framing (`X-Frame-Options`, CSP `frame-ancestors`) stay blank, and pages have no cookies
   or storage of their own (opaque origin). Set Web Viewer's action codes and Perform JavaScript's parameter layout are confirmed in FileMaker;
   PerformScriptWithOption ignores its option (every call waits for the running script).
6. **Steps FileMaker runs on Windows that BaseCraft refuses**: the dialogs BaseCraft does
   not have: Open Manage Database, Manage Value
   Lists, Manage Layouts, Manage Data Sources, Manage Containers, Manage Themes, File
   Options, Sharing (error 9 without full access, else 3), Open Help, Edit Saved Finds,
   Hosts, Upload to Host, Favorites, Starter Solution (3). Open Script Workspace, Open
   Settings and Open Find/Replace open BaseCraft's own. Insert from URL, Save a Copy
   as XML, Save Records as JSONL and Execute FileMaker Data API run on the desktop build
   (partial, below) and still return 3 in the web build.

## Calculation functions: partial (16)

Left to `Context::host_function`, which no BaseCraft host answers (error 3, "not
available", or empty text where FileMaker gives that on a desktop): GetLiveText,
GetLiveTextAsJSON (iOS features); GetTextFromPDF (no PDF text extractor in the build); GetEmbedding,
GetTokenCount, ComputeModel, PredictFromModel, GetModelAttributes, GetRAGSpaceInfo (AI
models).

Answered by the script engine (`script::hostfns`, in scripts and the Data Viewer):
GetPersistentData and ListPersistentDataIDs read Configure Persistent Data's entries (name
and instance id, the value's type kept, IDs in creation order, "?" when missing; kept in
memory for the session, not saved in the file). GetThumbnail (computed by calc, so in
every calculation) scales PNG, JPEG and BMP pictures down to fit, proportions kept, never
enlarged; a GIF comes back unscaled, a file path empty.

Short of FileMaker: CryptEncrypt, CryptDecrypt, CryptEncryptBase64, CryptDecryptBase64 (own
byte layout; CAL-19 v1.4's behaviours hold: random, at least 73 bytes, `?` for a wrong key,
`Pw==` for an empty key, empty in and out); ExecuteSQL, ExecuteSQLe (ModCount 0: CAL-41b
v1.3 gives no stored form for the schema counts); GetLayoutObjectOwnerInfo (layout object
UUIDs are not decoded: every id gets CAL-21's not-found JSON).

Now complete: the styled-text functions (TextColor, TextStyleAdd, …) keep their runs in
calculations and in fields a styled result is stored into (APP-11 runs; the styles and fonts
APP-11 gives no stored form are kept in memory, CAL-11 v1.2 §2.8, and lost when the file is
saved and opened again); GetAddonInfo gives CAL-21's not-found answer (no
add-ons); GetLayoutObjectAttribute answers in scripts, the Data Viewer and layout
calculations (the front window as last drawn), rotation from LAY-06 (the window's chrome is
taken to sit above the content; the front tab panel is the stored one; a graphic's source
and a chart's content are empty, a web viewer's content is its page's HTML once loaded
(desktop app); `content` is the value's text, not its display format; `name` is empty).

Missing: none.

## `Get()` flags

ApplicationVersion answers "Pro 26.0.1", the FileMaker Pro release BaseCraft is checked
against (PROGRESS.md M2). Flags that need a server answer FileMaker's value for a local
file (HostName = the computer's name, MultiUserState 0, UserCount 1). FileName, FilePath,
FileSize, QuickFindText, WindowContentWidth/Height, ScreenWidth/Height and
ScreenScaleFactor come from the app (`script::HostInfo`; the coverage test fills it as the
app does). CurrentDate, CurrentTime, CurrentTimestamp and CurrentHostTimestamp are the
computer's local time (Windows' `ActiveTimeBias`, `date +%z` elsewhere, the JavaScript
`Date` offset in the browser); the UTC milli- and microseconds stay UTC. SystemLanguage is
`LANG` / `LC_ALL` or the OS's language (English in the browser). LastErrorDetail gives
Revert Transaction's custom message, else the failing script, step and line of a
transaction that fails or reverts; Claris's other cases (ODBC, SSL, cURL, plug-ins, locked
records) do not arise in BaseCraft. RecordAccess and LayoutAccess come from the privilege
set. EncryptionState follows Claris' help page ("0 if the database is not encrypted", "1
and the shared ID as a return delimited list if the database is encrypted"): 0 for a plain
file, `1¶<shared id>` for a file opened with encryption at rest (not checked against
FileMaker itself).

Encryption at rest: File › Save an Encrypted Copy… asks for what Developer Utilities' "Enable
Database Encryption" asks (shared ID of 1 to 32 characters, encryption password, hint, Keep
Open Storage) and writes the copy with `fmp12::ear` (AES-256, as FMDeveloperTool
`--enableEncryption`). FileMaker Pro has no such Save a Copy As type (Claris: encryption is
done in Tools › Developer Utilities); BaseCraft has no Developer Utilities, so the File menu
holds it. FileMaker Server 26's FMDeveloperTool opens a copy written this way with its
password (`FMS_EAR=… tools/oracle/fms_check.sh`: consistency check without problems, Save as
XML) and refuses a wrong one ("Encryption key not correct"). Containers kept outside are
carried over as FMDeveloperTool does (FORMAT.md §13, "Encrypted copies"): secure storage gets
new AES-256 keys and moves to its new folder, open storage (and its fields) moves into secure
storage unless Keep Open Storage (with it, open files stay in their folder, where
FMDeveloperTool stores every container of the field anew in the folder its folder calculation
gives, which BaseCraft does not evaluate), and the copy's `Files/` folder is written next to it; Save a
Copy Without Encryption does the reverse for secure storage. A container whose file cannot be
read refuses the copy ("Container file not found"), where FMDeveloperTool writes the copy and
reports error 853. The copy's base directory keeps the original's path (`Files/<name>/`).
**AES-128** is not done: header byte 48 (cipher) is `2` = AES-256 in every file seen;
FileMaker's code names a value `1` = AES-128, but no FileMaker tool writes it (FMDeveloperTool
`--enableEncryption` has no cipher option, Claris' help names no key size) and the AES-128
page layout (key bytes taken from the PBKDF2 output, IV and MAC) is not known; without a file
to check against, BaseCraft refuses cipher 1 with "unsupported encryption" rather than guess.

RecordOpenState and RecordOpenCount see a record a script opened, and the app's record
being edited when a script starts (an OnRecordCommit script sees it open: 1 new, 2
modified).

The active-field flags (ActiveFieldName, ActiveFieldTableName, ActiveFieldContents,
ActiveRepetitionNumber, ActiveLayoutObjectName, the selection) follow the field the user is
in, in scripts and layout calculations, else the field a script entered.

Partial (3): ModifiedFields (only a record a script opened; CAL-33 v1.2: the fields set, even
to their own value, in field-id order, with their dependent stored calculations, no
globals); ActiveModifierKeys (no Caps Lock: egui does not report its locked state);
RecordModificationCount (the file's record key 252, then one per commit of an existing
record a step wrote to or that changed, in the app or a script, and one per record Replace
Field Contents writes, even unchanged, none for a global (CAL-33 v1.2 §2.4); written back
on save, where a record changed without such a commit (Relookup, imports) counts one). LastErrorDetail is set by Revert Transaction, a
failed transaction, Insert from URL and Execute FileMaker Data API.

PageNumber is the page being previewed, printed or saved as PDF, 0 otherwise; PageCount
is the page count while printing or saving as PDF, empty otherwise (Preview included, as
Claris documents it: "the total page count in the current print job while it's
printing"; not checked against FileMaker). Both reach calculations (a footer field
`"Page " & Get ( PageNumber )`) and the `{{Symbol}}` text of layouts (below).

FileLocaleElements and SystemLocaleElements give the LOC-01 elements of the preset nearest
the file's language (French, German, Japanese, else en-US; the file's own elements are not
read yet), the system locale being fr-FR (the OS regional settings are not read); the file's
Data entry choice sets UseSystemFormatsState on opening, then Set Use System Formats changes it.

The window geometry, content and screen sizes, modifier keys, network addresses and the
active field, object and portal row (CAL-32, CAL-34, CAL-37) are cal01's `Get` table with the
window as its host (`crates/script/src/host_gets.rs`).

WindowStyle, WindowUUID (32 upper-case hex digits, stable per window), WindowDesktopHeight
and WindowDesktopWidth (the window's screen) and AllowFormattingBarState (1) come from the
window too; CustomMenuSetName from the installed menu set in scripts. CacheFileName,
CacheFilePath, SystemStorageAvailable and SystemIPAddress are read locally; the host flags
(HostIPAddress, HostApplicationVersion, NetworkType, ConnectionAttributes) are empty, as
FileMaker gives them for a local file (CAL-38).

Answered with cal01's default (empty, or cal01's value where FileMaker gives the host's):
PrinterName (BaseCraft names no printer), SystemAppearance, DocumentsPathListing,
OpenDataFileInfo, InstalledFMPluginsAsJSON, PersistentID, TriggerGestureInfo,
SessionIdentifier, LastStepTokensUsed, AccountPasswordDaysRemaining.

## Script steps

Partial (15): 37 Save a
Copy as (the stored path in the file's folder is used; the copy, compacted copy, clone and
self-contained copy are `fmstore::copies::save_copy`'s; a self-contained copy still writes
external container data next to it; "Automatically open" and "Create email" are ignored);
42 Print Setup (BaseCraft's Print Setup dialog unless "no dialog"; its stored paper and orientation are restored, not a scale); 43 Print (no print dialog of
its own; of its stored options the page numbering, range, paper and orientation, see "Printing" below); 56 Insert Picture, 131 Insert File (a stored file is read with no
picker; "store only a reference" keeps the path and the data; Insert File's storage and
compression dialog options are not applied; Insert Picture goes to the active container,
3 otherwise, SCR-24 §2.4); 132 Export Field Contents (a stored file is written with no
dialog: a container's file byte for byte, or the text as UTF-16LE with a BOM and ¶ as CR,
800 for a missing folder, SCR-24 §2.5; "automatically open" and "create email" ignored);
63 Send Mail (`mailto:` only, no SMTP); 84 Set Multi-User (does nothing: SCR-17 gives only
its code); 175 Perform JavaScript in Web Viewer (error 3 where there are no webviews, 116
without the web viewer; its XML per SCR-25 §2.2; JavaScript in a real web viewer is not
specified); 209 Set Dictionary (no main dictionaries ship with BaseCraft; none given: 5);
237 Flush Web Viewer Cookies (desktop app only).

Done since the last audit (SCR-24, SCR-25): 169 Close Popover closes the open popover; 152
Save Records as Snapshot Link writes APP-15 §2.3.2's `.fmpsl`; 95 Recover File without
dialog writes `<name> Récupéré.fmp12` and `Recuperer.log` (`fmstore::recover`); 224 Execute
URL, 239 Validate Scripts (4) and 157 Install Plug-In File (1551) give FileMaker's codes;
the XML trees of 56, 95, 132, 152, 175, 203 and 225 paste and copy.

Done since the last audit (GAPS C19, C21–C23, C26, C27, C29–C31, D8): the Open Menu Item
steps open BaseCraft's dialogs (38, 112, 114, 140, 151, 156, 165; 183 and 184 the Launch
Center; SCR-20), the Spelling steps the spelling dialogs (18, 19, 20, 106, 107, 108, 109;
SCR-12, LOC-03), 115 Allow Formatting Bar hides View › Formatting Bar when off; 35 / 36
Import and Export Records read the stored file type (key `86`, IO-01 v1.1 §2.6), the stored
field names row, folder and XML sources with no dialog, and write Windows, DOS and Mac text
in their own encodings; 128 Perform Find/Replace's « within current field »; 207 Revert
Transaction's options as REC-07 v1.4 §2.6 stores them; 146 Set Web Viewer's unknown actions
as Reset (NET-05 §2.3); 81 Scroll Window and 120 Arrange All Windows (SCR-16 v1.3 §2.5);
138 Re-Login's login dialog (SEC-01 §2.3); 94 Set Use System Formats (LOC-01 §2.3: the
display and data entry formats follow the state).

Desktop build only (the web build returns 3; `crates/script/src/net.rs` and `net/`): 160
Insert from URL (in the app the request runs on its own thread and the script waits, the
window staying responsive; the CLI and MCP wait in the step; NET-03 through
`fmstore::urlfetch` (v1.1): http, https and `file:`; ftp, sftp, ldap 1631, smb 1630,
other schemes 5; the default headers `User-Agent: FileMaker/26.0`, `Accept: */*`,
`Accept-Encoding: deflate, gzip`; the cURL options `-X`, `-H`, `-d` (`@$var` without
CR / LF), `--data-binary`, `--data-raw`, `--data-urlencode`, `-F`/`--form`, `-u` (basic),
`-A`, `-I`, `-D $var`, `-L`, `-m`, `-f`/`--fail`, `-S`, and, kept from before,
`--data-ascii`, `-b`, `-e`, `--connect-timeout`, `-k`, `-o`, `--upload-file $var`,
`--FM-return-container-variable`; other options are ignored; errors per NET-03 §2.5:
404 / 500 0 with the body, 401 1627 with the body, `-S` alone on an HTTP error 1631
with the body, `--fail` 1631, a redirect not followed or an empty body 10, a timeout
1629, a refused connection 1631, a binary reply into text 507 (an undecodable `text/…`
body 17), a space with « do not encode » 1630, detail only with `-S`; "With dialog"
shows no dialog); 203 Execute FileMaker Data API (SCR-25 §2.1: the reply in FileMaker's key order; read with
query, omit, related criteria, sort, offset, limit, `layout.response`, portals; metaData of
the layout's fields; create, update, duplicate, delete; `modId` the modification count;
dates `MM/DD/YYYY`; not done: `portalData` written to a portal, a `modId` mismatch,
`prohibitmode`; the request read as parameter 0); 225 Save Records as JSONL (both
formats; nothing to save from: 10; the plain format's predefined system prompt is not
documented, so no system message is written; the Table option, bit `0x100`, uses the
occurrence at [128] key 17); 3 Save a Copy as XML (`fmstore::xmlcopy`, IO-07 v1.2: the 17 structure catalogues and the metadata, calculation texts decompiled; security content left out).

FileMaker's desktop error by design (45): `script::UNSUPPORTED` and the steps of D8 / D9 in
[GAPS.md](GAPS.md); the list printed by `cargo test -p script step_coverage -- --nocapture`.

## Script triggers: never fired (4)

8 OnObjectAVPlayerChange, 112 OnGestureTap, 113 OnExternalCommandReceived,
206 OnFileAVPlayerChange: their events do not happen on a desktop client (the AVPlayer
steps play media on FileMaker Go only, and gestures and lock-screen or remote commands
are FileMaker Go's), so there is nothing to fire them on.

Fired (22): OnObjectEnter, OnObjectExit, OnObjectModify, OnObjectSave, OnObjectKeystroke,
OnObjectValidate, OnPanelSwitch, OnLayoutEnter, OnLayoutKeystroke, OnRecordLoad,
OnRecordCommit, OnRecordRevert, OnModeEnter, OnModeExit, OnLayoutExit, OnViewChange,
OnLayoutSizeChange, OnFirstWindowOpen, OnLastWindowClose, OnWindowOpen, OnWindowClose,
OnWindowTransaction. The "pre" ones (OnObjectValidate, OnObjectKeystroke,
OnLayoutKeystroke, OnRecordCommit, OnRecordRevert, OnModeExit, OnPanelSwitch,
OnWindowClose, OnLastWindowClose, and OnObjectExit) run their script at once, and a False result (Exit
Script) cancels the event; the others are queued. Script steps fire them too
(`crates/script/src/triggers.rs`): pre triggers before the step (False: error 20), post
triggers after it, before the next step. Limits: PROGRESS.md, "More triggers".

## Layout objects and control styles

Partial objects (4): Graphic (PNG, JPEG, BMP pictures drawn in Browse, Preview and PDF; not
GIF, SVG or PDF pictures; no Insert › Picture in Layout mode), Rounded Rectangle
(drawn as read; no tool makes one), Web Viewer (its page in a native webview on Windows,
macOS and Linux under X11, a sandboxed iframe in the web version, a placeholder box with its address elsewhere; Layout mode edits its address and options), Chart (drawn; Chart Setup edits existing charts,
series added and removed; the Chart tool and Insert › Chart… make new ones).
Buttons, button bar segments and popover buttons show their SVG icons in Browse, Layout and
Preview mode and in PDF (`print::svg`: filled and stroked shapes, transforms, `<g>` and
`style` declarations; no gradients, `<use>`, clip paths or dashes), in the icon colour.
Slide controls and popovers: Layout mode edits the dots, their size, swipe, animation and
panel names, and the popover's title bar (the option bits' meaning is assumed, FORMAT.md §10).

Text is drawn in the font the file asks for (theme and local font-family, font-weight,
font-style; the font of each style run, FORMAT.md §10), looked up among the installed fonts
(`print::fonts`, through fontique: Windows, macOS and Linux font folders, user fonts
included) and embedded whole in PDFs (TrueType or OpenType, WinAnsi encoding); a family that
is not installed gets the system's default sans-serif font, as FileMaker substitutes one, and
a family without a bold or italic face is emboldened or slanted. The web build keeps egui's
font, and Helvetica in PDFs; non-Latin text in PDFs is not covered (WinAnsi). Merge fields stored
as references resolve in Browse, Preview and PDF; Layout mode shows the raw reference.

Partial control styles (2): Checkbox Set, Radio Button Set (one checkbox or radio button per
value-list value, in columns, in Browse and Find modes; "Other…" comes last in Browse mode
when "Allow entry of other values" is set and opens a dialog for the values outside the
list; the same `0x1` on both, set in FileMaker 26's Inspector). Pop-up menus and drop-down
lists offer "Other…" and, for a custom value list with "Allow editing", "Edit…". Drop-down Calendar (a month popup, the picked day written in the file's date
format) and Concealed Edit Box (bullets) are implemented.

## Error codes

"Raised" means the number appears in an error position of the calc, engine, script or app
source (a `u32` constant, `Err(n)`, `EvalError::new(n`, a validation rule's code). It is a
heuristic: a `u32` constant that happens to equal a code counts too, and a code computed
elsewhere would be missed.

Raised (62): 0, 1, 3–6, 9, 10, 12, 14, 15, 17, 20, 100–102, 104–106, 112, 116, 200, 201, 212, 217, 300, 400, 401, 500–507, 509, 511, 720, 800, 829, 833, 1200–1209, 1211, 1212, 1214, 1215, 1218, 1223–1225, 1708, 1710.

Never raised (237): -1, 2, 7, 11, 13, 16, 18, 19, 21, 103, 107–111, 113–115, 117–119, 130, 131, 202–211, 214–216, 218, 219, 301–308, 310, 402, 404–410, 412–418, 508, 510, 512, 513, 600–608, 700, 706–708, 711, 714–719, 721–727, 729–736, 738, 801–817, 819–827, 830–832, 850–853, 870–872, 875–879, 882, 883, 885–887, 892, 900, 901, 903, 905, 906, 920–923, 951–960, 1210, 1213, 1216, 1217, 1219–1222, 1300, 1301, 1400–1409, 1413–1415, 1450, 1451, 1501–1507, 1541–1543, 1550, 1552–1559, 1626–1635, 1638, 1700–1707, 1709, 1711–1715. Most belong to features
BaseCraft does not have (hosting, ODBC, plug-ins, email, web, AI, Data API); the ranges that
matter most for local files are 103–119, 202–211, 301–310, 402–418 and 508–513.

## Printing

Print (the step and File › Print…) renders the found set on the current layout to the
same PDF as Save Records as PDF, writes it to BaseCraft's own temporary file
(`basecraft-print-<pid>-<n>.pdf` in the system's temporary folder) and hands that file to
the OS with `std::process::Command` and explicit arguments (no shell parses anything of
the user's; the file name is BaseCraft's):

| | With dialog (File › Print…, the step's default) | Without dialog ("Perform without dialog") |
|---|---|---|
| Windows | `rundll32 url.dll,FileProtocolHandler <file>`: the default PDF viewer opens, the user prints from its Print dialog | `powershell -NoProfile -NonInteractive -Command "Start-Process -FilePath $env:BASECRAFT_PRINT -Verb Print"`, the path in the environment variable: the PDF handler's "print" verb, default printer |
| macOS | `open <file>` (Preview) | `lp <file>` (CUPS), default printer |
| Linux, BSD | `xdg-open <file>` | `lp <file>` |
| Browser | the PDF is downloaded | the same |

When the print verb or `lp` fails (no handler registers "print", no CUPS), the PDF opens in
the viewer instead. Gaps: no print dialog of BaseCraft's own (FileMaker's shows printer,
copies, records being browsed / current record / blank record). File › Print Setup… sets
the open file's paper (A4, Letter, Legal, A3, A5) and orientation, A4 portrait by default,
for Preview, Print and Save Records as PDF; it is not saved into the file. A Print
step's stored paper and orientation are used for its job; its stored printer and copies are not. An
account without the "Allow printing" privilege gets FileMaker's privilege message, and the
File › Print… item is off. Tests never reach the OS.

Symbols in layout text (Preview and PDF): `{{Name}}` shows `Get ( Name )` for any `Get`
flag, the name in any case with nothing else between the braces (Claris, "Inserting the
date, page number, or other variable onto a layout"): `{{PageNumber}}`, `{{PageCount}}`,
`{{CurrentDate}}`, `{{CurrentTime}}`, `{{UserName}}`, `{{RecordNumber}}`, `{{AccountName}}`…;
other text in braces stays as typed. Browse and Find modes do not resolve them yet, and
`{{RecordNumber}}` in a portal row gives the record's number, not the row's. The pre-12
symbols `##`, `//`, `::`, `@@` are not handled: Claris's current help documents only the
`{{…}}` forms, and replacing `//` or `::` in any text would break URLs and field names.

## Import and export

Formats (Claris, "Supported import/export file formats"), as `engine::export` and
`engine::import` handle them; none of the rules below has been compared byte for byte with
a FileMaker export except the HTML table:

| Format | Export | Import |
|---|---|---|
| Comma-separated, tab-separated, Merge | ✅ quotes, VT for returns, GS between repetitions and related values, tabs as spaces; output character set | ✅ character set (a byte order mark wins), custom delimiter |
| Custom-separated | — (FileMaker: import only) | ✅ any one-character delimiter, quoted values as in CSV |
| FMPXMLRESULT XML | ✅ one `DATA` per repetition (MAXREPEAT) and per related record | ✅ METADATA names, one value per `DATA`; an XSL style sheet (a file or an HTTP URL) applied first, its result FMPXMLRESULT (desktop and CLI `--xsl`; `xsl:include` / `xsl:import` not resolved); FMPDSORESULT ✅ (field names from the row elements, repetitions from `DATA`) |
| HTML table | ✅ (repeating fields as a nested table) | — (export only) |
| Excel | ✅ | ✅ |
| dBASE DBF | ✅ DBF III, Claris's limits enforced (an error when two names collide once cut) | ✅ C/N/D/L fields; memo (`.dbt`) ❌ |
| FileMaker Pro | ✅ a new file, one table, field types and repetitions; its layout has no field objects 🔸 | ✅ one source table at a time |
| Folder of files | — | ✅ pictures and movies (Image, File Name, File Path, Image Thumbnail), text files (Text Content, File Name, File Path), enclosed folders, references only; desktop only |
| ODBC | — | ✅ a DSN, user name, password, SQL query; column names as the source field names, NULL as empty, ISO dates, times and timestamps converted; Windows builds (Linux / macOS with the `odbc` feature); the script step's stored DSN, account and query; the query runs off the UI thread (Cancel abandons it); CLI `import --odbc-dsn` |

Character sets: UTF-8, UTF-16 (little endian with a byte order mark on export), Windows ANSI
(code page 1252), Macintosh (Mac OS Roman), ASCII (7-bit; FileMaker's "ASCII (DOS)" is
probably an OEM code page 🔸). "Apply current layout's data formatting" uses the current
layout's field objects' data formats (the first object showing the field); it is dimmed for
DBF and FileMaker Pro. Gaps: Number fields export as stored (FileMaker documents exporting
only their numeric characters), XML dates are imported as written, auto-enter on import is
all-or-nothing, and the Import / Export Records script steps still open the dialogs (their
stored options are not decoded yet: `engine::import::Options` and `engine::export::Options`
are what a decoder fills). An Import Records step with a stored XML source (file, HTTP
request or calculation, with its style sheet) or ODBC source (DSN, account, query text or
calculation; FORMAT.md §8, root key 134) runs without a dialog when its dialog is off, and
opens the XML or ODBC dialog filled with them otherwise; the ODBC flags are not decoded.
