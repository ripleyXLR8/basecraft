//! IO-08: Copy and Paste of FileMaker objects (custom functions, fields,
//! tables, value lists, scripts, steps, layout objects) in FileMaker's
//! clipboard formats, through `fmstore::clipboard`.
//!
//! The system clipboard ([`SysClip`]): on Windows, Copy writes the
//! registered `Mac-XM??` format (4-byte length + `fmxmlsnippet`, what
//! FileMaker reads) and the snippet's XML as text, and Paste reads those
//! formats first, so BaseCraft and FileMaker exchange objects. Elsewhere
//! (egui only has text) Copy puts the XML there as text. Copy also keeps
//! the format's data in an internal clipboard; Paste falls back to it,
//! or to a snippet pasted as text (Ctrl+V from a text editor).

use std::sync::Mutex;

use eframe::egui;
use fmstore::clipboard::{self as fc, CalcSite, Kind, Pasted, Selection, Target};

/// The last copy: its format's data (length + snippet).
static CLIP: Mutex<Option<Vec<u8>>> = Mutex::new(None);

/// The OS clipboard's FileMaker formats.
pub trait SysClip {
    /// Puts `data` in `kind`'s format and `text` as text on the clipboard,
    /// replacing it. False: not done (the caller puts the text there).
    fn set(&self, kind: Kind, data: &[u8], text: &str) -> bool;
    /// The data of the first `Mac-XM??` format on the clipboard, and
    /// whether the clipboard also has text.
    fn get(&self) -> Option<(Vec<u8>, bool)>;
    /// Whether the clipboard holds anything to paste (text or a
    /// FileMaker format); `None`: not known.
    fn has_content(&self) -> Option<bool> {
        None
    }
    /// Adds `rtf` as Rich Text Format, keeping what the clipboard holds.
    fn add_rtf(&self, _rtf: &str) -> bool {
        false
    }
}

fn rtf_id() -> egui::Id {
    egui::Id::NULL.with("app11_rtf")
}

/// APP-11 §2.5: a field's copied selection as RTF, added to the clipboard
/// next frame, once egui has put the text there (which empties it).
pub fn add_rtf_later(ctx: &egui::Context, rtf: String) {
    let n = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(rtf_id(), (n, rtf)));
}

/// [`add_rtf_later`]'s RTF, from the next frame on.
pub fn flush_rtf(ctx: &egui::Context) {
    let n = ctx.cumulative_pass_nr();
    let Some((at, rtf)) = ctx.data(|d| d.get_temp::<(u64, String)>(rtf_id())) else {
        return;
    };
    if n > at {
        ctx.data_mut(|d| d.remove::<(u64, String)>(rtf_id()));
        sys().add_rtf(&rtf);
    }
}

#[cfg(test)]
thread_local! {
    /// The tests' clipboard content flag (APP-10 C14), per test thread.
    pub static TEST_HAS_CONTENT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// No OS formats: the web build, Linux, macOS, and the tests.
#[cfg(any(not(windows), test))]
pub struct NoOs;

#[cfg(any(not(windows), test))]
impl SysClip for NoOs {
    fn set(&self, _: Kind, _: &[u8], _: &str) -> bool {
        false
    }
    fn get(&self) -> Option<(Vec<u8>, bool)> {
        None
    }
    #[cfg(test)]
    fn has_content(&self) -> Option<bool> {
        Some(TEST_HAS_CONTENT.with(|c| c.get()))
    }
}

/// Windows' clipboard, the formats registered by name.
#[cfg(windows)]
pub struct Os;

#[cfg(windows)]
impl SysClip for Os {
    fn set(&self, kind: Kind, data: &[u8], text: &str) -> bool {
        use clipboard_win::{Clipboard, options::NoClear, raw};
        let Some(f) = raw::register_format(kind.format_name()) else {
            return false;
        };
        let Ok(_open) = Clipboard::new_attempts(10) else {
            return false;
        };
        raw::set(f.get(), data).is_ok() && raw::set_string_with(text, NoClear).is_ok()
    }
    fn get(&self) -> Option<(Vec<u8>, bool)> {
        use clipboard_win::{Clipboard, formats::CF_UNICODETEXT, raw};
        let _open = Clipboard::new_attempts(10).ok()?;
        let f = Kind::ALL
            .iter()
            .filter_map(|k| raw::register_format(k.format_name()))
            .find(|f| raw::is_format_avail(f.get()))?;
        let mut data = Vec::new();
        raw::get_vec(f.get(), &mut data).ok()?;
        Some((data, raw::is_format_avail(CF_UNICODETEXT)))
    }
    fn has_content(&self) -> Option<bool> {
        use clipboard_win::{Clipboard, formats::CF_UNICODETEXT, raw};
        let _open = Clipboard::new_attempts(10).ok()?;
        let fm = Kind::ALL
            .iter()
            .filter_map(|k| raw::register_format(k.format_name()))
            .any(|f| raw::is_format_avail(f.get()));
        Some(fm || raw::is_format_avail(CF_UNICODETEXT))
    }
    fn add_rtf(&self, rtf: &str) -> bool {
        use clipboard_win::{Clipboard, raw};
        let Some(f) = raw::register_format("Rich Text Format") else {
            return false;
        };
        let Ok(_open) = Clipboard::new_attempts(10) else {
            return false;
        };
        let mut data = rtf.as_bytes().to_vec();
        data.push(0);
        raw::set_without_clear(f.get(), &data).is_ok()
    }
}

/// The clipboard the app uses: Windows' outside the tests (which must
/// not depend on, or change, the desktop's clipboard).
fn sys() -> &'static dyn SysClip {
    #[cfg(all(windows, not(test)))]
    return &Os;
    #[cfg(any(not(windows), test))]
    &NoOs
}

/// APP-10 v1.1 §2.7: whether the clipboard holds something to paste;
/// `None` where it cannot be read.
pub fn has_content() -> Option<bool> {
    sys().has_content()
}

