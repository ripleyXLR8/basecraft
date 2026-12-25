//! LAY-04 v1.0 (measurable part): themes, object styles and fonts.
//!
//! - [`Theme`], [`read_theme_catalogue`], [`add_theme`], [`write_theme`]:
//!   the theme catalogue `06` (`0A` display name, `0B`, `0C` language,
//!   `0D` family, `0E` preview streams, `0F`, `10` internal id, `16` style
//!   data, `17` metadata, `18` previous id, `19`). Every key is kept raw,
//!   so a Claris theme round-trips untouched.
//! - [`basecraft_theme`]: BaseCraft's own default theme (own name, id,
//!   family, neutral values, no preview). [`crate::layouts::create_layout`]
//!   writes it when the file has no theme yet.
//! - [`Style`], [`decode_styles`], [`encode_styles`]: BaseCraft's own
//!   grammar for `16` (the spec leaves it to the implementation): field 2 =
//!   [`STYLE_MAGIC`], repeated field 1 = one style `{1: class, 2: custom
//!   style id, 3: property list, 4: name}`, properties as in LAY-05. A
//!   theme whose `16` does not decode this way is not ours. Lengths
//!   (border widths [`PROP_BORDER_WIDTH`]…, radii [`PROP_RADIUS`]…, font
//!   size, padding) are whole points in field 3; no element or state.
//! - [`ObjectStyle`]: an object's field 5 (5.1 local properties, 5.2 the
//!   `FM-` id, 5.3 class, 5.4 the name, written twice); [`style_class`];
//!   [`set_object_style`], [`set_local_bold`]. v1.2 §2.6: 5.1 is a list
//!   of override blocks `{1: part, 2: state, 3: properties}`
//!   ([`ObjectStyle::states`], [`PARTS`], [`STATES`]); (1, 1) keeps 613.
//! - v1.2 §2.7: [`without_local`] (*Restaurer modif. dans Style*, and a
//!   theme style applied), [`save_as_new_theme`] (*Enreg. sous nv
//!   thème…*), [`rename_theme`] (*Renommer thème…*).
//! - [`Font`], [`read_fonts`], [`ensure_font`]: the font catalogue `19`.
//! - [`save_style_to_theme`]: *Enreg. sous Nv style…* then *Enreg. modif.
//!   dans thème*, in one operation, on our own themes only.
//! - ADD-02 v1.0: [`importable_themes`], [`import_themes`] (*Importer
//!   thèmes…*), [`ThemeDialog`] (*Modifier le thème*: begin / import /
//!   commit / cancel), [`fc03_now`]. No theme package: FileMaker's is
//!   not specified, and BaseCraft defines none yet.
//! - A layout's theme is [`crate::layouts::LayoutEntry::theme`] and
//!   [`crate::layouts::set_layout_theme`] (key `0B` = `01` + id).
//!
//! Choices, each 🔸 or silent in the spec:
//! - header `06/01`: `01/<sort key of 10>` = the id value
//!   ([`collation_key`], as in FileMaker 26's own files), `07/<id>` = every
//!   id ([`put_ids`]; fonts too); v1.3 §2.8: `00` = the last id (an id value, never
//!   lowered), `04` = the count (4 bytes), `18` = the default theme
//!   ([`set_default_theme`]); a theme also gets `D8`
//!   and its metadata; a new internal id adds its index key, the old one
//!   stays (« gets the new entry »);
//! - `16`, `17` and the `PNGf` stream are written as `00` = length then
//!   1 000-byte parts (any size); other preview streams as single values;
//! - our theme: `0B` = `00000006`, `0F` = `00000001`, language `fr`;
//!   `19` = a copy of `0B`; `17` = `{2: magic, 1*: custom style names}`;
//! - a file-personal theme's internal id is [`CUSTOM_ID_PREFIX`] + a GUID,
//!   its family [`CUSTOM_FAMILY`]; a second save keeps them;
//! - fonts: key `19/05/<2-byte id>` from `0000`; header `01/<sort key of
//!   the face, else the name>` = `02` + the 2-byte id, `04` = the last id
//!   (4 bytes); `02` = `0100`;
//! - the object flags are kept as read: bit `00400000` marks the objects
//!   selected when the layout was saved in layout mode (LAY-06 v1.7,
//!   [`crate::layouts::SELECTED_AT_SAVE`]), not local properties.

use std::collections::BTreeMap;

use crate::containers::{PNGF, Streams};
use crate::layouts::{
    self, Block, OBJ_BUTTON, OBJ_BUTTON_BAR, OBJ_FIELD, OBJ_LINE, OBJ_POPOVER, OBJ_POPOVER_BUTTON,
    OBJ_PORTAL, OBJ_RECTANGLE, OBJ_SLIDE_CONTROL, OBJ_SLIDE_PANEL, OBJ_TAB_CONTROL, OBJ_TAB_PANEL,
    OBJ_TEXT, OBJ_WEB_VIEWER, Object, Prop, Value,
};
use crate::scripts::{ScriptError, read_cut};
use crate::stream::{FullKey, Key};
use crate::tables::{
    Author, ENTRIES, HEADER, Items, NAME, NAME_INDEX, TableError, collation_key, commit, get,
    get_text, id_value, items, join, key_number, marker, new_uid, parse_id_value, parse_key_number,
    remove_under, set_text, touch,
};
use crate::tree::ItemKey;
use crate::update::Layout as Storage;

/// The theme catalogue `06`.
pub const THEMES: u8 = 0x06;
/// The font catalogue `19`.
pub const FONTS: u8 = 0x19;

const DISPLAY: u8 = 0x0A;
const K0B: u8 = 0x0B;
const LANGUAGE: u8 = 0x0C;
const FAMILY: u8 = 0x0D;
const PREVIEW: u8 = 0x0E;
const K0F: u8 = 0x0F;
const STYLE: u8 = 0x16;
const META: u8 = 0x17;
const PREVIOUS: u8 = 0x18;
const K19: u8 = 0x19;
const LAST: u8 = 0x04;
const IDS: u8 = 0x07;
const UID: u8 = 0xD8;
const FACE: u8 = 0x03;
const FONT_KIND: u8 = 0x02;
const PART: usize = 1000;

/// Style classes (field 5.3, §2.3; 50, 51 and 63–65 from LAY-02).
pub const CLASS_LINE: u64 = 50;
pub const CLASS_RECTANGLE: u64 = 51;
pub const CLASS_FIELD: u64 = 61;
pub const CLASS_POPUP: u64 = 63;
pub const CLASS_CHECKBOX: u64 = 64;
pub const CLASS_RADIO: u64 = 65;
pub const CLASS_TEXT: u64 = 70;
pub const CLASS_BUTTON_BAR: u64 = 78;
pub const CLASS_SEGMENT: u64 = 79;
/// Buttons and popover buttons.
pub const CLASS_BUTTON: u64 = 80;
pub const CLASS_TAB_CONTROL: u64 = 81;
pub const CLASS_TAB_PANEL: u64 = 82;
pub const CLASS_PORTAL: u64 = 83;
pub const CLASS_CHART: u64 = 85;
pub const CLASS_WEB_VIEWER: u64 = 86;
pub const CLASS_POPOVER: u64 = 89;
pub const CLASS_SLIDE_CONTROL: u64 = 91;
pub const CLASS_SLIDE_PANEL: u64 = 92;

/// Property 64: the font, an id in catalogue `19`.
pub const PROP_FONT: u64 = 64;
/// Border colour, top; right, bottom, left follow (LAY-05 numbering).
pub const PROP_BORDER_COLOR: u64 = 20;
/// Border width, top, whole points; then 29–31.
pub const PROP_BORDER_WIDTH: u64 = 28;
/// Corner radius, top right, whole points; then 33–35.
pub const PROP_RADIUS: u64 = 32;
/// Property 613, always present in 5.1: the object's rotation in tenths
/// of a degree, 0 when not rotated (LAY-02 v1.7, LAY-06 v1.6 §2.5).
pub const PROP_ROTATION: u64 = 613;

