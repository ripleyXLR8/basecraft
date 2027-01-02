//! SCR-04 v1.1 §2.5: layout and object script triggers, stored in the
//! layout's node `04/05/<layout>/30` and the object's node
//! `04/05/<layout>/05/<object>/30`.
//!
//! - `30/04`: the number of triggers, 2 bytes;
//! - `30/05/<event>`: one entry per trigger, keyed by the event number on
//!   2 bytes; its `01` is the 16-byte value [`Trigger::encode`], its `31`
//!   the parameter calculation (CAL-42a `04` / `05` / `06`).
//!
//! The firing itself is in [`crate::runtime`]. Choices (🔸):
//! - a script identifier of 16 512 or more (a 3-byte key number, v1.2
//!   §2.5 tested up to 16 511) is written in the same form, one byte
//!   longer;
//! - bytes 5–8 (a file reference, probably) and 10–15 are kept opaque;
//! - an entry whose `01` is not in this form is skipped when read, except
//!   the older form v1.3 §2.5 lets a reader accept (event, script, then
//!   only 4 bytes): its modes are those 4 bytes as a number (`00000001`
//!   browse), its file reference and tail zeros; it is written back in
//!   the 16-byte form;
//! - writing replaces the whole `30` node; no trigger removes it; the
//!   layout's `FC` is touched as for any layout change;
//! - LAY-01 v1.5 (Y05): writing a layout's triggers also sets its catalog
//!   summary `04/01/07/<layout>/30` to their count (4 bytes).

use std::collections::BTreeMap;

use crate::layouts::{edit_layout, entry_path, knum, objects_of};
use crate::scripts::{Calc, ScriptError, read_cut, write_cut};
use crate::stream::{FileError, Key};
use crate::tables::{Author, Items, TableError, items, join, marker, remove_under};
use crate::tree::ItemKey;
use crate::update::Layout as Storage;

/// Layout events (§2.1).
pub const ON_LAYOUT_ENTER: u16 = 101;
pub const ON_LAYOUT_KEYSTROKE: u16 = 102;
pub const ON_RECORD_LOAD: u16 = 103;
pub const ON_RECORD_COMMIT: u16 = 104;
pub const ON_RECORD_REVERT: u16 = 105;
pub const ON_MODE_ENTER: u16 = 106;
pub const ON_MODE_EXIT: u16 = 107;
pub const ON_LAYOUT_EXIT: u16 = 109;
pub const ON_VIEW_CHANGE: u16 = 110;
pub const ON_LAYOUT_SIZE_CHANGE: u16 = 111;
/// Object events (§2.1).
pub const ON_OBJECT_ENTER: u16 = 1;
pub const ON_OBJECT_EXIT: u16 = 2;
pub const ON_OBJECT_MODIFY: u16 = 3;
pub const ON_OBJECT_SAVE: u16 = 4;
pub const ON_OBJECT_KEYSTROKE: u16 = 5;
pub const ON_OBJECT_VALIDATE: u16 = 6;

/// Mode bits (byte 9).
pub const BROWSE: u8 = 0x01;
pub const FIND: u8 = 0x02;
pub const PREVIEW: u8 = 0x04;

const NODE: u8 = 0x30;
const COUNT: u8 = 0x04;
const ENTRIES: u8 = 0x05;
const VALUE: u8 = 0x01;
const PARAM: u8 = 0x31;
const PER_OBJECT: u8 = 0x05;

/// One trigger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trigger {
    pub event: u16,
    pub script: u32,
    /// Bytes 5–8, `00000000` (🔸 the file of a script in another file).
    pub file_ref: [u8; 4],
    /// [`BROWSE`] | [`FIND`] | [`PREVIEW`].
    pub modes: u8,
    /// Bytes 10–15, zeros (🔸).
    pub tail: [u8; 6],
    pub param: Option<Calc>,
}

