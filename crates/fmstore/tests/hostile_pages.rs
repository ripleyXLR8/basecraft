//! Hand-made pages that name themselves or nest without end: an error,
//! never a hang or a huge allocation.
#![allow(clippy::panic)]

mod common;

use common::{PAGE, root_data, spec_page, spec_page0};
use fmstore::stream::{FileError, StreamErrorKind, decode};
use fmstore::tree::leaf_starts;

/// Five index levels, each page's 200 entries naming the one page below:
/// 200^5 leaf entries if each is followed.
#[test]
fn index_page_named_many_times() {
    let mut f = spec_page0(0x100, None);
    for (p, kind) in [(1u32, 5u16), (2, 4), (3, 3), (4, 2), (5, 1)] {
        let prev = if p == 1 { 6 } else { 0 };
        f.extend(spec_page(
            0,
            prev,
            kind,
            0x90 + p,
            &root_data(&[p + 1; 200]),
        ));
    }
    f.extend(spec_page(0, 0, 0, 0x96, &[0x28, 0, 1, 0x01, 1, 7]));
    assert_eq!(f.len(), 7 * PAGE);
    assert!(matches!(
        leaf_starts(&f),
        Err(FileError::Shared { page: 2 })
    ));
    assert!(!fmstore::recover::check(&f).ok());
}

/// A page of pushes and two-byte values.
#[test]
fn endless_path() {
    let page = [[0x20, 1].repeat(1000), [0x00, 1].repeat(1000)].concat();
    let e = decode(&page).map(|i| i.len());
    assert!(matches!(e, Err(e) if e.kind == StreamErrorKind::TooDeep && e.offset == 128));
    let page = [[0x20, 1].repeat(64), [0x00, 1].repeat(1000)].concat();
    assert_eq!(decode(&page).map(|i| i.len()), Ok(1064));
}
