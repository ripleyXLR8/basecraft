//! Platform, service and container functions. Those that need the device,
//! the window or a model go through [`Context::host_function`]
//! (crate::Context::host_function) and fail with "not available" (error 3)
//! by default; the rest are computed here.

use super::{int, txt};
use crate::error::EvalError;
use crate::eval::{Evaluator, R, unavailable};
use crate::num;
use crate::value::{Container, Value};

/// Functions FileMaker Pro on a desktop answers with empty text, not an
/// error, when there is nothing to report (oracle on Windows).
const EMPTY_BY_DEFAULT: [&str; 2] = ["ListPersistentDataIDs", "GetLayoutObjectAttribute"];

fn host(ev: &mut Evaluator, name: &str, a: &[Value]) -> R {
    ev.ctx.host_function(name, a).unwrap_or_else(|| {
        if EMPTY_BY_DEFAULT.contains(&name) {
            return Ok(Value::empty());
        }
        // CAL-21 §2.5: no add-on is installed and no layout object UUID is
        // known here, so every id is one not found.
        let arg = a.first().map(Value::to_text).unwrap_or_default();
        match name {
            "GetLayoutObjectOwnerInfo" | "GetAddonInfo" => {
                Ok(match cal01::misc::not_found(name, &arg) {
                    Ok(v) => Value::text(v.to_text(fmlocale::en_us())),
                    Err(_) => Value::text("?"),
                })
            }
            _ => Err(unavailable(name)),
        }
    })
}

macro_rules! host_fns {
    ($($f:ident => $name:literal),* $(,)?) => {
        $(pub fn $f(ev: &mut Evaluator, a: &[Value]) -> R {
            host(ev, $name, a)
        })*
        /// The functions left to [`crate::Context::host_function`].
        #[cfg(test)]
        pub(crate) const HOST_FUNCTIONS: &[&str] = &[$($name),*];
    };
}

host_fns! {
    get_live_text => "GetLiveText",
    get_live_text_as_json => "GetLiveTextAsJSON",
    get_text_from_pdf => "GetTextFromPDF",
    get_embedding => "GetEmbedding",
    get_token_count => "GetTokenCount",
    compute_model => "ComputeModel",
    predict_from_model => "PredictFromModel",
    get_model_attributes => "GetModelAttributes",
    get_rag_space_info => "GetRAGSpaceInfo",
}

// Answered by the script host (`script::Engine`, in scripts and the Data
// Viewer); outside a script they keep the defaults above.

pub fn get_layout_object_owner_info(ev: &mut Evaluator, a: &[Value]) -> R {
    host(ev, "GetLayoutObjectOwnerInfo", a)
}

pub fn get_addon_info(ev: &mut Evaluator, a: &[Value]) -> R {
    host(ev, "GetAddonInfo", a)
}

pub fn get_persistent_data(ev: &mut Evaluator, a: &[Value]) -> R {
    host(ev, "GetPersistentData", a)
}

pub fn list_persistent_data_ids(ev: &mut Evaluator, a: &[Value]) -> R {
    host(ev, "ListPersistentDataIDs", a)
}

pub fn get_layout_object_attribute(ev: &mut Evaluator, a: &[Value]) -> R {
    host(ev, "GetLayoutObjectAttribute", a)
}

// ---- embeddings ----------------------------------------------------------------

/// An embedding is a JSON array of numbers as text, or a container of
/// little-endian 32-bit floats.
// ponytail: the float32 container layout is assumed; FileMaker does not
// document its embedding file format.
fn vector(v: &Value) -> Result<(Vec<f64>, bool), EvalError> {
    let bad = || EvalError::generic("not an embedding");
    match v {
        Value::Container(c) => {
            let (chunks, rest) = c.data.as_chunks::<4>();
            if !rest.is_empty() {
                return Err(bad());
            }
            Ok((
                chunks
                    .iter()
                    .map(|b| f32::from_le_bytes(*b) as f64)
                    .collect(),
                true,
            ))
        }
        v => match serde_json::from_str::<serde_json::Value>(&v.to_text()) {
            Ok(serde_json::Value::Array(a)) => Ok((
                a.iter()
                    .map(|x| x.as_f64().ok_or_else(bad))
                    .collect::<Result<_, _>>()?,
                false,
            )),
            _ => Err(bad()),
        },
    }
}

fn as_text(v: &[f64]) -> String {
    let items: Vec<String> = v.iter().map(|x| format!("{}", *x as f32)).collect();
    format!("[{}]", items.join(","))
}