/// Copies `sel` of `file` (formulas as `fmp12`'s decompiler
/// writes them) to the internal clipboard, and its XML to the system
/// clipboard as text when `ctx` is given. `Ok(None)`: nothing to copy
/// (IO-08 §2.3).
pub fn copy(
    ctx: Option<&egui::Context>,
    file: &fmp12::File,
    sel: Selection<'_>,
) -> Result<Option<Kind>, String> {
    let names = fmp12::calc::FileNames::load(file).map_err(|e| e.to_string())?;
    let text = |src: &[u8]| script::xmlcopy::calc_text(src, &names);
    let Some((kind, content)) =
        fc::copy(file.bytes(), sel, Some(&text)).map_err(|e| format!("{e:?}"))?
    else {
        return Ok(None);
    };
    let data = fc::encode(kind, &content);
    let xml = fc::snippet(kind, &content);
    // egui's copy_text would replace the clipboard after the frame.
    if !sys().set(kind, &data, &xml)
        && let Some(ctx) = ctx
    {
        ctx.copy_text(xml);
    }
    if let Ok(mut c) = CLIP.lock() {
        *c = Some(data);
    }
    Ok(Some(kind))
}

/// The snippet to paste: the OS clipboard's `Mac-XM??` format when it
/// has one; else `text`, the system clipboard's text pasted with Ctrl+V,
/// when it is one (other text: nothing to paste); without text (Edit ›
/// Paste), the internal clipboard's.
pub fn snippet(text: Option<&str>) -> Option<String> {
    if let Some((data, _)) = sys().get()
        && let Ok((_, xml)) = fc::decode(&data)
    {
        return Some(xml);
    }
    match text {
        Some(t) => t.contains("<fmxmlsnippet").then(|| t.trim().to_string()),
        None => own(),
    }
}

/// The XML of BaseCraft's own last copy.
fn own() -> Option<String> {
    let data = CLIP.lock().ok()?.clone()?;
    fc::decode(&data).ok().map(|(_, xml)| xml)
}

/// Whether formula `src` parses in locale `loc` as FileMaker reads a
/// pasted one (LOC-01 v1.3): where the decimal mark is `,`, a number
/// written with `.` and a `,` between parameters do not. A comment alone
/// (what `fmstore` keeps of one that does not parse) does.
fn parses_in(src: &str, loc: calc::Locale, custom: calc::parser::Custom) -> bool {
    calc::parse_in(src, custom, loc).is_ok()
}

/// Pastes `xml` into the file `bytes` at `target`. Formulas are compiled
/// by the app's compiler (`fmp12::calc`) after being read with the active
/// locale (LOC-01 v1.3: `1,5` in fr-FR); one that does not parse there
/// is kept as a comment `/*…*/` by `fmstore`.
pub fn paste(
    bytes: &mut Vec<u8>,
    xml: &str,
    target: Target,
    db: &engine::Database,
) -> Result<Pasted, String> {
    let names = script::text::Names { db, scripts: &[] };
    let loc = db.active_locale();
    // Custom functions with their parameter counts.
    let custom = |n: &str| {
        db.custom_functions
            .by_name
            .get(&n.to_lowercase())
            .map(|f| f.params.len())
    };
    let compile = |src: &str, site: CalcSite<'_>| -> Option<fmstore::scripts::Calc> {
        if !parses_in(src, loc, &custom) {
            return None;
        }
        let src = calc::parser::delocalize(src, loc);
        let c = match site {
            CalcSite::Field { occurrence, .. } => fmp12::calc::compile(&src, occurrence, &names),
            CalcSite::CustomFunction { params } => {
                fmp12::calc::compile_function(&src, params, &names)
            }
            CalcSite::Step => fmp12::calc::compile(&src, 0, &names),
        };
        let c = c.ok()?;
        Some(fmstore::scripts::Calc {
            source: c.tokens,
            exec: c.compiled,
        })
    };
    let account = db
        .session()
        .map_or("Admin", |s| s.account_name())
        .to_string();
    let who = fmstore::tables::Author {
        user: &account,
        account: &account,
    };
    let storage = fmstore::update::Layout::default();
    fc::paste(bytes, xml, target, Some(&compile), who, storage).map_err(|e| format!("{e:?}"))
}

/// Pastes the clipboard (`text`: what Ctrl+V brought) into the open
/// file's schema (fields of `table`, or tables, custom functions, value
/// lists) and reloads it. `Ok(None)`: nothing to paste.
pub fn paste_schema(
    d: &mut crate::Doc,
    text: Option<&str>,
    target: Target,
) -> Result<Option<Pasted>, String> {
    let Some(xml) = snippet(text) else {
        return Ok(None);
    };
    let mut bytes = d.file.bytes().to_vec();
    let out = paste(&mut bytes, &xml, target, &d.db)?;
    d.db.reload_schema(&mut d.file, bytes)
        .map_err(|e| e.to_string())?;
    Ok(Some(out))
}

/// The file with the layout being edited written in.
fn layout_bytes(ds: &crate::design::Designer, d: &crate::Doc) -> Option<Vec<u8>> {
    let mut layouts = d.db.layouts.clone();
    match layouts.iter_mut().find(|l| l.id == ds.layout.id) {
        Some(l) => *l = ds.layout.clone(),
        None => layouts.push(ds.layout.clone()),
    }
    fmp12::save::save_layouts(&d.file, &layouts).ok()
}

/// Layout mode's Copy: the selected objects as `Mac-XML2` too (the
/// internal object list stays what BaseCraft pastes, every kind of
/// object included).
pub fn copy_layout(ds: &crate::design::Designer, d: &crate::Doc, ctx: Option<&egui::Context>) {
    let Some(ids) = ds.clip_ids().filter(|i| !i.is_empty()) else {
        return;
    };
    if let Some(file) = layout_bytes(ds, d).and_then(|b| d.file.replaced(b).ok()) {
        let sel = Selection::LayoutObjects {
            layout: ds.layout.id,
            ids: &ids,
        };
        let _ = copy(ctx, &file, sel);
    }
}