/// v1.2 §2.6: the parts (5.1 sub-field 1) of a field object, with their
/// CSS names.
pub const PART_SELF: u64 = 1;
pub const PART_INNER_BORDER: u64 = 2;
pub const PART_TEXT: u64 = 3;
pub const PART_BASELINE: u64 = 5;
pub const PART_REPEAT_BORDER: u64 = 6;
pub const PARTS: [(u64, &str); 5] = [
    (PART_SELF, "self"),
    (PART_INNER_BORDER, "inner_border"),
    (PART_TEXT, "text"),
    (PART_BASELINE, "baseline"),
    (PART_REPEAT_BORDER, "repeat_border"),
];
/// v1.2 §2.6: the states (5.1 sub-field 2), with their CSS names.
pub const STATE_NORMAL: u64 = 1;
pub const STATE_HOVER: u64 = 2;
pub const STATE_PRESSED: u64 = 3;
pub const STATE_FOCUS: u64 = 4;
pub const STATE_DROPTARGET: u64 = 15;
pub const STATE_PLACEHOLDER: u64 = 18;
pub const STATES: [(u64, &str); 6] = [
    (STATE_NORMAL, "normal"),
    (STATE_HOVER, "hover"),
    (STATE_PRESSED, "pressed"),
    (STATE_FOCUS, "focus"),
    (STATE_DROPTARGET, "droptarget"),
    (STATE_PLACEHOLDER, "placeholder"),
];

/// Field 2 of our `16` and `17`.
pub const STYLE_MAGIC: &[u8] = b"BaseCraft styles 1";
pub const BASECRAFT_NAME: &str = "BaseCraft";
pub const BASECRAFT_ID: &str = "org.basecraft.theme.default";
pub const BASECRAFT_FAMILY: &str = "BaseCraft";
pub const CUSTOM_ID_PREFIX: &str = "org.basecraft.theme.custom.";
pub const CUSTOM_FAMILY: &str = "BaseCraft (custom)";

fn malformed(w: &'static str) -> ScriptError {
    ScriptError::Malformed(w)
}

/// The style class of a new object of `kind` (a segment is a button:
/// use [`CLASS_SEGMENT`]; a chart [`CLASS_CHART`]).
pub fn style_class(kind: u64) -> Option<u64> {
    Some(match kind {
        OBJ_FIELD => CLASS_FIELD,
        OBJ_TEXT => CLASS_TEXT,
        OBJ_LINE => CLASS_LINE,
        OBJ_RECTANGLE => CLASS_RECTANGLE,
        OBJ_PORTAL => CLASS_PORTAL,
        OBJ_BUTTON | OBJ_POPOVER_BUTTON => CLASS_BUTTON,
        OBJ_TAB_CONTROL => CLASS_TAB_CONTROL,
        OBJ_TAB_PANEL => CLASS_TAB_PANEL,
        OBJ_WEB_VIEWER => CLASS_WEB_VIEWER,
        OBJ_POPOVER => CLASS_POPOVER,
        OBJ_SLIDE_CONTROL => CLASS_SLIDE_CONTROL,
        OBJ_SLIDE_PANEL => CLASS_SLIDE_PANEL,
        OBJ_BUTTON_BAR => CLASS_BUTTON_BAR,
        _ => return None,
    })
}

// ---------------------------------------------------------------- props

/// A property list: repeated field 1 = `{1: n, 3: int}` / `{1: n, 5: colour}`.
fn encode_props(props: &BTreeMap<u64, Prop>) -> Block {
    Block(
        props
            .iter()
            .map(|(&n, &p)| (1, layouts::prop_block(n, p)))
            .collect(),
    )
}

fn decode_props(b: &Block) -> Option<BTreeMap<u64, Prop>> {
    b.all(1)
        .map(|v| match v {
            Value::Bytes(p) => Block::decode(p).as_ref().and_then(layouts::prop_of),
            _ => None,
        })
        .collect()
}

fn nested(b: &Block) -> Value {
    Value::Bytes(b.encode())
}

// ---------------------------------------------------------------- field 5

/// An object's field 5 (§2.3).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ObjectStyle {
    /// 5.3.
    pub class: Option<u64>,
    /// 5.1's block (1, 1): `{1: {1: 1, 2: 1, 3: <list>}}`, LAY-05 numbers.
    pub local: BTreeMap<u64, Prop>,
    /// v1.2 §2.6: 5.1's other blocks, by (part, state), without 613.
    pub states: BTreeMap<(u64, u64), BTreeMap<u64, Prop>>,
    /// 5.2: `FM-` + GUID; `None` for the theme's default style.
    pub custom: Option<String>,
    /// 5.4: the custom style's name.
    pub name: Option<String>,
}

impl ObjectStyle {
    /// A new object's style: `class`, local `{613: 0}`.
    pub fn default_for(class: u64) -> Self {
        Self {
            class: Some(class),
            local: BTreeMap::from([(PROP_ROTATION, Prop::Int(0))]),
            states: BTreeMap::new(),
            custom: None,
            name: None,
        }
    }

    /// Field 5 of `record`; `None` without one, or when a property is not
    /// in the LAY-05 form.
    pub fn of(record: &Block) -> Option<Self> {
        let f = record.block(5)?;
        let text = |n| f.bytes(n).map(|b| String::from_utf8_lossy(b).into_owned());
        let (mut local, mut states) = (BTreeMap::new(), BTreeMap::new());
        for l in f.all(1) {
            for g in sub_blocks(l)?.iter().flat_map(|l| l.all(1)) {
                let g = sub_blocks(g)?.pop()?;
                let at = (g.int(1).unwrap_or(1), g.int(2).unwrap_or(1));
                let props = decode_props(&g.block(3).unwrap_or_default())?;
                match at {
                    (1, 1) => local.extend(props),
                    _ => states.entry(at).or_insert_with(BTreeMap::new).extend(props),
                }
            }
        }
        Some(Self {
            class: f.int(3),
            local,
            states,
            custom: text(2),
            name: text(4),
        })
    }

    /// The field 5 block: 1 (block (1, 1) first, then the others by part
    /// and state), 2, 3, then 4 twice (🔸).
    pub fn encode(&self) -> Block {
        let mut b = Block::default();
        if !self.local.is_empty() || !self.states.is_empty() {
            let blocks = std::iter::once(((1, 1), &self.local))
                .chain(self.states.iter().map(|(k, v)| (*k, v)))
                .map(|((part, state), props)| {
                    let mut g = Block(vec![(1, Value::Int(part)), (2, Value::Int(state))]);
                    g.0.push((3, nested(&encode_props(props))));
                    (1, nested(&g))
                })
                .collect();
            b.0.push((1, nested(&Block(blocks))));
        }
        if let Some(c) = &self.custom {
            b.0.push((2, Value::Bytes(c.as_bytes().to_vec())));
        }
        if let Some(c) = self.class {
            b.0.push((3, Value::Int(c)));
        }
        if let Some(n) = &self.name {
            for _ in 0..2 {
                b.0.push((4, Value::Bytes(n.as_bytes().to_vec())));
            }
        }
        b
    }

    /// Whether a local property other than 613 is set, in any block.
    pub fn has_local(&self) -> bool {
        self.local.keys().any(|&n| n != PROP_ROTATION)
            || self.states.values().any(|p| !p.is_empty())
    }

    /// LAY-06 v1.6 §2.5: entry 613, the rotation in tenths of a degree
    /// (counter-clockwise); 0 without it.
    pub fn rotation(&self) -> u64 {
        match self.local.get(&PROP_ROTATION) {
            Some(Prop::Int(r)) => *r,
            _ => 0,
        }
    }