fn as_file(v: &[f64], name: &str) -> Value {
    Value::Container(Container {
        name: name.into(),
        data: v.iter().flat_map(|x| (*x as f32).to_le_bytes()).collect(),
        ..Default::default()
    })
}

fn same_kind(v: &[f64], binary: bool) -> Value {
    if binary {
        as_file(v, "embedding.fve")
    } else {
        Value::Text(as_text(v))
    }
}

fn pair(a: &[Value]) -> Result<(Vec<f64>, Vec<f64>, bool), EvalError> {
    let (x, binary) = vector(&a[0])?;
    let (y, _) = vector(&a[1])?;
    if x.len() != y.len() {
        return Err(EvalError::generic("embeddings differ in dimension"));
    }
    Ok((x, y, binary))
}

pub fn cosine_similarity(_: &mut Evaluator, a: &[Value]) -> R {
    let (x, y, _) = pair(a)?;
    let dot: f64 = x.iter().zip(&y).map(|(p, q)| p * q).sum();
    let norm = |v: &[f64]| v.iter().map(|p| p * p).sum::<f64>().sqrt();
    let d = norm(&x) * norm(&y);
    if d == 0.0 {
        return Err(EvalError::generic("zero vector"));
    }
    num::from_f64(dot / d)
        .map(|n| n.round(15))
        .map(Value::num)
        .ok_or_else(|| EvalError::generic("invalid similarity"))
}

pub fn add_embeddings(_: &mut Evaluator, a: &[Value]) -> R {
    let (x, y, binary) = pair(a)?;
    let v: Vec<f64> = x.iter().zip(&y).map(|(p, q)| p + q).collect();
    Ok(same_kind(&v, binary))
}

pub fn subtract_embeddings(_: &mut Evaluator, a: &[Value]) -> R {
    let (x, y, binary) = pair(a)?;
    let v: Vec<f64> = x.iter().zip(&y).map(|(p, q)| p - q).collect();
    Ok(same_kind(&v, binary))
}

/// NormalizeEmbedding ( data {; dimension } ): truncated to `dimension`,
/// then scaled to unit length.
pub fn normalize_embedding(_: &mut Evaluator, a: &[Value]) -> R {
    let (mut v, binary) = vector(&a[0])?;
    if a.len() > 1 && !a[1].is_empty() {
        let d = int(a, 1)?;
        if d < 1 {
            return Err(EvalError::generic("dimension must be positive"));
        }
        v.truncate(d as usize);
    }
    let n = v.iter().map(|p| p * p).sum::<f64>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|p| *p /= n);
    }
    Ok(same_kind(&v, binary))
}

pub fn get_embedding_as_text(_: &mut Evaluator, a: &[Value]) -> R {
    Ok(Value::Text(as_text(&vector(&a[0])?.0)))
}

// ponytail: "embedding.fve" as the default file name is a guess.
pub fn get_embedding_as_file(_: &mut Evaluator, a: &[Value]) -> R {
    let name = match txt(a, 1) {
        n if n.is_empty() => "embedding.fve".to_string(),
        n => n,
    };
    Ok(as_file(&vector(&a[0])?.0, &name))
}

// ---- containers ------------------------------------------------------------------

/// (width, height) from a PNG, GIF, BMP or JPEG header.
fn image_size(d: &[u8]) -> Option<(u32, u32)> {
    let be16 = |i: usize| Some(u16::from_be_bytes(d.get(i..i + 2)?.try_into().ok()?) as u32);
    let be32 = |i: usize| Some(u32::from_be_bytes(d.get(i..i + 4)?.try_into().ok()?));
    let le16 = |i: usize| Some(u16::from_le_bytes(d.get(i..i + 2)?.try_into().ok()?) as u32);
    let le32 = |i: usize| Some(i32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?));
    if d.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some((be32(16)?, be32(20)?));
    }
    if d.starts_with(b"GIF8") {
        return Some((le16(6)?, le16(8)?));
    }
    if d.starts_with(b"BM") {
        return Some((le32(18)?.unsigned_abs(), le32(22)?.unsigned_abs()));
    }
    if d.starts_with(&[0xFF, 0xD8]) {
        let mut i = 2;
        while i + 9 < d.len() {
            if d[i] != 0xFF {
                return None;
            }
            let marker = d[i + 1];
            let len = be16(i + 2)? as usize;
            // SOF0..SOF15 except DHT (C4), JPG (C8) and DAC (CC)
            if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
                return Some((be16(i + 7)?, be16(i + 5)?));
            }
            i += 2 + len;
        }
    }
    None
}