/// Pastes a `Mac-XML2` snippet onto the layout being edited: the objects
/// `fmstore` creates join it as new objects, selected. The number pasted.
pub fn paste_layout(ds: &mut crate::design::Designer, d: &crate::Doc, xml: &str) -> usize {
    let Some(mut bytes) = layout_bytes(ds, d) else {
        return 0;
    };
    let id = ds.layout.id;
    if paste(&mut bytes, xml, Target::Layout(id), &d.db).is_err() {
        return 0;
    }
    let Some(l) = fmp12::File::from_bytes(bytes)
        .and_then(|f| fmp12::layouts::layouts(&f))
        .ok()
        .and_then(|all| all.into_iter().find(|l| l.id == id))
    else {
        return 0;
    };
    let new: Vec<_> = l
        .objects
        .into_iter()
        .filter(|o| !ds.layout.objects.iter().any(|x| x.id == o.id))
        .collect();
    let n = new.len();
    ds.paste_objects(new, 0.0);
    n
}

/// Layout mode's Paste of a snippet (`text` as for [`snippet`]) that is
/// not BaseCraft's own last copy (FileMaker's, say) through `fmstore`.
/// False: no such snippet (the canvas pastes its own object list).
pub fn paste_foreign(ds: &mut crate::design::Designer, d: &crate::Doc, text: Option<&str>) -> bool {
    match snippet(text) {
        Some(xml) if Some(&xml) != own().as_ref() => {
            paste_layout(ds, d, &xml);
            true
        }
        _ => false,
    }
}

/// Layout mode's Copy and Paste keys, before the canvas's own: Copy also
/// writes `Mac-XML2`; a snippet pasted as text that is not BaseCraft's
/// own copy goes through `fmstore` (texts, fields, rectangles and lines),
/// and the paste is then consumed so the internal clipboard is not
/// pasted too.
pub fn layout_keys(ds: &mut crate::design::Designer, d: &crate::Doc, ctx: &egui::Context) {
    if ds.clip_ids().is_none() {
        return;
    }
    let (copied, pasted) = keys(ctx);
    if copied {
        copy_layout(ds, d, Some(ctx));
    }
    let Some(text) = pasted else { return };
    // BaseCraft's own copy: the canvas pastes its object list.
    if !paste_foreign(ds, d, text.as_deref()) {
        if snippet(text.as_deref()).is_some() {
            return;
        }
        // LAY-09 v1.8 §2.5 (P11): plain text, nothing selected: a new text
        // object (with a selection, the paste is consumed as before).
        if let Some(t) = text.as_deref()
            && !ds.has_selection()
        {
            ds.paste_plain_text(t);
        }
    }
    ctx.input_mut(|i| {
        i.events.retain(|e| match e {
            egui::Event::Paste(_) => false,
            egui::Event::Key { key, modifiers, .. } => !(*key == egui::Key::V && modifiers.command),
            _ => true,
        })
    });
}