    /// The style of an object's field 5 bytes `raw`.
    fn of_raw(raw: &[u8]) -> Option<Self> {
        Self::of(&Block(vec![(5, Value::Bytes(raw.to_vec()))]))
    }
}

/// A nested block's value decoded (one element, for `?` chains).
fn sub_blocks(v: &Value) -> Option<Vec<Block>> {
    match v {
        Value::Bytes(b) => Some(vec![Block::decode(b)?]),
        _ => None,
    }
}

/// v1.2 §2.7, *Restaurer modif. dans Style* and a theme style applied:
/// an object's field 5 bytes `raw` with its local overrides removed;
/// only the (1, 1) block with 613 is left, its value (the rotation)
/// kept. Works on any property form (Claris themes' lengths too).
pub fn without_local(raw: &[u8]) -> Vec<u8> {
    let Some(mut f) = Block::decode(raw) else {
        return raw.to_vec();
    };
    let mut rotation = None;
    for g in f.all(1).filter_map(sub_blocks).flatten() {
        for g in g.all(1).filter_map(sub_blocks).flatten() {
            if (g.int(1), g.int(2)) != (Some(1), Some(1)) {
                continue;
            }
            let props = g.block(3).unwrap_or_default();
            rotation = rotation.or_else(|| {
                (props.all(1).filter_map(sub_blocks).flatten())
                    .find(|p| p.int(1) == Some(PROP_ROTATION))
            });
        }
    }
    let rotation = rotation.map_or_else(
        || layouts::prop_block(PROP_ROTATION, Prop::Int(0)),
        |p| nested(&p),
    );
    let g = Block(vec![
        (1, Value::Int(1)),
        (2, Value::Int(1)),
        (3, nested(&Block(vec![(1, rotation)]))),
    ]);
    f.0.retain(|(n, _)| *n != 1);
    f.0.insert(0, (1, nested(&Block(vec![(1, nested(&g))]))));
    f.encode()
}

/// [`ObjectStyle::rotation`] of an object's field 5 bytes.
pub fn style_rotation(raw: &[u8]) -> u64 {
    ObjectStyle::of_raw(raw).map_or(0, |s| s.rotation())
}

/// An object's field 5 bytes `raw` with entry 613 set to `tenths`;
/// unchanged when they are not in the LAY-05 form.
pub fn with_rotation(raw: &[u8], tenths: u64) -> Vec<u8> {
    match ObjectStyle::of_raw(raw) {
        Some(mut s) => {
            s.local.insert(PROP_ROTATION, Prop::Int(tenths));
            s.encode().encode()
        }
        None => raw.to_vec(),
    }
}

/// [`ObjectStyle::of`] on an object's record.
pub fn object_style(o: &Object) -> Option<ObjectStyle> {
    ObjectStyle::of(&o.record)
}

fn put_object_style(
    m: &mut Items,
    e: &[Key],
    object: u32,
    style: &ObjectStyle,
) -> Result<(), ScriptError> {
    let mut objs = layouts::objects_of(m, e)?;
    let slot = layouts::record_slot(&mut objs.block, object).ok_or(TableError::NotFound(object))?;
    let mut r = Block::decode(slot).ok_or(malformed("object record"))?;
    r.set(5, nested(&style.encode()));
    *slot = r.encode();
    layouts::write_object_bytes(m, e, &objs.block.encode())
}

/// Writes `style` as `object`'s field 5 on layout `layout` (the flags
/// kept as read).
pub fn set_object_style(
    file: &mut Vec<u8>,
    layout: u32,
    object: u32,
    style: &ObjectStyle,
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    layouts::edit_layout(file, layout, who, storage, |m, e| {
        put_object_style(m, e, object, style)
    })
}

fn current_style(m: &Items, e: &[Key], object: u32) -> Result<ObjectStyle, ScriptError> {
    let objs = layouts::objects_of(m, e)?;
    let o = objs.get(object).ok_or(TableError::NotFound(object))?;
    match o.record.get(5) {
        Some(_) => ObjectStyle::of(&o.record).ok_or(malformed("object style")),
        None => Ok(ObjectStyle::default_for(
            style_class(o.kind).unwrap_or_default(),
        )),
    }
}

/// *Format › Style › Gras* (§2.3): with `Some((font, face))`, property
/// 65 = 2 and 64 = the face's id in `19` ([`ensure_font`]); with `None`,
/// both are removed.
pub fn set_local_bold(
    file: &mut Vec<u8>,
    layout: u32,
    object: u32,
    face: Option<(&str, &str)>,
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    layouts::edit_layout(file, layout, who, storage, |m, e| {
        let mut s = current_style(m, e, object)?;
        match face {
            Some((name, face)) => {
                let id = ensure_font_in(m, name, Some(face))?;
                s.local.insert(PROP_FONT, Prop::Int(u64::from(id)));
                s.local.insert(layouts::PROP_BOLD, Prop::Int(2));
            }
            None => {
                s.local.remove(&PROP_FONT);
                s.local.remove(&layouts::PROP_BOLD);
            }
        }
        s.local.entry(PROP_ROTATION).or_insert(Prop::Int(0));
        put_object_style(m, e, object, &s)
    })
}

// ---------------------------------------------------------------- 16, 17

/// One style of our `16`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Style {
    pub class: u64,
    /// `FM-` + GUID; `None` for the class's default style.
    pub custom: Option<String>,
    pub name: Option<String>,
    pub props: BTreeMap<u64, Prop>,
}

/// Our `16` (module notes).
pub fn encode_styles(styles: &[Style]) -> Vec<u8> {
    let mut b = Block(vec![(2, Value::Bytes(STYLE_MAGIC.to_vec()))]);
    for s in styles {
        let mut r = Block(vec![(1, Value::Int(s.class))]);
        if let Some(c) = &s.custom {
            r.0.push((2, Value::Bytes(c.as_bytes().to_vec())));
        }
        r.0.push((3, nested(&encode_props(&s.props))));
        if let Some(n) = &s.name {
            r.0.push((4, Value::Bytes(n.as_bytes().to_vec())));
        }
        b.0.push((1, nested(&r)));
    }
    b.encode()
}

/// Reads our `16`; `None` for any other style data (a Claris theme).
pub fn decode_styles(v: &[u8]) -> Option<Vec<Style>> {
    let b = Block::decode(v)?;
    (b.bytes(2)? == STYLE_MAGIC).then_some(())?;
    let text = |r: &Block, n| r.bytes(n).map(|b| String::from_utf8_lossy(b).into_owned());
    b.all(1)
        .map(|v| {
            let Value::Bytes(r) = v else { return None };
            let r = Block::decode(r)?;
            Some(Style {
                class: r.int(1)?,
                custom: text(&r, 2),
                name: text(&r, 4),
                props: decode_props(&r.block(3)?)?,
            })
        })
        .collect()
}

/// Our `17`: the magic, then each custom style's name.
pub fn encode_metadata(styles: &[Style]) -> Vec<u8> {
    let mut b = Block(vec![(2, Value::Bytes(STYLE_MAGIC.to_vec()))]);
    for n in styles.iter().filter_map(|s| s.name.as_ref()) {
        b.0.push((1, Value::Bytes(n.as_bytes().to_vec())));
    }
    b.encode()
}