/// A picture's width and height; 0 for another file or a text (CAL-19
/// §2.6, K11), `None` for nothing (or a reference, not read).
fn image(a: &[Value]) -> Option<(u32, u32)> {
    match &a[0] {
        Value::Container(c) if c.data.is_empty() => None,
        Value::Container(c) => Some(image_size(&c.data).unwrap_or_default()),
        v => (!v.is_empty()).then_some((0, 0)),
    }
}

pub fn get_width(_: &mut Evaluator, a: &[Value]) -> R {
    Ok(image(a).map_or_else(Value::empty, |(w, _)| Value::int(w as i64)))
}

pub fn get_height(_: &mut Evaluator, a: &[Value]) -> R {
    Ok(image(a).map_or_else(Value::empty, |(_, h)| Value::int(h as i64)))
}

/// Resolution of PNG (`pHYs` in metres) or JFIF data, if given.
fn image_dpi(d: &[u8]) -> Option<u32> {
    let dpi = if d.starts_with(b"\x89PNG") {
        d.windows(4).position(|w| w == b"pHYs").and_then(|at| {
            let ppm = u32::from_be_bytes(d.get(at + 4..at + 8)?.try_into().ok()?);
            (*d.get(at + 12)? == 1).then(|| (ppm as f64 * 0.0254).round() as u32)
        })
    } else if d.get(6..11) == Some(b"JFIF\0") && d.get(13) == Some(&1) {
        d.get(14..16)
            .map(|x| u16::from_be_bytes([x[0], x[1]]) as u32)
    } else {
        None
    };
    dpi.filter(|d| *d > 0)
}

/// Whether a picture has an alpha channel or a transparent colour.
fn transparent(d: &[u8]) -> bool {
    if d.starts_with(b"\x89PNG") {
        matches!(d.get(25), Some(4 | 6)) || d.windows(4).any(|w| w == b"tRNS")
    } else if d.starts_with(b"GIF8") {
        // Graphic control extension with the transparency flag.
        d.windows(4)
            .any(|w| w[0] == 0x21 && w[1] == 0xF9 && w[2] == 4 && w[3] & 1 == 1)
    } else {
        false
    }
}

/// Bytes FileMaker stores for a container: each stream plus 8 (the data,
/// `FNAM` with the kind and the name, and `SIZE` and `DPI_` for pictures);
/// for a reference, the path.
/// In open storage (REC-08 v1.3 A01, A02) the content stays out: `FNAM`,
/// `REMO` (8 bytes, the folder, `00`) and the picture streams (49 for a
/// 9-byte text, 73 for a PNG at 96 dpi).
fn internal_size(c: &Container, picture: bool) -> usize {
    if !c.path.is_empty() {
        return c.path.len();
    }
    let kind = if picture { 5 } else { 4 };
    let content = match external_folder(c) {
        Some(folder) => 8 + folder.len() + 1,
        None => c.data.len(),
    };
    let mut n = content + 8 + 4 + 1 + kind + 2 + c.name.len() + 8;
    if picture {
        n += 12;
        if image_dpi(&c.data).is_some() {
            n += 12;
        }
    }
    n
}

/// The folder of a file in open storage, from its `GetAsText`
/// (`remote:p.png¶…¶PNGf:fnd/fE/p_1.png` → `fnd/fE/`).
fn external_folder(c: &Container) -> Option<&str> {
    let last = c.remote.rsplit('\r').next()?;
    let path = last.split_once(':')?.1;
    Some(&path[..path.rfind('/').map_or(0, |i| i + 1)])
}

/// GetContainerAttribute ( field ; attributeName ): the General, Image and
/// Photo attributes, and `all` in FileMaker 26's layout (checked against
/// pictures and files stored by FileMaker).
// ponytail: references report what the path says (no MD5, size or picture
// data: the file is not read); audio, video, signature and barcode
// attributes are empty.
pub fn get_container_attribute(ev: &mut Evaluator, a: &[Value]) -> R {
    match &a[0] {
        Value::Container(c) => Ok(attribute(c, &txt(a, 1))),
        v if v.is_empty() => Ok(Value::empty()),
        // A text has a few too (CAL-19 §2.6).
        _ => super::cal01(ev, "GetContainerAttribute", a),
    }
}

