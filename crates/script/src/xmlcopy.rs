//! Save a Copy as XML (IO-07) through `fmstore::xmlcopy`: the menu item,
//! the step (code 3), `basecraft-cli save-xml` and MCP `save_xml` all
//! call [`save_as_xml`]. Calculation texts are `fmp12`'s decompiler
//! output ([`fmp12::calc::decompile`]) of each CAL-42a source form.

use fmformula::{Form, Tok};
use fmp12::calc::FileNames;

/// The XML structure of `file` (as saved), its
/// [`fmp12::File::external_tables`] naming the other files' fields;
/// `file_name` is the root's `File`, with its extension.
pub fn save_as_xml(
    file: &fmp12::File,
    file_name: &str,
    details: bool,
    binary: bool,
) -> Result<String, String> {
    let names = FileNames::load(file).map_err(|e| e.to_string())?;
    let text = |src: &[u8]| calc_text(src, &names);
    let o = fmstore::xmlcopy::Options {
        file_name,
        include_details: details,
        binary_under_lo: binary,
        calc_text: Some(&text),
        ..Default::default()
    };
    fmstore::xmlcopy::save_as_xml(file.bytes(), &o).map_err(|e| e.to_string())
}

/// A source form as text, line breaks as LF like the document's other
/// multi-line texts (IO-07 §2.2); unreadable forms are empty.
pub fn calc_text(src: &[u8], names: &FileNames) -> String {
    // ponytail: the callback gets no context occurrence; an unqualified
    // reference is always one of the context's fields (the `04` flag marks
    // `TO::Field` as typed), so the first one names it. Pass the context
    // through `Options` if a formula ever mixes unflagged occurrences.
    let context = fmformula::decode(src, Form::Source)
        .ok()
        .and_then(|toks| {
            toks.iter().find_map(|t| match t {
                Tok::Field {
                    qualified: false,
                    r,
                    ..
                } => Some(r.occurrence),
                _ => None,
            })
        })
        .unwrap_or(0);
    fmp12::calc::decompile(src, context, names)
        .unwrap_or_default()
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}