/// Our neutral default styles: black text, bold and italic off, a white
/// fill on fields, none elsewhere; fields and portals get a 1 pt mid grey
/// border (fields a radius of 2), as [`crate::render::BASECRAFT_BORDER`].
pub fn neutral_styles() -> Vec<Style> {
    const CLASSES: [u64; 18] = [
        CLASS_LINE,
        CLASS_RECTANGLE,
        CLASS_FIELD,
        CLASS_POPUP,
        CLASS_CHECKBOX,
        CLASS_RADIO,
        CLASS_TEXT,
        CLASS_BUTTON_BAR,
        CLASS_SEGMENT,
        CLASS_BUTTON,
        CLASS_TAB_CONTROL,
        CLASS_TAB_PANEL,
        CLASS_PORTAL,
        CLASS_CHART,
        CLASS_WEB_VIEWER,
        CLASS_POPOVER,
        CLASS_SLIDE_CONTROL,
        CLASS_SLIDE_PANEL,
    ];
    CLASSES
        .iter()
        .map(|&class| {
            let field = (CLASS_FIELD..=CLASS_RADIO).contains(&class);
            let fill = if field { [1.0; 4] } else { [0.0; 4] };
            let mut props = BTreeMap::from([
                (layouts::PROP_FILL, Prop::Color(fill)),
                (layouts::PROP_BOLD, Prop::Int(1)),
                (layouts::PROP_ITALIC, Prop::Int(1)),
                (layouts::PROP_TEXT_COLOR, Prop::Color([0.0, 0.0, 0.0, 1.0])),
                (layouts::PROP_STRIKE, Prop::Int(0)),
                (layouts::PROP_UNDERLINE, Prop::Int(0)),
            ]);
            if field || class == CLASS_PORTAL {
                let grey = crate::render::BASECRAFT_BORDER.rgb;
                for side in 0..4 {
                    let c = Prop::Color([grey[0], grey[1], grey[2], 1.0]);
                    props.insert(PROP_BORDER_COLOR + side, c);
                    props.insert(PROP_BORDER_WIDTH + side, Prop::Int(1));
                    if field {
                        props.insert(PROP_RADIUS + side, Prop::Int(2));
                    }
                }
            }
            Style {
                class,
                custom: None,
                name: None,
                props,
            }
        })
        .collect()
}

// ---------------------------------------------------------------- 06

/// A theme entry `06/05/<id>` (§2.1), every key as stored.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Theme {
    pub id: u32,
    /// `0A`.
    pub name: String,
    /// `0B`, kept (🔸).
    pub k0b: Option<Vec<u8>>,
    /// `0C`.
    pub language: String,
    /// `0D`.
    pub family: String,
    /// `0E`: tag → bytes (`DPI_`, `FNAM`, `PNGf`, `SIZE`).
    pub preview: Streams,
    /// `0F`, kept (🔸).
    pub k0f: Option<Vec<u8>>,
    /// `10`.
    pub internal_id: String,
    /// `16`, raw ([`Theme::styles`]).
    pub style: Vec<u8>,
    /// `17`, raw.
    pub metadata: Vec<u8>,
    /// `18`: the base theme's internal id, on a file-personal theme.
    pub previous_id: Option<String>,
    /// `19`.
    pub k19: Option<Vec<u8>>,
}

impl Theme {
    /// `16` decoded; `None` when it is not ours.
    pub fn styles(&self) -> Option<Vec<Style>> {
        decode_styles(&self.style)
    }

    /// Whether the theme was changed in this file (`18` present).
    pub fn personal(&self) -> bool {
        self.previous_id.is_some()
    }
}

/// BaseCraft's default theme (no preview).
pub fn basecraft_theme() -> Theme {
    let styles = neutral_styles();
    Theme {
        id: 0,
        name: BASECRAFT_NAME.into(),
        k0b: Some(vec![0, 0, 0, 6]),
        language: "fr".into(),
        family: BASECRAFT_FAMILY.into(),
        preview: Streams::new(),
        k0f: Some(vec![0, 0, 0, 1]),
        internal_id: BASECRAFT_ID.into(),
        metadata: encode_metadata(&styles),
        style: encode_styles(&styles),
        previous_id: None,
        k19: None,
    }
}

fn theme_base() -> Vec<Key> {
    vec![vec![THEMES]]
}

fn theme_entry(id: u32) -> Result<FullKey, ScriptError> {
    Ok(join(
        &theme_base(),
        &[&[ENTRIES], &key_number(id).ok_or(TableError::NoId)?],
    ))
}

/// `00` = 4-byte length, then 1 000-byte parts.
fn put_long(m: &mut Items, at: &[Key], b: &[u8]) -> Result<(), ScriptError> {
    remove_under(m, at);
    marker(m, at);
    let n = u32::try_from(b.len()).map_err(|_| malformed("long value"))?;
    m.insert(ItemKey::value(join(at, &[&[0]])), n.to_be_bytes().to_vec());
    for (i, p) in (1u32..).zip(b.chunks(PART)) {
        let k = key_number(i).ok_or(TableError::NoId)?;
        m.insert(ItemKey::value(join(at, &[&k])), p.to_vec());
    }
    Ok(())
}