impl Trigger {
    /// A new trigger as the dialogs make it: browse only, except
    /// OnModeEnter and OnModeExit (all three modes).
    pub fn new(event: u16, script: u32, param: Option<Calc>) -> Self {
        let modes = if matches!(event, ON_MODE_ENTER | ON_MODE_EXIT) {
            BROWSE | FIND | PREVIEW
        } else {
            BROWSE
        };
        Self {
            event,
            script,
            file_ref: [0; 4],
            modes,
            tail: [0; 6],
            param,
        }
    }

    /// Decodes key `01`, field by field (v1.2 §2.5: the script is a
    /// length byte, then a key in the key-number form, `03 02 80 23` =
    /// 163); `None` when it is not in that form.
    pub fn decode(v: &[u8], param: Option<Calc>) -> Option<Self> {
        let (ev, r) = v.split_first_chunk::<2>()?;
        let (&n, r) = r.split_first()?;
        let (id, r) = r.split_at_checked(usize::from(n))?;
        let script = crate::tables::parse_id_value(id)?;
        // v1.3 §2.5: the older form, 4 bytes after the script (🔸).
        if let Ok(&[0, 0, 0, modes]) = <&[u8; 4]>::try_from(r) {
            return Some(Self {
                event: u16::from_be_bytes(*ev),
                script,
                file_ref: [0; 4],
                modes,
                tail: [0; 6],
                param,
            });
        }
        let (file_ref, r) = r.split_first_chunk::<4>()?;
        let (&modes, r) = r.split_first()?;
        let tail: [u8; 6] = r.try_into().ok()?;
        Some(Self {
            event: u16::from_be_bytes(*ev),
            script,
            file_ref: *file_ref,
            modes,
            tail,
            param,
        })
    }

    /// Key `01`: 16 bytes for a script below 128, 17 from 128 to 16 511
    /// (v1.2 §2.5).
    pub fn encode(&self) -> Vec<u8> {
        let mut out = self.event.to_be_bytes().to_vec();
        out.extend(crate::scripts::length_prefixed(self.script).unwrap_or_default());
        out.extend_from_slice(&self.file_ref);
        out.push(self.modes);
        out.extend_from_slice(&self.tail);
        out
    }
}

/// The triggers under node `at` (`…/30`), by event.
fn read_at(m: &Items, at: &[Key]) -> Vec<Trigger> {
    let e = join(at, &[&[ENTRIES]]);
    crate::tables::under(m, &e)
        .filter(|(k, _)| {
            k.full.len() == e.len() + 2 && k.full.starts_with(&e) && k.full[e.len() + 1] == [VALUE]
        })
        .filter_map(|(k, v)| {
            let p = join(&k.full[..=e.len()], &[&[PARAM]]);
            let form = |k: u8| read_cut(m, &join(&p, &[&[k]])).ok().flatten();
            let param = form(0x06).map(|exec| Calc {
                source: form(0x05).unwrap_or_default(),
                exec,
            });
            Trigger::decode(v, param)
        })
        .collect()
}

fn write_at(m: &mut Items, at: &[Key], triggers: &[Trigger]) -> Result<(), ScriptError> {
    remove_under(m, at);
    if triggers.is_empty() {
        return Ok(());
    }
    let n = u16::try_from(triggers.len()).map_err(|_| ScriptError::Malformed("triggers"))?;
    marker(m, at);
    m.insert(
        ItemKey::value(join(at, &[&[COUNT]])),
        n.to_be_bytes().to_vec(),
    );
    let e = join(at, &[&[ENTRIES]]);
    marker(m, &e);
    for t in triggers {
        let te = join(&e, &[&t.event.to_be_bytes()]);
        marker(m, &te);
        m.insert(ItemKey::value(join(&te, &[&[VALUE]])), t.encode());
        if let Some(c) = &t.param {
            let p = join(&te, &[&[PARAM]]);
            marker(m, &p);
            m.insert(ItemKey::value(join(&p, &[&[0x04]])), vec![0x01, 0x00]);
            write_cut(m, &join(&p, &[&[0x05]]), &c.source)?;
            write_cut(m, &join(&p, &[&[0x06]]), &c.exec)?;
        }
    }
    Ok(())
}