/// The Copy, Cut and Paste of this frame when no text field has the
/// focus: (copy, paste with the system clipboard's text). egui sends no
/// Paste when the clipboard has no text, as after FileMaker's Copy: then
/// Ctrl+V's release is the paste (`Some(None)`), when the OS clipboard
/// has a `Mac-XM??` format and no text.
pub fn keys(ctx: &egui::Context) -> (bool, Option<Option<String>>) {
    if ctx.memory(|m| m.focused()).is_some() {
        return (false, None);
    }
    ctx.input(|i| {
        let mut out = (false, None);
        for e in &i.events {
            match e {
                egui::Event::Copy | egui::Event::Cut => out.0 = true,
                egui::Event::Paste(t) => out.1 = Some(Some(t.clone())),
                // ponytail: needs V released before Ctrl; catching the
                // press needs a key hook (`unsafe` or another crate).
                egui::Event::Key {
                    key: egui::Key::V,
                    pressed: false,
                    modifiers,
                    ..
                } if modifiers.command
                    && out.1.is_none()
                    && sys().get().is_some_and(|(_, text)| !text) =>
                {
                    out.1 = Some(None)
                }
                _ => {}
            }
        }
        out
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use fmstore::clipboard::Selection;

    /// The clipboard is one for the process: one test at a time.
    pub(crate) static ONE: Mutex<()> = Mutex::new(());

    /// IO-08 P1/P3: a field copied and pasted into its own table, and a
    /// script copied and pasted into the same file, get « 2 » names;
    /// formulas go through the app's compiler in the active locale.
    #[test]
    fn copy_paste_field_and_script() {
        let _one = ONE.lock();
        let mut app = crate::ui_tests::shop_app();
        let d = app.doc.as_mut().unwrap();
        let t = d.db.tables.iter().find(|t| t.name == "Invoices").unwrap();
        let (tid, size) = (t.id, t.field_by_name("Size").unwrap().id);
        let kind = copy(
            None,
            &d.file,
            Selection::Fields {
                table: tid,
                ids: &[size],
            },
        )
        .unwrap();
        assert_eq!(kind, Some(Kind::Fields));
        let p = paste_schema(d, None, Target::Table(tid)).unwrap().unwrap();
        assert_eq!(p.created.len(), 1, "{p:?}");
        let t = d.db.tables.iter().find(|t| t.id == tid).unwrap();
        assert!(t.field_by_name("Size 2").is_some());
        // Pasting a snippet typed as text: the text wins.
        let xml = "<fmxmlsnippet type=\"FMObjectList\"><CustomFunction id=\"99\" functionArity=\"1\" \
            visible=\"True\" parameters=\"x\" name=\"cf2\"><Calculation><![CDATA[x * 2]]></Calculation>\
            </CustomFunction></fmxmlsnippet>";
        paste_schema(d, Some(xml), Target::File).unwrap().unwrap();
        assert!(d.db.custom_functions.list.iter().any(|f| f.name == "cf2"));
        assert!(
            paste_schema(d, Some("plain text"), Target::File)
                .unwrap()
                .is_none()
        );

        // A script with a Set Variable step, copied then pasted.
        let s = script::text::Names {
            db: &d.db,
            scripts: &[],
        }
        .compile("1 + 2")
        .unwrap();
        let mut sc = fmp12::scripts::Script {
            id: 1,
            name: "S1".into(),
            ..Default::default()
        };
        let mut step = fmp12::scripts::Step::new(fmp12::scripts::id::SET_VARIABLE);
        step.params = fmp12::scripts::StepParams::SetVariable {
            name: "$x".into(),
            value: Some(s),
            repetition: None,
        };
        sc.steps.push(step);
        let mut bytes = fmp12::scripts_save::save_scripts(&d.file, &[sc]).unwrap();
        let file = d.file.replaced(bytes.clone()).unwrap();
        copy(None, &file, Selection::Scripts(&[1]))
            .unwrap()
            .unwrap();
        let xml = snippet(None).unwrap();
        assert!(xml.contains("name=\"S1\""), "{xml}");
        let p = paste(&mut bytes, &xml, Target::File, &d.db).unwrap();
        assert!(p.skipped.is_empty(), "{p:?}");
        let file = fmp12::File::from_bytes(bytes).unwrap();
        let scripts = fmp12::scripts::scripts(&file).unwrap();
        let names: Vec<&str> = scripts.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["S1", "S1 2"]);
        assert_eq!(scripts[1].steps.len(), 1);

        // LOC-01 v1.3: a pasted formula is read with the active locale;
        // one that does not parse there is kept as a comment.
        let bad = match d.db.active_locale().decimal_sep {
            ',' => "1.5 + 0",
            _ => "1,5 + 0",
        };
        let xml = xml.replace("1 + 2", bad);
        let mut bytes = file.bytes().to_vec();
        paste(&mut bytes, &xml, Target::File, &d.db).unwrap();
        let file = fmp12::File::from_bytes(bytes).unwrap();
        let scripts = fmp12::scripts::scripts(&file).unwrap();
        let n = script::text::Names {
            db: &d.db,
            scripts: &scripts,
        };
        let fmp12::scripts::StepParams::SetVariable { value, .. } = &scripts[2].steps[0].params
        else {
            panic!("not Set Variable");
        };
        assert_eq!(n.calc(value.as_ref().unwrap()), format!("/*{bad}*/"));
    }

    /// Layout mode: Copy writes the selected objects as `Mac-XML2`; that
    /// snippet pasted through `fmstore` adds the fields again.
    #[test]
    fn layout_objects() {
        let _one = ONE.lock();
        let app = crate::ui_tests::shop_app();
        let d = app.doc.as_ref().unwrap();
        let mut ds = crate::design::Designer::new(d, app.layout);
        ds.select_all();
        copy_layout(&ds, d, None);
        let xml = snippet(None).unwrap();
        assert!(
            xml.starts_with("<?xml") && xml.contains("LayoutObjectList"),
            "{xml}"
        );
        let fields =
            |ds: &crate::design::Designer| ds.layout.objects.iter().filter(|o| o.kind == 1).count();
        let before = fields(&ds);
        assert!(before >= 3);
        assert!(paste_layout(&mut ds, d, &xml) >= 3);
        assert_eq!(fields(&ds), 2 * before);
    }

    /// LAY-09 v1.4 §2.4, v1.5 §2.5 (P06): a text object pasted as layout
    /// XML without `<TextObj flags="8">` is stored as given, bit 08 clear,
    /// and is drawn literally; with it, `{{NuméroPage}}` is stored as
    /// `{{1015}}`, the bit kept, and prints the page number. Copied back
    /// (P05), it is `<TextObj flags="8">` with the symbol by name; saved,
    /// 7.1 keeps each object's bit.
    #[test]
    fn pasted_page_symbol_follows_the_flag() {
        let _one = ONE.lock();
        let app = crate::ui_tests::shop_app();
        let d = app.doc.as_ref().unwrap();
        let mut ds = crate::design::Designer::new(d, app.layout);
        let to = (ds.layout.table_occurrence & 0xFFF) as u32;
        let mut paste_one = |tag: &str| {
            let xml = format!(
                "<fmxmlsnippet type=\"LayoutObjectList\"><Layout><Object type=\"Text\"><Bounds top=\"0\" left=\"0\" bottom=\"20\" right=\"120\"/><Text><StyledText><Data>S {{{{NuméroPage}}}}</Data></StyledText></Text>{tag}</Object></Layout></fmxmlsnippet>"
            );
            let before: Vec<u64> = ds.layout.objects.iter().map(|o| o.id).collect();
            assert_eq!(paste_layout(&mut ds, d, &xml), 1);
            ds.layout
                .objects
                .iter()
                .find(|o| !before.contains(&o.id))
                .cloned()
                .unwrap()
        };
        let shown = |o: &fmp12::layouts::LayoutObject| {
            let text = o.text.clone().unwrap();
            if !o.live_text() {
                return text;
            }
            calc::functions::set_page(7, Some(9));
            let s = print::symbols(&d.db, &text, to, None, None);
            calc::functions::set_page(0, None);
            s
        };
        for tag in ["", "<TextObj flags=\"0\"/>"] {
            let o = paste_one(tag);
            assert_eq!(o.text.as_deref(), Some("S {{NuméroPage}}"));
            assert_eq!(o.text_flags, Some(0));
            assert_eq!(shown(&o), "S {{NuméroPage}}");
        }
        let live = paste_one("<TextObj flags=\"8\"/>");
        assert_eq!(live.text.as_deref(), Some("S {{1015}}"));
        assert_eq!(live.text_flags, Some(8));
        assert_eq!(shown(&live), "S 7");
        // P05: copied back.
        ds.select([live.id]);
        copy_layout(&ds, d, None);
        let xml = snippet(None).unwrap();
        assert!(xml.contains("<TextObj flags=\"8\">"), "{xml}");
        assert!(xml.contains("S {{NuméroPage}}"), "{xml}");
        // Saved: 7.1 as pasted.
        let f = fmp12::File::from_bytes(layout_bytes(&ds, d).unwrap()).unwrap();
        let saved = fmp12::layouts::layouts(&f)
            .unwrap()
            .into_iter()
            .find(|l| l.id == ds.layout.id)
            .unwrap();
        let mut bits: Vec<_> = saved
            .objects
            .iter()
            .filter_map(|o| Some((o.text.clone()?, o.text_flags?)))
            .filter(|(t, _)| t.starts_with("S {{"))
            .map(|(t, f)| (t, f & 8))
            .collect();
        bits.sort();
        let want = [
            ("S {{1015}}", 8),
            ("S {{NuméroPage}}", 0),
            ("S {{NuméroPage}}", 0),
        ];
        assert_eq!(bits, want.map(|(t, f)| (t.to_string(), f)));
    }

    /// LAY-02 v1.13 §2.11, v1.15 §2.11.1: a field's *Données* options
    /// copied as `<Object>` › `Bounds`, `FieldObj` (seven attributes;
    /// `Name`, `ExtendedAttributes`, `Styles`, `PlaceholderText`, `DDRInfo`),
    /// then pasted back: the same options, Quick Find off included (X40:
    /// paste keeps all of 8.1).
    #[test]
    fn layout_field_options() {
        use fmp12::layouts::field_flags as ff;
        let _one = ONE.lock();
        let app = crate::ui_tests::shop_app();
        let d = app.doc.as_ref().unwrap();
        let mut ds = crate::design::Designer::new(d, app.layout);
        let names = fmp12::calc::FileNames::load(&d.file).unwrap();
        let ph = fmp12::calc::compile("\"ph\"", 0, &names).unwrap().tokens;
        let o = ds.layout.objects.iter_mut().find(|o| o.id == 100).unwrap();
        o.style_raw = fmp12::theme::with_object_type(&o.style_raw, 61);
        o.field_flags = 32;
        o.set_scroll_bar(true);
        o.set_placeholder(Some(ph.clone()));
        o.field_flags |= ff::FO_SELECT_ALL | ff::NO_QUICK_FIND;
        o.input_method = Some(131);
        o.keyboard = Some(5);
        ds.select([100]);
        copy_layout(&ds, d, None);
        let xml = snippet(None).unwrap();
        let flags = 32 | 0x100 | 0x2 | 0x8000 | 0x2_0000;
        let want = format!(
            "<FieldObj numOfReps=\"1\" flags=\"{flags}\" inputMode=\"131\" keyboardType=\"5\" displayType=\"0\" quickFind=\"0\" pictFormat=\"0\">"
        );
        assert!(xml.contains(&want), "{xml}");
        assert!(xml.contains("<PlaceholderText findMode=\"True\">"), "{xml}");
        // The children, in order.
        let at = |tag: &str| xml.find(tag).unwrap_or_else(|| panic!("{tag}: {xml}"));
        let order = [
            "<Bounds ",
            "<FieldObj ",
            "<Name>",
            "<ExtendedAttributes",
            "<Styles>",
            "<FullCSS>",
            "<ThemeName>",
            "<PlaceholderText ",
            "<![CDATA[\"ph\"]]>",
            "<DDRInfo>",
            "<Field name=",
        ];
        assert!(order.windows(2).all(|w| at(w[0]) < at(w[1])), "{xml}");
        let obj = &xml[xml.find("<Object ").unwrap()..];
        assert!(
            !obj.contains("<UUID>") && !obj.contains("<LocalCSS"),
            "{obj}"
        );
        let before: Vec<u64> = ds.layout.objects.iter().map(|o| o.id).collect();
        assert_eq!(paste_layout(&mut ds, d, &xml), 1);
        let n = ds
            .layout
            .objects
            .iter()
            .find(|o| !before.contains(&o.id))
            .unwrap();
        assert_eq!(n.field_flags, flags);
        assert_ne!(n.field_flags & ff::NO_QUICK_FIND, 0);
        assert_eq!((n.input_method, n.keyboard), (Some(131), Some(5)));
        assert_eq!(n.placeholder.as_deref(), Some(&ph[..]));
        let st = fmp12::theme::ObjectStyle::parse(&n.style_raw);
        assert_eq!(st.object_type, 68);
    }

    /// Object 100 copied, its `<FieldObj …>` start tag replaced by `tag`
    /// and `ph` put before `<DDRInfo>`, pasted: the new object and its
    /// copy.
    fn pasted_field(tag: &str, ph: &str) -> (fmp12::layouts::LayoutObject, String) {
        let app = crate::ui_tests::shop_app();
        let d = app.doc.as_ref().unwrap();
        let mut ds = crate::design::Designer::new(d, app.layout);
        ds.select([100]);
        copy_layout(&ds, d, None);
        let xml = snippet(None).unwrap();
        let a = xml.find("<FieldObj ").unwrap();
        let b = a + xml[a..].find('>').unwrap() + 1;
        let xml = format!("{}{tag}{}", &xml[..a], &xml[b..])
            .replace("<DDRInfo>", &format!("{ph}<DDRInfo>"));
        let before: Vec<u64> = ds.layout.objects.iter().map(|o| o.id).collect();
        assert_eq!(paste_layout(&mut ds, d, &xml), 1, "{xml}");
        let n = ds
            .layout
            .objects
            .iter()
            .find(|o| !before.contains(&o.id))
            .unwrap()
            .clone();
        ds.select([n.id]);
        copy_layout(&ds, d, None);
        (n, snippet(None).unwrap())
    }

    /// LAY-02 v1.15 X40: 8.1, 8.4, 8.7 and the placeholder kept; copied
    /// back identical.
    #[test]
    fn x40_paste_keeps_the_options() {
        let _one = ONE.lock();
        let tag = "<FieldObj numOfReps=\"1\" flags=\"131170\" inputMode=\"130\" keyboardType=\"5\" displayType=\"0\" quickFind=\"1\" pictFormat=\"0\">";
        let ph = "<PlaceholderText findMode=\"True\"><Calculation><![CDATA[\"ph\"]]></Calculation></PlaceholderText>";
        let (n, back) = pasted_field(tag, ph);
        assert_eq!(
            (n.field_flags, n.input_method, n.keyboard),
            (131_170, Some(130), Some(5))
        );
        assert!(n.placeholder.is_some());
        assert!(back.contains(tag), "{back}");
        assert!(
            back.contains("<PlaceholderText findMode=\"True\">")
                && back.contains("<![CDATA[\"ph\"]]>"),
            "{back}"
        );
    }

    /// LAY-02 v1.15 X41: the placeholder bits follow `<PlaceholderText>`:
    /// `flags="32"` with `findMode="False"` is 196640; a plain-text
    /// calculation is copied back as CDATA.
    #[test]
    fn x41_placeholder_bits_follow_the_element() {
        let _one = ONE.lock();
        let tag = "<FieldObj flags=\"32\">";
        let ph = "<PlaceholderText findMode=\"False\"><Calculation>\"p2\"</Calculation></PlaceholderText>";
        let (n, back) = pasted_field(tag, ph);
        assert_eq!(n.field_flags, 196_640);
        assert!(!n.placeholder_in_find());
        assert!(
            back.contains("<PlaceholderText findMode=\"False\">")
                && back.contains("<![CDATA[\"p2\"]]>"),
            "{back}"
        );
        // Bits given without the element: dropped.
        let (n, _) = pasted_field("<FieldObj flags=\"196640\">", "");
        assert_eq!(n.field_flags, 32);
    }

    /// LAY-02 v1.19 X47: *Défini par calcul* copied as `CanEntryCalc`, a
    /// child of `Object` after `</FieldObj>`; pasted back, the same
    /// calculation and 8.1 = `0x1000024`.
    #[test]
    fn x47_entry_calc_after_field_obj() {
        use fmstore::layouts::FieldEntry;
        let _one = ONE.lock();
        let app = crate::ui_tests::shop_app();
        let d = app.doc.as_ref().unwrap();
        let mut ds = crate::design::Designer::new(d, app.layout);
        let names = fmp12::calc::FileNames::load(&d.file).unwrap();
        let e = fmp12::calc::compile("$$e = 1", 0, &names).unwrap().tokens;
        let o = ds.layout.objects.iter_mut().find(|o| o.id == 100).unwrap();
        o.field_flags = FieldEntry::Calculated.store(32, false);
        o.entry_calc = Some(e.clone());
        ds.select([100]);
        copy_layout(&ds, d, None);
        let xml = snippet(None).unwrap();
        assert!(xml.contains(" flags=\"16777252\" "), "{xml}");
        let flat: String = xml.split_whitespace().collect::<Vec<_>>().join(" ");
        let flat = flat.replace("> <", "><");
        let want = "</FieldObj><CanEntryCalc><Calculation><![CDATA[$$e = 1]]></Calculation></CanEntryCalc></Object>";
        assert!(flat.contains(want), "{xml}");
        let before: Vec<u64> = ds.layout.objects.iter().map(|o| o.id).collect();
        assert_eq!(paste_layout(&mut ds, d, &xml), 1);
        let n = (ds.layout.objects.iter())
            .find(|o| !before.contains(&o.id))
            .unwrap();
        assert_eq!(n.field_flags, 0x100_0024);
        assert_eq!(n.entry_calc.as_deref(), Some(&e[..]));
    }

    /// LAY-02 v1.21 E01: *Défini par calcul* in Find mode, 8.1 =
    /// 33554480 (`0x2000030`) and `$$f = 1`, copied and pasted back with
    /// that 8.1 and one `CanEntryCalc`.
    #[test]
    fn e01_find_entry_calc_round_trip() {
        use fmstore::layouts::FieldEntry;
        let _one = ONE.lock();
        let app = crate::ui_tests::shop_app();
        let d = app.doc.as_ref().unwrap();
        let mut ds = crate::design::Designer::new(d, app.layout);
        let names = fmp12::calc::FileNames::load(&d.file).unwrap();
        let e = fmp12::calc::compile("$$f = 1", 0, &names).unwrap().tokens;
        let o = ds.layout.objects.iter_mut().find(|o| o.id == 100).unwrap();
        o.field_flags = FieldEntry::Calculated.store(32, true);
        assert_eq!(o.field_flags, 33_554_480);
        o.entry_calc = Some(e.clone());
        ds.select([100]);
        copy_layout(&ds, d, None);
        let xml = snippet(None).unwrap();
        assert!(xml.contains(" flags=\"33554480\" "), "{xml}");
        assert_eq!(xml.matches("<CanEntryCalc>").count(), 1, "{xml}");
        let before: Vec<u64> = ds.layout.objects.iter().map(|o| o.id).collect();
        assert_eq!(paste_layout(&mut ds, d, &xml), 1);
        let n = (ds.layout.objects.iter())
            .find(|o| !before.contains(&o.id))
            .unwrap();
        assert_eq!(n.field_flags, 33_554_480);
        assert_eq!(n.entry_calc.as_deref(), Some(&e[..]));
        assert_eq!(FieldEntry::of(n.field_flags, true), FieldEntry::Calculated);
        assert!(FieldEntry::calculated(n.field_flags));
    }

    /// LAY-02 v1.22 E10–E11: *Défini par calcul* in both modes, 8.1 =
    /// 50331668 (`0x3000014`), shares one calculation: copied back with one
    /// `CanEntryCalc`; pasted with two (`$$f = 1`, `$$g = 1`), the last is
    /// kept.
    #[test]
    fn e10_e11_both_modes_one_entry_calc() {
        use fmstore::layouts::FieldEntry;
        let _one = ONE.lock();
        let app = crate::ui_tests::shop_app();
        let d = app.doc.as_ref().unwrap();
        let mut ds = crate::design::Designer::new(d, app.layout);
        let names = fmp12::calc::FileNames::load(&d.file).unwrap();
        let f = fmp12::calc::compile("$$f = 1", 0, &names).unwrap().tokens;
        let g = fmp12::calc::compile("$$g = 1", 0, &names).unwrap().tokens;
        let o = ds.layout.objects.iter_mut().find(|o| o.id == 100).unwrap();
        let both = FieldEntry::Calculated.store(FieldEntry::Calculated.store(0, false), true);
        assert_eq!(both, 0x300_0014);
        o.field_flags = 50_331_668;
        o.entry_calc = Some(f.clone());
        ds.select([100]);
        copy_layout(&ds, d, None);
        let xml = snippet(None).unwrap();
        assert!(xml.contains(" flags=\"50331668\" "), "{xml}");
        assert_eq!(xml.matches("<CanEntryCalc>").count(), 1, "{xml}");
        let paste = |ds: &mut crate::design::Designer, xml: &str| {
            let before: Vec<u64> = ds.layout.objects.iter().map(|o| o.id).collect();
            assert_eq!(paste_layout(ds, d, xml), 1);
            (ds.layout.objects.iter())
                .find(|o| !before.contains(&o.id))
                .unwrap()
                .clone()
        };
        // E10: unchanged.
        let n = paste(&mut ds, &xml);
        assert_eq!(n.field_flags, 50_331_668);
        assert_eq!(n.entry_calc.as_deref(), Some(&f[..]));
        for find in [false, true] {
            assert_eq!(FieldEntry::of(n.field_flags, find), FieldEntry::Calculated);
        }
        // E11: two elements, the last kept.
        let one =
            &xml[xml.find("<CanEntryCalc>").unwrap()..xml.find("</CanEntryCalc>").unwrap() + 15];
        let two = format!("{one}{}", one.replace("$$f", "$$g"));
        let n = paste(&mut ds, &xml.replace(one, &two));
        assert_eq!(n.entry_calc.as_deref(), Some(&g[..]));
    }

    /// LAY-02 v1.15 X42: without `flags`, `inputMode`, `keyboardType`:
    /// 32, 0, 1.
    #[test]
    fn x42_defaults_when_absent() {
        let _one = ONE.lock();
        let (n, back) = pasted_field("<FieldObj>", "");
        assert_eq!(
            (n.field_flags, n.input_method, n.keyboard),
            (32, Some(0), Some(1))
        );
        assert!(back.contains(" flags=\"32\" inputMode=\"0\" keyboardType=\"1\" "));
    }

    /// LAY-02 v1.15 X43: `flags="288"` with each control style: 5.3 = 68
    /// for the edit box only; the bit kept on all.
    #[test]
    fn x43_scroll_bar_style_by_control() {
        let _one = ONE.lock();
        for (display, want) in [(0, 68), (1, 61), (2, 63), (3, 64), (4, 65), (6, 61)] {
            let tag = format!("<FieldObj flags=\"288\" displayType=\"{display}\">");
            let (n, _) = pasted_field(&tag, "");
            let st = fmp12::theme::ObjectStyle::parse(&n.style_raw);
            assert_eq!(
                (n.display, st.object_type, n.field_flags),
                (display, want, 288),
                "control style {display}"
            );
        }
    }

    /// LAY-02 v1.17 §2.11.2: a field's value list copied as
    /// `<ValueList>name</ValueList>` after `ExtendedAttributes` and
    /// `<ValueList name id>` in `DDRInfo`; pasted back, the same list.
    #[test]
    fn layout_field_value_list() {
        let _one = ONE.lock();
        let app = crate::ui_tests::shop_app();
        let d = app.doc.as_ref().unwrap();
        let vl =
            d.db.value_lists
                .iter()
                .find(|v| v.name == "Sizes")
                .unwrap()
                .id;
        let mut ds = crate::design::Designer::new(d, app.layout);
        let o = ds.layout.objects.iter_mut().find(|o| o.id == 102).unwrap();
        o.display = 1;
        o.value_list = Some(vl);
        ds.select([102]);
        copy_layout(&ds, d, None);
        let xml = snippet(None).unwrap();
        let at = |tag: &str| xml.find(tag).unwrap_or_else(|| panic!("{tag}: {xml}"));
        let inside = format!("<ValueList name=\"Sizes\" id=\"{vl}\">");
        assert!(at("<ExtendedAttributes") < at("<ValueList>Sizes</ValueList>"));
        assert!(at("<ValueList>Sizes</ValueList>") < at("<Styles>"));
        assert!(at("<DDRInfo>") < at(&inside), "{xml}");
        let before: Vec<u64> = ds.layout.objects.iter().map(|o| o.id).collect();
        assert_eq!(paste_layout(&mut ds, d, &xml), 1);
        let n = ds
            .layout
            .objects
            .iter()
            .find(|o| !before.contains(&o.id))
            .unwrap();
        assert_eq!((n.display, n.value_list), (1, Some(vl)));
    }

    /// LAY-04 v1.2 §2.6: a field's override blocks (a hover text colour,
    /// a droptarget fill) copied as `LocalCSS` rules and pasted back: the
    /// same blocks.
    #[test]
    fn layout_local_css() {
        use fmstore::layouts::{PROP_FILL, PROP_TEXT_COLOR, Prop};
        let _one = ONE.lock();
        let app = crate::ui_tests::shop_app();
        let d = app.doc.as_ref().unwrap();
        let mut ds = crate::design::Designer::new(d, app.layout);
        let mut st = fmstore::themes::ObjectStyle::default_for(fmstore::themes::CLASS_FIELD);
        let red = Prop::Color([1.0, 0.0, 0.0, 1.0]);
        st.states
            .entry((3, 2))
            .or_default()
            .insert(PROP_TEXT_COLOR, red);
        st.states.entry((2, 15)).or_default().insert(PROP_FILL, red);
        let o = ds.layout.objects.iter_mut().find(|o| o.id == 100).unwrap();
        o.style_raw = st.encode().encode();
        let want = fmp12::theme::ObjectStyle::parse(&o.style_raw).local;
        ds.select([100]);
        copy_layout(&ds, d, None);
        let xml = snippet(None).unwrap();
        assert!(
            xml.contains(
                "self:hover .text
{
	color: rgba(100%,0%,0%,1);"
            ),
            "{xml}"
        );
        assert!(xml.contains("self:droptarget .inner_border"), "{xml}");
        let before: Vec<u64> = ds.layout.objects.iter().map(|o| o.id).collect();
        assert_eq!(paste_layout(&mut ds, d, &xml), 1);
        let n = ds
            .layout
            .objects
            .iter()
            .find(|o| !before.contains(&o.id))
            .unwrap();
        assert_eq!(fmp12::theme::ObjectStyle::parse(&n.style_raw).local, want);
    }

    /// LAY-04 v1.2 §2.6 with LAY-02 v1.15 §2.11.1: a field with a normal
    /// and a hover override is copied with `LocalCSS` first in `FieldObj` ›
    /// `Styles` (`FullCSS` empty) and pasted back with the same blocks; a
    /// field without overrides has no `LocalCSS`.
    #[test]
    fn layout_field_local_css_in_styles() {
        use fmstore::layouts::{PROP_FILL, PROP_TEXT_COLOR, Prop};
        let _one = ONE.lock();
        let app = crate::ui_tests::shop_app();
        let d = app.doc.as_ref().unwrap();
        let mut ds = crate::design::Designer::new(d, app.layout);
        let mut st = fmstore::themes::ObjectStyle::default_for(fmstore::themes::CLASS_FIELD);
        let red = Prop::Color([1.0, 0.0, 0.0, 1.0]);
        let blue = Prop::Color([0.0, 0.0, 1.0, 1.0]);
        st.local.insert(PROP_FILL, blue);
        st.states
            .entry((3, 2))
            .or_default()
            .insert(PROP_TEXT_COLOR, red);
        let o = ds.layout.objects.iter_mut().find(|o| o.id == 100).unwrap();
        o.style_raw = st.encode().encode();
        let want = fmp12::theme::ObjectStyle::parse(&o.style_raw).local;
        ds.select([100]);
        copy_layout(&ds, d, None);
        let xml = snippet(None).unwrap();
        let at = |tag: &str| xml.find(tag).unwrap_or_else(|| panic!("{tag}: {xml}"));
        assert!(at("<Styles>") < at("<LocalCSS ") && at("<LocalCSS ") < at("<FullCSS"));
        assert!(xml.contains("self:hover .text"), "{xml}");
        let full = &xml[at("<FullCSS")..at("</FullCSS>")];
        assert!(!full.contains("self"), "FullCSS empty: {xml}");
        let before: Vec<u64> = ds.layout.objects.iter().map(|o| o.id).collect();
        assert_eq!(paste_layout(&mut ds, d, &xml), 1);
        let n = ds
            .layout
            .objects
            .iter()
            .find(|o| !before.contains(&o.id))
            .unwrap();
        assert_eq!(fmp12::theme::ObjectStyle::parse(&n.style_raw).local, want);
        // Without overrides: exactly the v1.15 form.
        ds.select([101]);
        copy_layout(&ds, d, None);
        let xml = snippet(None).unwrap();
        assert!(!xml.contains("LocalCSS"), "{xml}");
    }

    /// IO-08 on Windows' real clipboard: a `Mac-XMSC` payload written
    /// with its text reads back byte for byte. Ignored by default: it
    /// replaces the desktop's clipboard, and a CI runner may have no
    /// interactive session (`cargo test -p basecraft real_clipboard --
    /// --ignored`).
    #[cfg(windows)]
    #[test]
    #[ignore = "uses the desktop's clipboard"]
    fn real_clipboard() {
        let xml = "<Script id=\"1\" name=\"S1\"></Script>";
        let data = fc::encode(Kind::Scripts, xml);
        let text = fc::snippet(Kind::Scripts, xml);
        assert!(Os.set(Kind::Scripts, &data, &text));
        assert_eq!(Os.get(), Some((data.clone(), true)));
        assert_eq!(clipboard_win::get_clipboard_string().unwrap(), text);
        let (t, x) = fc::decode(&data).unwrap();
        assert_eq!((t.as_str(), x), ("FMObjectList", text));
    }

    /// LOC-01 v1.3 FL11: what a pasted formula reads as in fr-FR and en-US.
    #[test]
    fn pasted_formulas_in_the_active_locale() {
        let (fr, en) = (calc::value::preset(24), calc::value::preset(0));
        assert!(parses_in("1,5 + 0", fr, &|_| None));
        assert!(parses_in("Date ( 1 ; 2 ; 2019 )", fr, &|_| None));
        assert!(!parses_in("1.5 + 0", fr, &|_| None));
        assert!(!parses_in("Date ( 1 , 2 , 2019 )", fr, &|_| None));
        assert!(parses_in("1.5 + 0", en, &|_| None));
        assert!(!parses_in("1,5 + 0", en, &|_| None));
    }
}