fn attribute(c: &Container, attr: &str) -> Value {
    let size = image_size(&c.data);
    let picture = size.is_some();
    let jpeg = c.data.starts_with(&[0xFF, 0xD8]);
    let md5 = || -> String {
        use md5::Digest;
        if c.data.is_empty() {
            return String::new();
        }
        md5::Md5::digest(&c.data)
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect()
    };
    let reference = !c.path.is_empty();
    let name = if reference {
        c.path
            .rsplit(['/', '\\', ':'])
            .next()
            .unwrap_or("")
            .to_string()
    } else {
        c.name.clone()
    };
    let dpi = image_dpi(&c.data).unwrap_or(72);
    let num = |n: usize| Value::int(n as i64);
    // REC-08 v1.3 §2.6 (A01–A03): embedded, open storage, reference.
    let outside = reference || external_folder(c).is_some();
    let storage = if reference {
        "File Reference"
    } else if outside {
        "External (Open)"
    } else {
        "Embedded"
    };
    let external_size = if outside { c.data.len() } else { 0 };
    match attr.to_ascii_lowercase().as_str() {
        "filename" => Value::text(name),
        "storagetype" => Value::text(storage),
        "md5" => Value::Text(md5()),
        "filesize" => num(c.data.len()),
        "internalsize" => num(internal_size(c, picture)),
        "externalsize" => num(external_size),
        "externalfiles" => num(outside as usize),
        "width" => size.map_or_else(Value::empty, |s| num(s.0 as usize)),
        "height" => size.map_or_else(Value::empty, |s| num(s.1 as usize)),
        "dpiwidth" | "dpiheight" if picture => num(dpi as usize),
        "transparency" if picture => num(transparent(&c.data) as usize),
        "orientation" if jpeg => num(1),
        "all" => {
            let mut s = format!(
                "[General]\rFilename: {name}\rStorage Type: {storage}\rMD5: {}\rFile Size: {}\rInternal Size: {}\rExternal Size: {external_size}\rExternal Files: {}",
                md5(),
                c.data.len(),
                internal_size(c, picture),
                outside as u8,
            );
            if let Some((w, h)) = size {
                let t = transparent(&c.data);
                s += &format!(
                    "\r\r[Image]\rWidth: {w}\rHeight: {h}\rDPI Width: {dpi}\rDPI Height: {dpi}\rTransparency: {} ({})",
                    t as u8,
                    if t { "True" } else { "False" }
                );
            }
            if jpeg {
                s += "\r\r[Photo]\rOrientation: 1 (Normal)\rCreated:\rModified:\rLatitude:\rLongitude:\rMake:\rModel:";
            }
            Value::Text(s)
        }
        _ => Value::empty(),
    }
}
/// GetThumbnail ( field ; width ; height ): the picture scaled down to fit
/// (proportions kept, never enlarged), in its own format and name. Not a
/// picture: empty (FileMaker 26 for empty text).
// ponytail: a file path in `field` is not read (calc has no file system);
// GIF pictures come back unscaled.
pub fn get_thumbnail(_: &mut Evaluator, a: &[Value]) -> R {
    let Value::Container(c) = &a[0] else {
        return Ok(Value::empty());
    };
    let Some((w, h)) = image_size(&c.data) else {
        return Ok(Value::empty());
    };
    let (mw, mh) = (int(a, 1)?.max(1) as u32, int(a, 2)?.max(1) as u32);
    if w <= mw && h <= mh {
        return Ok(a[0].clone());
    }
    Ok(thumbnail(&c.data, mw, mh).map_or_else(
        || a[0].clone(),
        |data| Value::Container(Container { data, ..c.clone() }),
    ))
}

fn thumbnail(data: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    use image::ImageFormat as F;
    let format = image::guess_format(data).ok()?;
    let small =
        image::load_from_memory(data)
            .ok()?
            .resize(w, h, image::imageops::FilterType::Triangle);
    let small = match format {
        F::Jpeg => image::DynamicImage::ImageRgb8(small.to_rgb8()),
        F::Png | F::Bmp => small,
        _ => return None,
    };
    let mut out = std::io::Cursor::new(Vec::new());
    small.write_to(&mut out, format).ok()?;
    Some(out.into_inner())
}

/// VerifyContainer: 1 for embedded data, empty for an empty field.
// ponytail: external storage is not modelled, so there is no checksum to
// compare; embedded data always verifies.
pub fn verify_container(_: &mut Evaluator, a: &[Value]) -> R {
    Ok(if a[0].is_empty() {
        Value::empty()
    } else {
        Value::int(1)
    })
}

#[cfg(test)]
mod tests {
    use super::{Container, attribute, image_size};