#[test]
fn a_long_parameter_is_cut() {
    let calc = |n| Calc {
        source: vec![7; n],
        exec: vec![9; n + 1],
    };
    for n in [10, 1000, 2500] {
        let t = [Trigger::new(ON_LAYOUT_ENTER, 1, Some(calc(n)))];
        let mut m = Items::new();
        write_at(&mut m, &[vec![1]], &t).unwrap();
        assert_eq!(read_at(&m, &[vec![1]]), t);
        assert!(m.values().all(|v| v.len() <= 1000));
    }
}

/// Triggers by (layout, object); object `None` is the layout's own.
pub type Triggers = BTreeMap<(u32, Option<u32>), Vec<Trigger>>;

/// Every layout and object trigger of the file, by (layout, object);
/// `None` is the layout's own.
pub fn read_triggers(file: &[u8]) -> Result<Triggers, FileError> {
    Ok(triggers_in(&crate::tables::items_under(
        file,
        &[vec![crate::layouts::LAYOUTS]],
    )?))
}

/// [`read_triggers`] over the items of `04`.
pub(crate) fn triggers_in(m: &Items) -> Triggers {
    let n = crate::tables::parse_key_number;
    let mut out: BTreeMap<_, Vec<Trigger>> = BTreeMap::new();
    for k in m.keys() {
        // 04/05/<l>/30/04 or 04/05/<l>/05/<o>/30/04: one per node.
        let f = &k.full;
        let at = match f.as_slice() {
            [a, b, l, t, c] if *a == [4] && *b == [5] && *t == [NODE] && *c == [COUNT] => {
                n(l).map(|l| (l, None))
            }
            [a, b, l, p, o, t, c]
                if *a == [4]
                    && *b == [5]
                    && *p == [PER_OBJECT]
                    && *t == [NODE]
                    && *c == [COUNT] =>
            {
                n(l).zip(n(o)).map(|(l, o)| (l, Some(o)))
            }
            _ => None,
        };
        if let Some(key) = at {
            out.insert(key, read_at(m, &f[..f.len() - 1]));
        }
    }
    out
}

fn node(layout: u32, object: Option<u32>) -> Result<Vec<Key>, ScriptError> {
    let e = entry_path(layout)?;
    Ok(match object {
        None => join(&e, &[&[NODE]]),
        Some(o) => join(&e, &[&[PER_OBJECT], &knum(o)?, &[NODE]]),
    })
}

/// The triggers of layout `layout` (`object` `None`) or of one of its
/// objects.
pub fn triggers_of(
    file: &[u8],
    layout: u32,
    object: Option<u32>,
) -> Result<Vec<Trigger>, ScriptError> {
    Ok(read_at(&items(file)?, &node(layout, object)?))
}

/// Replaces the triggers of layout `layout` (`object` `None`) or of one of
/// its objects (which must exist).
pub fn set_triggers(
    file: &mut Vec<u8>,
    layout: u32,
    object: Option<u32>,
    triggers: &[Trigger],
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    let at = node(layout, object)?;
    edit_layout(file, layout, who, storage, |m, e| {
        if let Some(o) = object {
            objects_of(m, e)?
                .get(o)
                .ok_or(ScriptError::Table(TableError::NotFound(o)))?;
        } else {
            // LAY-01 v1.5 §2.1 (Y05): the catalog summary's `30` = the
            // number of layout triggers, 4 bytes.
            let n =
                u32::try_from(triggers.len()).map_err(|_| ScriptError::Malformed("triggers"))?;
            let s = join(&[vec![4], vec![1], vec![7]], &[&knum(layout)?, &[NODE]]);
            m.insert(ItemKey::value(s), n.to_be_bytes().to_vec());
        }
        write_at(m, &at, triggers)
    })
}