/// The ids directly under `base/05`.
fn entry_keys(m: &Items, base: &[Key]) -> Vec<Key> {
    let e = join(base, &[&[ENTRIES]]);
    let mut out: Vec<Key> = m
        .keys()
        .filter(|k| k.full.len() > e.len() && k.full.starts_with(&e))
        .map(|k| k.full[e.len()].clone())
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

fn theme_at(m: &Items, id: u32) -> Result<Theme, ScriptError> {
    let e = theme_entry(id)?;
    let raw = |k: u8| get(m, join(&e, &[&[k]])).cloned();
    let text = |k: u8| get_text(m, &join(&e, &[&[k]]));
    let p = join(&e, &[&[PREVIEW]]);
    let mut preview = Streams::new();
    for k in m
        .keys()
        .filter(|k| k.full.len() > p.len() && k.full.starts_with(&p))
    {
        if let Ok(tag) = <[u8; 4]>::try_from(k.full[p.len()].as_slice())
            && !preview.contains_key(&tag)
            && let Some(v) = read_cut(m, &join(&p, &[&tag]))?
        {
            preview.insert(tag, v);
        }
    }
    Ok(Theme {
        id,
        name: text(DISPLAY).unwrap_or_default(),
        k0b: raw(K0B),
        language: text(LANGUAGE).unwrap_or_default(),
        family: text(FAMILY).unwrap_or_default(),
        preview,
        k0f: raw(K0F),
        internal_id: text(NAME).unwrap_or_default(),
        style: read_cut(m, &join(&e, &[&[STYLE]]))?.unwrap_or_default(),
        metadata: read_cut(m, &join(&e, &[&[META]]))?.unwrap_or_default(),
        previous_id: text(PREVIOUS),
        k19: raw(K19),
    })
}

fn themes_of(m: &Items) -> Result<BTreeMap<u32, Theme>, ScriptError> {
    entry_keys(m, &theme_base())
        .iter()
        .filter_map(|k| parse_key_number(k))
        .map(|id| Ok((id, theme_at(m, id)?)))
        .collect()
}

/// Every theme of `06`, by id.
pub fn read_theme_catalogue(file: &[u8]) -> Result<BTreeMap<u32, Theme>, ScriptError> {
    themes_of(&items(file)?)
}

/// Writes `t` at `06/05/<t.id>` (its old keys replaced; `D8` kept or
/// made) and its name index key, `04`, metadata.
fn put_theme(m: &mut Items, t: &Theme, who: Author<'_>) -> Result<(), ScriptError> {
    let e = theme_entry(t.id)?;
    let h = join(&theme_base(), &[&[HEADER]]);
    marker(m, &theme_base());
    marker(m, &h);
    marker(m, &join(&h, &[&[NAME_INDEX]]));
    let idv = id_value(t.id).ok_or(TableError::NoId)?;
    m.insert(
        ItemKey::value(join(&h, &[&[NAME_INDEX], &collation_key(&t.internal_id).0])),
        idv,
    );
    marker(m, &join(&theme_base(), &[&[ENTRIES]]));
    marker(m, &e);
    let texts = [
        (DISPLAY, Some(&t.name)),
        (LANGUAGE, Some(&t.language)),
        (FAMILY, Some(&t.family)),
        (NAME, Some(&t.internal_id)),
        (PREVIOUS, t.previous_id.as_ref()),
    ];
    for (k, v) in texts {
        set_text(m, &join(&e, &[&[k]]), v.map_or("", String::as_str)).map_err(TableError::from)?;
    }
    for (k, v) in [(K0B, &t.k0b), (K0F, &t.k0f), (K19, &t.k19)] {
        let at = ItemKey::value(join(&e, &[&[k]]));
        match v {
            Some(v) => m.insert(at, v.clone()),
            None => m.remove(&at),
        };
    }
    let p = join(&e, &[&[PREVIEW]]);
    remove_under(m, &p);
    if !t.preview.is_empty() {
        marker(m, &p);
        for (tag, v) in &t.preview {
            match *tag == PNGF {
                true => put_long(m, &join(&p, &[tag]), v)?,
                false => {
                    m.insert(ItemKey::value(join(&p, &[tag])), v.clone());
                }
            }
        }
    }
    put_long(m, &join(&e, &[&[STYLE]]), &t.style)?;
    put_long(m, &join(&e, &[&[META]]), &t.metadata)?;
    m.entry(ItemKey::value(join(&e, &[&[UID]])))
        .or_insert_with(new_uid);
    touch(m, &e, who).map_err(TableError::from)?;
    Ok(())
}

fn header_key(k: u8) -> FullKey {
    join(&theme_base(), &[&[HEADER], &[k]])
}

/// The last theme id given: `06/01/00` (v1.3 §2.8), `06/01/04` (as
/// files before v1.3 had it) and every entry.
fn last_theme_id(m: &Items) -> Result<u32, ScriptError> {
    let h00 = get(m, header_key(0)).and_then(|v| parse_id_value(v));
    let h04 = get(m, header_key(LAST))
        .and_then(|v| Some(u32::from_be_bytes(v.as_slice().try_into().ok()?)));
    Ok(themes_of(m)?
        .into_keys()
        .chain(h00)
        .chain(h04)
        .max()
        .unwrap_or(0))
}

/// The next free theme number: above every id ever given, so a deleted
/// theme's id is not given again (v1.3 §2.8, T22).
fn next_theme_id(m: &Items) -> Result<u32, ScriptError> {
    Ok(last_theme_id(m)? + 1)
}

/// `01/07` of the catalogue at `base`: one empty value per entry. With a
/// theme missing there, FileMaker 26 crashes in Save a Copy as XML.
fn put_ids(m: &mut Items, base: &[Key]) {
    let at = join(base, &[&[HEADER], &[IDS]]);
    remove_under(m, &at);
    marker(m, &at);
    for k in entry_keys(m, base) {
        m.insert(ItemKey::value(join(&at, &[&k])), Vec::new());
    }
}

/// Removes theme `id` from the name index, whatever its key (BaseCraft
/// wrote another one before).
fn unindex(m: &mut Items, id: u32) -> Result<(), ScriptError> {
    let at = join(&theme_base(), &[&[HEADER], &[NAME_INDEX]]);
    let idv = id_value(id).ok_or(TableError::NoId)?;
    m.retain(|k, v| *v != idv || !k.full.starts_with(&at));
    Ok(())
}

/// v1.3 §2.8: header `06/01/00` = the last id given, as an [`id_value`]
/// (`0102`, `0103`; it never goes down), `04` = the number of themes, 4
/// bytes (`00000003`).
fn put_header(m: &mut Items) -> Result<(), ScriptError> {
    put_ids(m, &theme_base());
    let n = u32::try_from(entry_keys(m, &theme_base()).len()).map_err(|_| TableError::NoId)?;
    let last = id_value(last_theme_id(m)?).ok_or(TableError::NoId)?;
    m.insert(ItemKey::value(header_key(0)), last);
    m.insert(ItemKey::value(header_key(LAST)), n.to_be_bytes().to_vec());
    Ok(())
}

fn add_theme_in(m: &mut Items, t: &Theme, who: Author<'_>) -> Result<u32, ScriptError> {
    let id = next_theme_id(m)?;
    put_theme(m, &Theme { id, ..t.clone() }, who)?;
    put_header(m)?;
    Ok(id)
}

/// Adds `t` (its `id` ignored) as a new theme; returns its id.
pub fn add_theme(
    file: &mut Vec<u8>,
    t: &Theme,
    who: Author<'_>,
    storage: Storage,
) -> Result<u32, ScriptError> {
    let before = items(file)?;
    let mut m = before.clone();
    let id = add_theme_in(&mut m, t, who)?;
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(id)
}

/// Rewrites theme `t.id` with `t`.
pub fn write_theme(
    file: &mut Vec<u8>,
    t: &Theme,
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    let before = items(file)?;
    let mut m = before.clone();
    put_theme(&mut m, t, who)?;
    if m != before {
        commit(file, &before, &m, storage).map_err(TableError::from)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- ADD-02

/// `FC03` for now (IO-07 v1.2 §2.5.1): a length byte, then the REC-04
/// timestamp index key, whole seconds. 🔸 UTC: the time zone is not
/// applied (as [`crate::runtime::system_clock`]).
pub fn fc03_now() -> Vec<u8> {
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i128::from(d.as_secs()));
    let day0 = i128::from(cal15::cal::serial(1970, 1, 1) - 1);
    let key = crate::index::timestamp_key(day0 * cal15::cal::DAY_MICROS + unix * 1_000_000);
    [&[key.len() as u8][..], &key].concat()
}

/// The themes *Importer thèmes* offers from `source` (ADD-02 §2.2):
/// its personal ([`Theme::personal`]) themes only.
pub fn importable_themes(source: &[u8]) -> Result<Vec<Theme>, ScriptError> {
    Ok(read_theme_catalogue(source)?
        .into_values()
        .filter(Theme::personal)
        .collect())
}

/// *Importer thèmes…* (ADD-02 §2.3): copies the personal themes `ids` of
/// `source` into `target`, each at the next free number; returns the new
/// numbers in order. Every key of the entry is copied as stored (`0A`…
/// `19`, `FC`, `FC01`, `FC02`, so `10` and `18` keep the theme's identity)
/// except `D8` (new) and `FC03` (now). Sub-nodes `0E`, `16`, `17` are
/// copied byte for byte (🔸 FileMaker re-serialises them). The name index
/// `06/01/01` and the header ([`put_header`]) follow. An empty `ids`
/// (OK greyed) or an id that is not a personal theme of `source` is
/// refused. 🔸 A theme whose `10` is already in `target` is added again,
/// and the name index then points at the new copy.
pub fn import_themes(
    source: &[u8],
    target: &mut Vec<u8>,
    ids: &[u32],
    _who: Author<'_>, // FC / FC01 / FC02 stay the source's (§2.3).
    storage: Storage,
) -> Result<Vec<u32>, ScriptError> {
    if ids.is_empty() {
        return Err(malformed("no theme chosen"));
    }
    let src = items(source)?;
    let offered = themes_of(&src)?;
    let before = items(target)?;
    let mut m = before.clone();
    let mut out = Vec::with_capacity(ids.len());
    for &sid in ids {
        let t = offered
            .get(&sid)
            .filter(|t| t.personal())
            .ok_or(TableError::NotFound(sid))?;
        let id = next_theme_id(&m)?;
        let from = theme_entry(sid)?;
        let to = theme_entry(id)?;
        marker(&mut m, &theme_base());
        marker(&mut m, &join(&theme_base(), &[&[ENTRIES]]));
        for (k, v) in src.range(ItemKey::marker(from.clone())..) {
            if !k.full.starts_with(&from) {
                break;
            }
            let mut k = k.clone();
            k.full.splice(..from.len(), to.iter().cloned());
            m.insert(k, v.clone());
        }
        m.insert(ItemKey::value(join(&to, &[&[UID]])), new_uid());
        m.insert(ItemKey::value(join(&to, &[&[0xFC, 3]])), fc03_now());
        let h = join(&theme_base(), &[&[HEADER]]);
        marker(&mut m, &h);
        marker(&mut m, &join(&h, &[&[NAME_INDEX]]));
        m.insert(
            ItemKey::value(join(&h, &[&[NAME_INDEX], &collation_key(&t.internal_id).0])),
            id_value(id).ok_or(TableError::NoId)?,
        );
        put_header(&mut m)?;
        out.push(id);
    }
    commit(target, &before, &m, storage).map_err(TableError::from)?;
    Ok(out)
}

/// The *Modifier le thème* dialog as a transaction (ADD-02 §2.2 item 4):
/// imports go to a working copy of the file; [`ThemeDialog::commit`]
/// (*OK*) writes it back and applies [`ThemeDialog::selected`] to the
/// current layout, [`ThemeDialog::cancel`] (*Annuler*) drops it.
#[derive(Debug, Clone)]
pub struct ThemeDialog {
    /// The file as the dialog sees it.
    pub work: Vec<u8>,
    /// The theme selected in the list: the last one imported.
    pub selected: Option<u32>,
}

impl ThemeDialog {
    /// Opens the dialog on `file`, with `current` (the layout's theme)
    /// selected.
    pub fn begin(file: &[u8], current: Option<u32>) -> Self {
        Self {
            work: file.to_vec(),
            selected: current,
        }
    }

    /// *Importer thèmes…* inside the dialog ([`import_themes`]); the last
    /// imported theme becomes the selection.
    pub fn import(
        &mut self,
        source: &[u8],
        ids: &[u32],
        who: Author<'_>,
        storage: Storage,
    ) -> Result<Vec<u32>, ScriptError> {
        let new = import_themes(source, &mut self.work, ids, who, storage)?;
        self.selected = new.last().copied().or(self.selected);
        Ok(new)
    }

    /// *OK*: `file` takes the imports, and `layout` (when given) the
    /// selected theme ([`crate::layouts::set_layout_theme`]).
    pub fn commit(
        self,
        file: &mut Vec<u8>,
        layout: Option<u32>,
        who: Author<'_>,
        storage: Storage,
    ) -> Result<(), ScriptError> {
        let mut work = self.work;
        if let (Some(l), Some(t)) = (layout, self.selected) {
            layouts::set_layout_theme(&mut work, l, t, who, storage)?;
        }
        *file = work;
        Ok(())
    }

    /// *Annuler*: nothing reaches the file.
    pub fn cancel(self) {}
}

/// The theme a new layout gets (LAY-04 v1.5 §2.10): the file's default
/// theme (`06/01` key `18`), else the lowest id in `06`, or our
/// [`basecraft_theme`] added to an empty catalogue.
pub(crate) fn layout_theme_in(m: &mut Items, who: Author<'_>) -> Result<u32, ScriptError> {
    let themes = themes_of(m)?;
    let set = get(m, header_key(DEFAULT_THEME))
        .and_then(|v| parse_id_value(v))
        .filter(|id| themes.contains_key(id));
    match set.or(themes.into_keys().next()) {
        Some(id) => Ok(id),
        None => add_theme_in(m, &basecraft_theme(), who),
    }
}

// ---------------------------------------------------------------- 19

/// A font entry `19/05/<2-byte id>` (§2.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Font {
    pub id: u16,
    /// `10`.
    pub name: String,
    /// `03`.
    pub face: Option<String>,
    /// `02`: `0100` / `01FE` (🔸).
    pub kind: Option<Vec<u8>>,
}

fn fonts_of(m: &Items) -> BTreeMap<u16, Font> {
    let base = vec![vec![FONTS]];
    entry_keys(m, &base)
        .into_iter()
        .filter_map(|k| {
            let id = u16::from_be_bytes(k.as_slice().try_into().ok()?);
            let e = join(&base, &[&[ENTRIES], &k]);
            let font = Font {
                id,
                name: get_text(m, &join(&e, &[&[NAME]]))?,
                face: get_text(m, &join(&e, &[&[FACE]])),
                kind: get(m, join(&e, &[&[FONT_KIND]])).cloned(),
            };
            Some((id, font))
        })
        .collect()
}

/// The font catalogue `19`, by id.
pub fn read_fonts(file: &[u8]) -> Result<BTreeMap<u16, Font>, ScriptError> {
    Ok(fonts_of(&items(file)?))
}

pub(crate) fn ensure_font_in(
    m: &mut Items,
    name: &str,
    face: Option<&str>,
) -> Result<u16, ScriptError> {
    let all = fonts_of(m);
    if let Some(f) = all
        .values()
        .find(|f| f.name == name && f.face.as_deref() == face)
    {
        return Ok(f.id);
    }
    let id = match all.keys().next_back() {
        Some(&n) => n.checked_add(1).ok_or(TableError::NoId)?,
        None => 0,
    };
    let base = vec![vec![FONTS]];
    let h = join(&base, &[&[HEADER]]);
    marker(m, &base);
    marker(m, &h);
    marker(m, &join(&h, &[&[NAME_INDEX]]));
    let key = id.to_be_bytes();
    m.insert(
        ItemKey::value(join(
            &h,
            &[&[NAME_INDEX], &collation_key(face.unwrap_or(name)).0],
        )),
        [&[2u8][..], &key].concat(),
    );
    m.insert(
        ItemKey::value(join(&h, &[&[LAST]])),
        u32::from(id).to_be_bytes().to_vec(),
    );
    marker(m, &join(&base, &[&[ENTRIES]]));
    let e = join(&base, &[&[ENTRIES], &key]);
    marker(m, &e);
    set_text(m, &join(&e, &[&[NAME]]), name).map_err(TableError::from)?;
    if let Some(f) = face {
        set_text(m, &join(&e, &[&[FACE]]), f).map_err(TableError::from)?;
    }
    m.insert(ItemKey::value(join(&e, &[&[FONT_KIND]])), vec![1, 0]);
    put_ids(m, &base);
    Ok(id)
}

/// The id of font `name` / `face` in `19`, added when missing.
pub fn ensure_font(
    file: &mut Vec<u8>,
    name: &str,
    face: Option<&str>,
    storage: Storage,
) -> Result<u16, ScriptError> {
    let before = items(file)?;
    let mut m = before.clone();
    let id = ensure_font_in(&mut m, name, face)?;
    if m != before {
        commit(file, &before, &m, storage).map_err(TableError::from)?;
    }
    Ok(id)
}

// ---------------------------------------------------------------- §2.5

/// `FM-` + a new GUID in upper case with dashes.
pub fn new_style_id() -> String {
    format!("FM-{}", guid())
}

fn guid() -> String {
    let h: String = new_uid().iter().map(|b| format!("{b:02X}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

/// *Enreg. sous Nv style…* `name` on `object` of layout `layout`, then
/// *Enreg. modif. dans thème* (§2.5), on the layout's theme, which must
/// be ours ([`decode_styles`]). The object gets 5.2 and 5.4, its local
/// properties move into the new style (5.1 back to `{613: rotation}`) and
/// the flags are kept; the theme becomes file-personal (new `10`,
/// `18`, `19`, `0D`; first save only) with `16` / `17` rewritten; its id
/// and `0A` are kept. Returns the style's `FM-` id.
pub fn save_style_to_theme(
    file: &mut Vec<u8>,
    layout: u32,
    object: u32,
    name: &str,
    who: Author<'_>,
    storage: Storage,
) -> Result<String, ScriptError> {
    let mut out = String::new();
    layouts::edit_layout(file, layout, who, storage, |m, e| {
        let theme = get(m, join(e, &[&[K0B]]))
            .and_then(|v| parse_id_value(v))
            .ok_or(malformed("layout theme"))?;
        let mut t = theme_at(m, theme)?;
        let mut styles = t.styles().ok_or(malformed("not a BaseCraft theme"))?;
        let mut s = current_style(m, e, object)?;
        let id = new_style_id();
        let mut props = s.local.clone();
        props.remove(&PROP_ROTATION);
        styles.push(Style {
            class: s.class.unwrap_or_default(),
            custom: Some(id.clone()),
            name: Some(name.to_string()),
            props,
        });
        t.style = encode_styles(&styles);
        t.metadata = encode_metadata(&styles);
        if !t.personal() {
            t.previous_id = Some(std::mem::replace(
                &mut t.internal_id,
                format!("{CUSTOM_ID_PREFIX}{}", guid()),
            ));
            t.k19 = Some(t.k0b.clone().unwrap_or_else(|| vec![0, 0, 0, 6]));
            t.family = CUSTOM_FAMILY.into();
        }
        put_theme(m, &t, who)?;
        s.custom = Some(id.clone());
        s.name = Some(name.to_string());
        s.local.retain(|&n, _| n == PROP_ROTATION);
        s.local.entry(PROP_ROTATION).or_insert(Prop::Int(0));
        put_object_style(m, e, object, &s)?;
        out = id;
        Ok(())
    })?;
    Ok(out)
}

// ---------------------------------------------------------------- §2.7

/// v1.2 §2.7 *Enreg. sous nv thème…* `name` from theme `from`: a new
/// entry, a copy of `from` with `0A` = `name`, `0D` = [`CUSTOM_FAMILY`],
/// `10` = a new identifier ([`CUSTOM_ID_PREFIX`] + a GUID, 63 bytes),
/// `18` = `from`'s identifier, `19` = a copy of `0B`, `0F` = `00000002`;
/// `16`, `17` and the preview copied. The header follows ([`put_header`],
/// a name index entry). Returns its id; switching
/// the current layout to it is the caller's ([`layouts::set_layout_theme`]),
/// the other layouts keep their theme.
pub fn save_as_new_theme(
    file: &mut Vec<u8>,
    from: u32,
    name: &str,
    who: Author<'_>,
    storage: Storage,
) -> Result<u32, ScriptError> {
    let before = items(file)?;
    let mut m = before.clone();
    if !themes_of(&m)?.contains_key(&from) {
        return Err(TableError::NotFound(from).into());
    }
    let base = theme_at(&m, from)?;
    let t = Theme {
        name: name.into(),
        family: CUSTOM_FAMILY.into(),
        internal_id: format!("{CUSTOM_ID_PREFIX}{}", guid()),
        previous_id: Some(base.internal_id.clone()),
        k19: base.k0b.clone(),
        k0f: Some(vec![0, 0, 0, 2]),
        ..base
    };
    let id = add_theme_in(&mut m, &t, who)?;
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(id)
}

/// v1.2 §2.7 *Renommer thème…* `name`: only `0A` changes, and the
/// entry's metadata (`FC`); the id, `10` and `18` stay.
pub fn rename_theme(
    file: &mut Vec<u8>,
    id: u32,
    name: &str,
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    let before = items(file)?;
    let mut m = before.clone();
    if !themes_of(&m)?.contains_key(&id) {
        return Err(TableError::NotFound(id).into());
    }
    let e = theme_entry(id)?;
    set_text(&mut m, &join(&e, &[&[DISPLAY]]), name).map_err(TableError::from)?;
    touch(&mut m, &e, who).map_err(TableError::from)?;
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(())
}

// ---------------------------------------------------------------- §2.8

/// v1.3 §2.8: header `06/01` key `18`.
const DEFAULT_THEME: u8 = 0x18;

/// v1.3 §2.8 *Thème par défaut*: `06/01/18` read as an id value; without
/// it (a file BaseCraft made), the lowest theme id.
pub fn default_theme(file: &[u8]) -> Result<Option<u32>, ScriptError> {
    let m = items(file)?;
    let set = get(&m, header_key(DEFAULT_THEME)).and_then(|v| parse_id_value(v));
    Ok(set.or(themes_of(&m)?.into_keys().next()))
}

/// v1.3 §2.8 *Définir par défaut*: `06/01/18` = theme `id` (`0101` →
/// `0102`, T20). No layout changes theme.
pub fn set_default_theme(file: &mut Vec<u8>, id: u32, storage: Storage) -> Result<(), ScriptError> {
    let before = items(file)?;
    let mut m = before.clone();
    if !themes_of(&m)?.contains_key(&id) {
        return Err(TableError::NotFound(id).into());
    }
    m.insert(
        ItemKey::value(header_key(DEFAULT_THEME)),
        id_value(id).ok_or(TableError::NoId)?,
    );
    if m != before {
        commit(file, &before, &m, storage).map_err(TableError::from)?;
    }
    Ok(())
}

/// The layouts of `file` in display order with their theme ids.
pub fn layout_themes(file: &[u8]) -> Result<Vec<(String, Option<u32>)>, ScriptError> {
    let all = layouts::read_layouts(file)?;
    Ok(layouts::read_layout_list(file)?
        .into_iter()
        .filter_map(|(id, name)| Some((name, all.get(&id)?.theme)))
        .collect())
}

/// v1.3 §2.8 *Dupliquer*: a copy of theme `from` named « <name> Copie »
/// (`suffix`), made in the file as *Enreg. sous nv thème…* makes one
/// ([`save_as_new_theme`]: its own `10`, `18` = `from`'s identifier,
/// `0D` = [`CUSTOM_FAMILY`], `16` / `17` / preview copied). No layout
/// takes it. Returns its id.
pub fn duplicate_theme(
    file: &mut Vec<u8>,
    from: u32,
    suffix: &str,
    who: Author<'_>,
    storage: Storage,
) -> Result<u32, ScriptError> {
    let name = read_theme_catalogue(file)?
        .remove(&from)
        .ok_or(TableError::NotFound(from))?
        .name;
    save_as_new_theme(file, from, &format!("{name} {suffix}"), who, storage)
}

/// v1.3 §2.8 *Supprimer*: a theme a layout uses is not deleted, and the
/// name of the first such layout (display order) comes back
/// (`Ok(Some(layout))`, T21). Else the entry and its name index key go,
/// `04` (the count) follows, `00` keeps the last id given (T22: an id is
/// not reused), and a default `18` on it moves to the lowest theme left
/// (« `Oui` went back to `[Bleu sommet]` »).
pub fn delete_theme(
    file: &mut Vec<u8>,
    id: u32,
    storage: Storage,
) -> Result<Option<String>, ScriptError> {
    if let Some((name, _)) = layout_themes(file)?
        .into_iter()
        .find(|(_, t)| *t == Some(id))
    {
        return Ok(Some(name));
    }
    let before = items(file)?;
    let mut m = before.clone();
    if !themes_of(&m)?.contains_key(&id) {
        return Err(TableError::NotFound(id).into());
    }
    let last = last_theme_id(&m)?;
    remove_under(&mut m, &theme_entry(id)?);
    let idv = id_value(id).ok_or(TableError::NoId)?;
    unindex(&mut m, id)?;
    put_ids(&mut m, &theme_base());
    let n = u32::try_from(entry_keys(&m, &theme_base()).len()).map_err(|_| TableError::NoId)?;
    m.insert(
        ItemKey::value(header_key(0)),
        id_value(last).ok_or(TableError::NoId)?,
    );
    m.insert(ItemKey::value(header_key(LAST)), n.to_be_bytes().to_vec());
    if get(&m, header_key(DEFAULT_THEME)) == Some(&idv)
        && let Some(first) = themes_of(&m)?.into_keys().next()
    {
        m.insert(
            ItemKey::value(header_key(DEFAULT_THEME)),
            id_value(first).ok_or(TableError::NoId)?,
        );
    }
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(None)
}

// ---------------------------------------------------------------- §2.9

/// v1.4 §2.9: key `21` of a layout entry `04/05/<layout>`, the theme
/// changes the layout holds until *Enreg. modif. dans thème*.
pub const PENDING: u8 = 0x21;

/// The styles key `21` holds as deleted: each field 3 { 1 = the style's
/// key, 3 = a number, `54` in the test (🔸; BaseCraft writes the style's
/// class there) }.
pub fn deleted_styles(raw: &[u8]) -> Vec<(String, u64)> {
    let Some(b) = Block::decode(raw) else {
        return Vec::new();
    };
    b.all(3)
        .filter_map(|v| {
            let Value::Bytes(r) = v else { return None };
            let r = Block::decode(r)?;
            let key = String::from_utf8_lossy(r.bytes(1)?).into_owned();
            Some((key, r.int(3).unwrap_or(0)))
        })
        .collect()
}

/// *Supprimer style* `key` (of class `class`): key `21` with one more
/// field 3, the bytes before it kept (T26: `1A 15 0A 11` + the 17-byte
/// key + `18 36`).
pub fn with_deleted_style(raw: &[u8], key: &str, class: u64) -> Vec<u8> {
    let e = Block(vec![
        (1, Value::Bytes(key.as_bytes().to_vec())),
        (3, Value::Int(class)),
    ]);
    [raw, &Block(vec![(3, nested(&e))]).encode()].concat()
}

/// v1.4 §2.9 *Enreg. modif. dans thème*, *Enregistrer*, on layout
/// `layout`: the styles its key `21` deletes leave its theme's `16` /
/// `17` (BaseCraft's themes only: a Claris theme's style data is not
/// read), and key `21` is emptied (length 0). The theme entry is
/// rewritten in place (id and `0A` kept); a theme not yet made in the
/// file becomes one: `0D` = [`CUSTOM_FAMILY`], a new `10`, `18` = the old
/// `10`, `19` = `00000001`, its name index entry rewritten. 🔸 The preview
/// `0E` is kept as it was (BaseCraft draws none).
pub fn save_theme_changes(
    file: &mut Vec<u8>,
    layout: u32,
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    layouts::edit_layout(file, layout, who, storage, |m, e| {
        let pending = join(e, &[&[PENDING]]);
        let gone: Vec<String> = get(m, pending.clone())
            .map(|v| deleted_styles(v))
            .unwrap_or_default()
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        let theme = get(m, join(e, &[&[K0B]]))
            .and_then(|v| parse_id_value(v))
            .ok_or(malformed("layout theme"))?;
        let mut t = theme_at(m, theme)?;
        if let Some(mut styles) = t.styles() {
            styles.retain(|s| !s.custom.as_ref().is_some_and(|c| gone.contains(c)));
            t.style = encode_styles(&styles);
            t.metadata = encode_metadata(&styles);
        }
        if !t.personal() {
            let old =
                std::mem::replace(&mut t.internal_id, format!("{CUSTOM_ID_PREFIX}{}", guid()));
            unindex(m, t.id)?;
            t.previous_id = Some(old);
            t.k19 = Some(vec![0, 0, 0, 1]);
            t.family = CUSTOM_FAMILY.into();
        }
        put_theme(m, &t, who)?;
        m.insert(ItemKey::value(pending), Vec::new());
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::header::Header;
    use crate::layouts::{NewKind, create_layout};
    use crate::tree::build_items;

    const WHO: Author<'static> = Author {
        user: "user1ab",
        account: "Admin",
    };

    /// LAY-04 v1.4 T26: key `21` = `1A 15 0A 11` + the 17-byte key +
    /// `18 36`, read back; a second deletion is appended.
    #[test]
    fn t26_key_21_bytes() {
        let key = "abcdefghijklmnopq";
        let b = with_deleted_style(&[], key, 54);
        let want = [&[0x1A, 0x15, 0x0A, 0x11][..], key.as_bytes(), &[0x18, 0x36]].concat();
        assert_eq!(b, want);
        assert_eq!(deleted_styles(&b), [(key.to_string(), 54)]);
        let two = with_deleted_style(&b, "x", 61);
        assert_eq!(&two[..b.len()], &b[..]);
        assert_eq!(deleted_styles(&two).len(), 2);
        assert!(deleted_styles(&[]).is_empty());
    }

    /// T26 / T28: a style deleted on layout `CP` leaves the theme entry
    /// as it was; *Enreg. modif. dans thème* drops the style, keeps the
    /// id and `0A`, makes the theme the file's own (`0D`, new `10`, `18` =
    /// the old `10`, `19` = 1, name index entry moved) and empties key
    /// `21` (length 0).
    #[test]
    fn t28_save_theme_changes() {
        let st = Storage::default();
        let mut f = build_items(Header::new(0x1000), &[], st).unwrap();
        let l = create_layout(&mut f, "CP", 1_065_089, NewKind::Form, true, None, WHO, st).unwrap();
        let (id, mut t) = read_theme_catalogue(&f).unwrap().pop_first().unwrap();
        let mut styles = t.styles().unwrap();
        let key = new_style_id();
        styles.push(Style {
            class: CLASS_RECTANGLE,
            custom: Some(key.clone()),
            name: Some("Noir".into()),
            props: BTreeMap::new(),
        });
        t.style = encode_styles(&styles);
        t.metadata = encode_metadata(&styles);
        write_theme(&mut f, &t, WHO, st).unwrap();
        let before = read_theme_catalogue(&f).unwrap().remove(&id).unwrap();
        assert!(!before.personal());
        let mut pending = FullKey::new();
        layouts::edit_layout(&mut f, l, WHO, st, |m, e| {
            pending = join(e, &[&[PENDING]]);
            m.insert(
                ItemKey::value(pending.clone()),
                with_deleted_style(&[], &key, 51),
            );
            Ok(())
        })
        .unwrap();
        assert_eq!(read_theme_catalogue(&f).unwrap()[&id], before);
        save_theme_changes(&mut f, l, WHO, st).unwrap();
        let after = read_theme_catalogue(&f).unwrap().remove(&id).unwrap();
        assert_eq!(after.name, before.name);
        assert_eq!(after.family, CUSTOM_FAMILY);
        assert_ne!(after.internal_id, before.internal_id);
        assert_eq!(
            after.previous_id.as_deref(),
            Some(before.internal_id.as_str())
        );
        assert_eq!(after.k19, Some(vec![0, 0, 0, 1]));
        let left = after.styles().unwrap();
        assert!(
            left.iter()
                .all(|s| s.custom.as_deref() != Some(key.as_str()))
        );
        assert_eq!(left.len(), styles.len() - 1);
        let m = items(&f).unwrap();
        assert_eq!(get(&m, pending), Some(&Vec::new()));
        let index = |n: &str| {
            let k = join(
                &theme_base(),
                &[&[HEADER], &[NAME_INDEX], &collation_key(n).0],
            );
            get(&m, k).cloned()
        };
        assert_eq!(index(&before.internal_id), None);
        assert_eq!(index(&after.internal_id), id_value(id));
        // `06/01/07` lists the themes, `19/01/07` the fonts.
        let mut m = m;
        let new = add_theme_in(&mut m, &basecraft_theme(), WHO).unwrap();
        ensure_font_in(&mut m, "A new font", None).unwrap();
        for base in [theme_base(), vec![vec![FONTS]]] {
            let ids = join(&base, &[&[HEADER], &[IDS]]);
            let listed: Vec<Key> = m
                .keys()
                .filter(|k| k.full.len() == 4 && k.full.starts_with(&ids))
                .map(|k| k.full[3].clone())
                .collect();
            assert_eq!(listed, entry_keys(&m, &base));
            assert!(listed.len() > 1 || base != theme_base());
        }
        assert!(new > id);
    }
}
