//! Clean-room storage layer for `.fmp12` files.
//!
//! Each module implements one storage specification:
//! - [`header`]: STO-01, the header page (page 0);
//! - [`pages`]: STO-02, the page header, page 1 and the page chain;
//! - [`stream`]: STO-03a, the instruction stream of a page's data area;
//! - [`tree`]: STO-03b, key order, index pages, lookup and tree building;
//! - [`update`]: STO-03c, the layout rules and in-place changes;
//! - [`session`]: STO-05, a session's consistent writes (flag, stamps,
//!   commit in place, close, recovery after an unclean close);
//! - [`text`]: STO-04 v1.1 §2.3–2.4, SCSU text and its storage forms;
//! - [`record`]: STO-04 §2.1, a record's field values;
//! - [`index`]: REC-03a, text index keys, languages and a field's index;
//!   REC-03b, [`index::verify_index`] (diagnostic only); REC-04, number,
//!   date, time and timestamp keys;
//! - [`postings`]: REC-05, record sets (single entry or bitmap chunks),
//!   the counters `10` / `11`, lookup;
//! - [`records`]: REC-01 v1.1, record ids, the existence bitmap, create /
//!   duplicate / delete, `FC` and global values, and REC-03b's writer rule
//!   (an index is updated exactly or dropped);
//! - [`tables`]: SCH-01, the table catalog and create / rename / delete;
//! - [`fields`]: SCH-02, the field catalog, types and repetitions;
//! - [`options`]: SCH-03, field options (auto-enter, validation, storage);
//! - [`occurrences`]: SCH-04 §2.2, §2.5, table occurrences and external
//!   data sources;
//! - [`relations`]: SCH-04 §2.2–2.4, relationships, the derived route /
//!   `FB` / `0E` structures, and related-record resolution;
//! - [`valuelists`]: SCH-06, the value list catalog `21` and
//!   `ValueListItems` / `ValueListNames` / `ValueListIDs`;
//! - [`containers`]: REC-08, container fields, the store `t/1F` and
//!   external files;
//! - [`file_options`]: APP-02, file options and file script triggers
//!   (key `02 18`);
//! - [`fileaccess`]: SEC-06, file access protection (envelope only);
//! - [`customfunctions`]: SCH-07, the custom function catalog `10`;
//! - [`scripts`]: SCR-01 v1.1 (step numbers per SCR-11 §2.6), the script
//!   catalog `11`, stored steps and the SCR-11 navigation steps;
//! - [`charts`]: CHT-01 and CHT-02, chart objects, their calculations and settings
//!   block, and the data series they show;
//! - [`layouts`]: LAY-01 v1.3, the layout catalog `04`, parts and themes;
//!   LAY-02 v1.2, layout objects; LAY-05 v1.1, LAY-06 anchors and tab order;
//! - [`locale_data`]: LAY-03 v1.6 §2.11, the file's AM/PM texts, currency
//!   symbol, names, quarters and long-date separators (key `02 0D`);
//! - [`icons`]: LAY-10, the icon library `1f`, SVG import and icon paths;
//! - [`themes`]: LAY-04 v1.0, the theme catalogue `06`, object styles
//!   (field 5), the font catalogue `19`, saving a custom style;
//! - [`menus`]: SCH-08, custom menus `41`, menu sets `40`, the modelled
//!   menu bar and `Get ( CustomMenuSetName )`;
//! - [`merge`]: LAY-09, merge fields and symbols in text objects;
//! - [`transactions`]: REC-07, transactions and record locks between
//!   windows;
//! - [`found`]: fmfind's record source over a base table (FND-01/04/05);
//! - [`paginate`]: PRN-01 v1.2, a report split into pages (preview), print object pass;
//! - [`pdf`]: PRN-02 v1.0, Save Records as PDF (writer, append, reader,
//!   TrueType subsets);
//! - [`pdfsteps`]: SCR-23 v1.0, the PDF script steps (Create, Open,
//!   Append, Close, Cancel, Print PDF) and the session's PDF in memory;
//! - [`textio`]: IO-01, text export (tab, CSV, merge) and import;
//! - [`odbcimport`]: IO-05, Import Records from ODBC: the error codes,
//!   numbers, the SQL query builder's text, the step's clipboard XML and
//!   its stored form (v1.1);
//! - [`editing`]: SCR-12 / SCR-19, the editing and spelling steps and the
//!   clipboard;
//! - [`triggers`]: SCR-04 §2.5, layout and object script triggers;
//! - [`runtime`]: SCR-02 / SCR-03 / SCR-05 / SCR-10 / SCR-13 / SCR-14 /
//!   SCR-15 / SCR-11, a script interpreter, with APP-02's file triggers
//!   and SCR-04's layout and object triggers.
//! - [`windows`]: CAL-32, a window's style, UUID, bars and content area.
//! - [`copies`]: STO-07, Save a Copy As (copy, compacted, clone).
//! - [`xmlcopy`]: IO-07, Save a Copy as XML (structure).
//! - [`xmlimport`]: IO-03 v1.2 §2.4, the XML reader and FMPXMLRESULT import.
//! - [`savedfinds`]: FND-08, saved and recent finds (`02/5d/10`).
//! - [`recover`]: STO-06, the consistency check, Recover and `Recuperer.log`.
//! - [`urlfetch`]: NET-03, Insert from URL: the request from the step
//!   and its cURL options, the reply as stored, the error codes.
//! - [`webviewer`]: NET-05, the Web Viewer's options, Set Web Viewer, its
//!   pages (`data:` served locally) and the JavaScript bridge.
//! - [`clipboard`]: IO-08, the FileMaker clipboard formats (copy, paste).
//! - [`addons`]: ADD-01, add-on packages (create, install, uninstall);
//!   [`xar`], the `.fmaddon` archive.
//! - [`accounts`]: SEC-01 v1.1, accounts and authentication (reading,
//!   checking, and writing records with their verifier and tag `04`).
//! - [`ear`]: SEC-03, encryption at rest (header, keys, pages).

pub mod accounts;
pub mod accountsteps;
pub mod addons;
pub mod applang;
pub mod charts;
pub mod clipboard;
pub mod containers;
pub mod copies;
pub mod customfunctions;
pub mod ear;
pub mod editing;
pub mod fields;
pub mod file_options;
pub mod fileaccess;
pub mod fmpurl;
pub mod folderimport;
pub mod found;
pub mod header;
pub mod icons;
pub mod index;
mod journal;
pub mod labels;
pub mod layouts;
pub mod locale_data;
pub mod menus;
pub mod merge;
pub mod occurrences;
pub mod odbcimport;
pub mod options;
pub mod pages;
pub mod paginate;
pub mod pdf;
pub mod pdfsteps;
pub mod plugins;
pub mod postings;
pub mod privileges;
pub mod record;
pub mod records;
pub mod recover;
pub mod relations;
pub mod render;
pub mod runtime;
pub mod savedfinds;
pub mod scripts;
pub mod session;
pub mod spelling;
pub mod stream;
pub mod styled;
pub mod tables;
pub mod text;
pub mod textio;
pub mod themes;
pub mod transactions;
pub mod tree;
pub mod triggers;
pub mod undo;
pub mod update;
pub mod urlfetch;
pub mod valuelists;
pub mod webviewer;
pub mod windows;
pub mod xar;
pub mod xlsx;
pub mod xmlcopy;
pub mod xmlimport;