    #[test]
    fn container_attributes_match_filemaker() {
        // Stored by FileMaker 26 from Base64Decode; "all" as it reported.
        let hex = "89504e470d0a1a0a0000000d4948445200000004000000030806000000b4f4aec6000000017352474200aece1ce90000000467414d410000b18f0bfc6105000000097048597300000ec300000ec301c76fa8640000001549444154185763f80f030c0c60cc80290065c0300090cc1fe1a78d04800000000049454e44ae426082";
        let data = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let red = Container {
            name: "red.png".into(),
            data,
            ..Default::default()
        };
        assert_eq!(
            attribute(&red, "all").to_text(),
            "[General]\rFilename: red.png\rStorage Type: Embedded\rMD5: 6E4B2B912593992849665A305AD7D8D0\rFile Size: 128\rInternal Size: 187\rExternal Size: 0\rExternal Files: 0\r\r[Image]\rWidth: 4\rHeight: 3\rDPI Width: 96\rDPI Height: 96\rTransparency: 1 (True)"
        );
        let hello = Container {
            name: "hello.txt".into(),
            data: b"Hello container".to_vec(),
            ..Default::default()
        };
        assert_eq!(
            attribute(&hello, "all").to_text(),
            "[General]\rFilename: hello.txt\rStorage Type: Embedded\rMD5: 2502DD0AC4B4D4E576C0BE6E7693CED5\rFile Size: 15\rInternal Size: 51\rExternal Size: 0\rExternal Files: 0"
        );
        // FileMaker reports the path's length as the internal size.
        let path = "imagewin:/C:/photos/blue.jpg";
        let r = Container {
            path: path.into(),
            ..Default::default()
        };
        assert_eq!(attribute(&r, "filename").to_text(), "blue.jpg");
        assert_eq!(attribute(&r, "storageType").to_text(), "File Reference");
        assert_eq!(attribute(&r, "internalSize").to_text(), "28");
    }

    /// REC-08 v1.3 A01, A02: open storage keeps `FNAM`, `REMO` and the
    /// picture streams inside; the file is outside.
    #[test]
    fn container_attributes_open_storage() {
        let general = |c: &Container| {
            [
                "storageType",
                "fileSize",
                "internalSize",
                "externalSize",
                "externalFiles",
            ]
            .map(|a| attribute(c, a).to_text())
            .join("|")
        };
        let f1 = Container {
            name: "f1.txt".into(),
            data: b"content 1".to_vec(),
            remote: "remote:f1.txt\rFILE:fnd/fE/f1.txt".into(),
            ..Default::default()
        };
        assert_eq!(general(&f1), "External (Open)|9|49|9|1", "A02");
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend([0, 0, 0, 3, 0, 0, 0, 2, 8, 6, 0, 0, 0, 0, 0, 0, 0]);
        png.extend(b"\0\0\0\x09pHYs");
        png.extend([0, 0, 0x0E, 0xC4, 0, 0, 0x0E, 0xC4, 1]);
        let p = Container {
            name: "p.png".into(),
            data: png,
            remote: "remote:p.png\rsize:3,2\rDPI:96\rPNGf:fnd/fE/p.png".into(),
            ..Default::default()
        };
        let n = p.data.len();
        assert_eq!(general(&p), format!("External (Open)|{n}|73|{n}|1"), "A01");
        assert_eq!(attribute(&p, "dpiWidth").to_text(), "96");
    }

    #[test]
    fn thumbnails_keep_proportions() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(40, 20)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let pic = crate::Value::Container(Container {
            name: "wide.png".into(),
            data: png.into_inner(),
            ..Default::default()
        });
        let mut ctx = crate::MemoryContext::default();
        let mut ev = crate::eval::Evaluator::new(&mut ctx);
        let thumb = |ev: &mut crate::eval::Evaluator, w, h| {
            let args = [pic.clone(), crate::Value::int(w), crate::Value::int(h)];
            match super::get_thumbnail(ev, &args).unwrap() {
                crate::Value::Container(c) => (image_size(&c.data).unwrap(), c.name),
                v => panic!("{v:?}"),
            }
        };
        assert_eq!(thumb(&mut ev, 10, 10), ((10, 5), "wide.png".into()));
        // Never enlarged.
        assert_eq!(thumb(&mut ev, 100, 100).0, (40, 20));
        let text = [
            crate::Value::text(""),
            crate::Value::int(1),
            crate::Value::int(1),
        ];
        assert!(super::get_thumbnail(&mut ev, &text).unwrap().is_empty());
    }

    #[test]
    fn png_and_gif_sizes() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend(&[0, 0, 1, 0, 0, 0, 0, 64]);
        assert_eq!(image_size(&png), Some((256, 64)));
        assert_eq!(image_size(b"GIF89a\x0a\x00\x05\x00"), Some((10, 5)));
        assert_eq!(image_size(b"hello"), None);
    }
}
