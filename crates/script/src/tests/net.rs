//! Insert from URL against a server on 127.0.0.1 started by the test (no
//! network), Execute FileMaker Data API, Save Records as JSONL and Save a
//! Copy as XML on the test database.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use super::datafiles::{FileHost, g, host, run, st};
use super::*;
use crate::net::{DATA_API, INSERT_FROM_URL, SAVE_AS_JSONL, SAVE_AS_XML};

#[derive(Debug, Clone, Default)]
struct Seen {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl Seen {
    fn header(&self, k: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(x, _)| x.eq_ignore_ascii_case(k))
            .map(|(_, v)| v.as_str())
    }
}

/// Answers one connection per reply (status line, headers, body), in
/// order; returns the base URL and what the server got.
fn serve<B: AsRef<[u8]> + Send + 'static>(
    replies: Vec<(&'static str, &'static str, B)>,
) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for (status, headers, body) in replies {
            let (mut s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            let mut parts = line.split_whitespace();
            let mut seen = Seen {
                method: parts.next().unwrap_or("").into(),
                path: parts.next().unwrap_or("").into(),
                ..Default::default()
            };
            let mut len = 0;
            loop {
                let mut h = String::new();
                r.read_line(&mut h).unwrap();
                if h.trim().is_empty() {
                    break;
                }
                let (k, v) = h.split_once(':').unwrap();
                if k.eq_ignore_ascii_case("content-length") {
                    len = v.trim().parse().unwrap();
                }
                seen.headers.push((k.trim().into(), v.trim().into()));
            }
            let mut got = vec![0; len];
            r.read_exact(&mut got).unwrap();
            seen.body = String::from_utf8(got).unwrap();
            let head = seen.method == "HEAD";
            log.lock().unwrap().push(seen);
            let body = body.as_ref();
            let mut reply = format!(
                "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .into_bytes();
            if !head {
                reply.extend(body);
            }
            s.write_all(&reply).unwrap();
        }
    });
    (url, seen)
}

/// Insert from URL as FileMaker 26 stores it: URL at parameter 0, cURL
/// options at 1, select and verify bits, target `$$r`.
fn fetch(url: &str, curl: &str, select: bool) -> Step {
    let q = |s: &str| format!("\"{}\"", s.replace('"', "\\\""));
    let opt = 0x1000_0000 | 0x80 | if select { 0x1000 } else { 0 };
    let curl = if curl.is_empty() {
        String::new()
    } else {
        q(curl)
    };
    st(
        INSERT_FROM_URL,
        opt,
        0,
        None,
        Some("$$r"),
        &[&q(url), &curl],
    )
}

fn set_global(e: &mut Engine, name: &str, v: &str) {
    e.session
        .globals
        .insert((name.to_lowercase(), 1), Value::text(v));
}

fn detail(e: &Engine) -> String {
    e.error_detail.clone()
}

#[test]
fn insert_from_url_get_and_dump_header() {
    let (url, seen) = serve(vec![(
        "200 OK",
        "Content-Type: text/plain; charset=utf-8\r\nX-Test: yes\r\n",
        "héllo",
    )]);
    let mut h = host("url-get");
    let mut e = Engine::new(Vec::new());
    let s = fetch(
        &format!("{url}/a b?x=1"),
        r#"--header "X-A: 1" -D $$h -A Tester"#,
        true,
    );
    assert_eq!(run(&mut e, &mut h, s), 0);
    assert_eq!(g(&e, "$$r"), "héllo");
    // NET-03 §2.3: `-D` gives one break per line.
    let hd = g(&e, "$$h");
    assert!(
        hd.starts_with("HTTP/1.1 200 OK\r") && !hd.contains('\n'),
        "{hd:?}"
    );
    assert!(hd.to_lowercase().contains("\rx-test: yes\r"), "{hd:?}");
    let r = seen.lock().unwrap()[0].clone();
    assert_eq!((r.method.as_str(), r.path.as_str()), ("GET", "/a%20b?x=1"));
    assert_eq!(r.header("X-A"), Some("1"));
    assert_eq!(r.header("User-Agent"), Some("Tester"));
}

/// NET-03 §2.2: the default headers, each sent once; N19: the URL
/// encoded, or with `DontEncodeURL` (`0x100`) a space is 1630 and nothing
/// is sent.
#[test]
fn insert_from_url_default_headers_and_encoding() {
    let (url, seen) = serve(vec![("200 OK", "", "a"), ("200 OK", "", "b")]);
    let mut h = host("url-raw");
    let mut e = Engine::new(Vec::new());
    let s = fetch(&format!("{url}/echo?q=a b é"), "", true);
    assert_eq!(run(&mut e, &mut h, s), 0);
    let mut s = fetch(&format!("{url}/echo?q=a b é"), "", true);
    s.options |= 0x100;
    assert_eq!(run(&mut e, &mut h, s), 1630);
    let mut s = fetch(&format!("{url}/p|q"), "", true);
    s.options |= 0x100;
    assert_eq!(run(&mut e, &mut h, s), 0);
    let r = seen.lock().unwrap().clone();
    assert_eq!(r.len(), 2);
    assert_eq!(
        (r[0].method.as_str(), r[0].path.as_str()),
        ("GET", "/echo?q=a%20b%20%C3%A9")
    );
    assert_eq!(r[1].path, "/p|q");
    for (k, v) in [
        ("User-Agent", "FileMaker/26.0"),
        ("Accept", "*/*"),
        ("Accept-Encoding", "deflate, gzip"),
    ] {
        let all: Vec<&str> = r[0]
            .headers
            .iter()
            .filter(|(x, _)| x.eq_ignore_ascii_case(k))
            .map(|(_, v)| v.as_str())
            .collect();
        assert_eq!(all, [v], "{k}");
    }
    assert!(r[0].header("Host").is_some());
}

#[test]
fn insert_from_url_post_into_a_field() {
    let (url, seen) = serve(vec![
        ("200 OK", "", "Zed"),
        ("200 OK", "", "!"),
        ("201 Created", "", "{\"ok\":1}"),
    ]);
    let mut h = host("url-post");
    let mut e = Engine::new(Vec::new());
    set_global(&mut e, "$$body", "a=1\r\nb=2");
    // Target People::Name of the first record, select entire contents.
    let into_name = |mut s: Step, select: bool| {
        s.raw_params.kv.remove(&(vec![160], 1));
        s.raw[6..11].copy_from_slice(&[4, 3, 0xD0, 0, (T - 128) as u8]);
        s.raw[12..15].copy_from_slice(&[2, 1, NAME as u8]);
        s.raw[18..20].copy_from_slice(&[0, 1]);
        s.options = (s.options & !0x1004) | 1 | if select { 0x1000 } else { 0 };
        s
    };
    // SCR-13 v1.4 V15: a field not on the layout is 102 and no request
    // reaches the server.
    let s = into_name(fetch(&url, "-d @$$body", true), true);
    assert_eq!(run(&mut e, &mut h, s), 102);
    assert!(seen.lock().unwrap().is_empty());
    h.h.db.layouts[0]
        .objects
        .push(fmp12::layouts::LayoutObject {
            kind: 1,
            field: Some((T as u64, NAME as u64, 1)),
            ..Default::default()
        });
    let s = into_name(fetch(&url, "-d @$$body --user ann:pw", true), true);
    assert_eq!(run(&mut e, &mut h, s), 0);
    assert_eq!(h.h.db.tables[0].records[0].values[&NAME], "Zed");
    // Without select: added to the field's text.
    let s = into_name(fetch(&url, "", false), false);
    assert_eq!(run(&mut e, &mut h, s), 0);
    assert_eq!(h.h.db.tables[0].records[0].values[&NAME], "Zed!");
    // -X, --data-binary (read as --data), a header sets the type.
    let s = fetch(
        &url,
        r#"-X PUT --data-binary @$$body -H "Content-Type: application/json""#,
        true,
    );
    assert_eq!(run(&mut e, &mut h, s), 0);
    assert_eq!(g(&e, "$$r"), "{\"ok\":1}");
    let r = seen.lock().unwrap().clone();
    assert_eq!(r[0].method, "POST");
    // NET-03 v1.1 §2.4: `--data @$var` drops CR and LF.
    assert_eq!(r[0].body, "a=1b=2");
    assert_eq!(
        r[0].header("Content-Type"),
        Some("application/x-www-form-urlencoded")
    );
    assert_eq!(r[0].header("Authorization"), Some("Basic YW5uOnB3"));
    assert_eq!(r[1].method, "GET");
    assert_eq!(r[2].method, "PUT");
    assert_eq!(r[2].body, "a=1\r\nb=2");
    assert_eq!(r[2].header("Content-Type"), Some("application/json"));
}

#[test]
fn insert_from_url_errors_as_filemaker() {
    let (url, _) = serve(vec![
        ("401 Unauthorized", "", "no"),
        ("500 Internal Server Error", "", "boom"),
        ("500 Internal Server Error", "", "boom"),
        ("204 No Content", "", ""),
        ("302 Found", "Location: /next\r\n", ""),
        ("200 OK", "", "landed"),
    ]);
    let mut h = host("url-err");
    let mut e = Engine::new(Vec::new());
    // NET-03 v1.1 N24: 401 is 1627 with the body stored.
    assert_eq!(run(&mut e, &mut h, fetch(&url, "", true)), 1627);
    assert_eq!(g(&e, "$$r"), "no");
    // §2.7: a 500 is no error without --fail; v1.1 N26: with
    // --show-error alone, 1631, the body stored, "Response code".
    assert_eq!(run(&mut e, &mut h, fetch(&url, "", true)), 0);
    assert_eq!(g(&e, "$$r"), "boom");
    set_global(&mut e, "$$r", "");
    assert_eq!(run(&mut e, &mut h, fetch(&url, "--show-error", true)), 1631);
    assert_eq!(g(&e, "$$r"), "boom");
    assert_eq!(detail(&e), "Response code: 500");
    // No content: 10.
    assert_eq!(run(&mut e, &mut h, fetch(&url, "", true)), 10);
    assert_eq!(detail(&e), "");
    // --location follows the redirect.
    assert_eq!(run(&mut e, &mut h, fetch(&url, "-L", true)), 0);
    assert_eq!(g(&e, "$$r"), "landed");
    // Refused connection: 1631, curl's message only with -S.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let dead = format!("http://127.0.0.1:{port}/");
    assert_eq!(run(&mut e, &mut h, fetch(&dead, "", true)), 1631);
    assert_eq!(detail(&e), "");
    assert_eq!(
        run(&mut e, &mut h, fetch(&dead, "-S --connect-timeout 5", true)),
        1631
    );
    // N18: curl's message.
    let d = detail(&e);
    assert!(
        d.starts_with(&format!(
            "Failed to connect to 127.0.0.1 port {port} after "
        )) && d.ends_with(" ms: Could not connect to server"),
        "{d}"
    );
    // The next step clears the detail; N17: an unknown scheme is 5.
    assert_eq!(run(&mut e, &mut h, fetch("htp://127.0.0.1/x", "", true)), 5);
    assert_eq!(detail(&e), "");
    assert_eq!(run(&mut e, &mut h, fetch("no url", "", true)), 1630);
}

/// A gzip member of `data` (RFC 1952).
fn gzip(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
    out.extend(fmstore::xlsx::deflate(data));
    out.extend(fmstore::xlsx::crc32(data).to_le_bytes());
    out.extend((data.len() as u32).to_le_bytes());
    out
}

/// A host whose People table has a container field `C` (20), embedded,
/// shown on the layout with Name.
fn container_host(name: &str) -> FileHost {
    let mut h = host(name);
    let def = fmp12::schema::Field {
        name: "C".into(),
        options: [&[1u8, 6][..], &fmstore::options::Options::PLAIN.bytes()].concat(),
        ..Default::default()
    };
    h.h.db.tables[0].fields.push(engine::Field {
        id: CONTAINER,
        name: "C".into(),
        kind: def.kind(),
        data_type: def.data_type(),
        calc: None,
        auto_calc: None,
        validation_calc: None,
        range: None,
        context: 0,
        def,
    });
    for f in [NAME, CONTAINER] {
        h.h.db.layouts[0]
            .objects
            .push(fmp12::layouts::LayoutObject {
                kind: 1,
                field: Some((T as u64, f as u64, 1)),
                ..Default::default()
            });
    }
    h
}

const CONTAINER: u32 = 20;

/// The step aimed at People field `f` of the current record.
fn into_field(mut s: Step, f: u32) -> Step {
    s.raw_params.kv.remove(&(vec![160], 1));
    s.raw[6..11].copy_from_slice(&[4, 3, 0xD0, 0, (T - 128) as u8]);
    s.raw[12..15].copy_from_slice(&[2, 1, f as u8]);
    s.raw[18..20].copy_from_slice(&[0, 1]);
    s.options = (s.options & !0x4) | 1;
    s
}

fn container_of(h: &FileHost) -> (String, Vec<u8>) {
    match h.h.db.value(T, 0, CONTAINER) {
        Value::Container(c) => (c.name, c.data),
        v => panic!("{v:?}"),
    }
}

/// NET-03 §3 vectors against a local server: charsets, binary replies,
/// container names, HTTP statuses, cURL options, a gzip reply.
#[test]
fn net03_vectors() {
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    let text = "Content-Type: text/plain\r\n";
    let named =
        "Content-Type: text/plain\r\nContent-Disposition: attachment; filename=\"named.txt\"\r\n";
    let replies: Vec<(&str, &str, Vec<u8>)> = vec![
        (
            "200 OK",
            "Content-Type: text/plain; charset=utf-8\r\n",
            "é€😀".into(),
        ),
        (
            "200 OK",
            "Content-Type: text/plain; charset=ISO-8859-1\r\n",
            b"\xE9".into(),
        ),
        ("200 OK", text, b"\xE9".into()),
        ("200 OK", "Content-Type: image/png\r\n", png.clone()),
        ("200 OK", "Content-Type: image/png\r\n", png.clone()),
        ("200 OK", "Content-Type: image/png\r\n", png.clone()),
        ("200 OK", named, b"named".into()),
        ("200 OK", named, b"named".into()),
        (
            "200 OK",
            "Content-Type: application/json\r\n",
            b"{\"a\":1}".into(),
        ),
        ("404 Not Found", text, b"nf".into()),
        ("500 Internal Server Error", text, b"err".into()),
        ("404 Not Found", text, b"nf".into()),
        ("302 Found", "Location: /text\r\n", b"moved".into()),
        ("200 OK", text, b"".into()),
        ("200 OK", text, b"ok".into()),
        ("200 OK", text, b"ok".into()),
        ("200 OK", "X-Test: abc\r\nSet-Cookie: k=v\r\n", b"h".into()),
        ("200 OK", text, b"ok".into()),
        ("200 OK", text, b"ok".into()),
        ("200 OK", text, b"ok".into()),
        ("200 OK", text, b"ok".into()),
        ("200 OK", text, b"ok".into()),
        ("200 OK", "Content-Encoding: gzip\r\n", gzip(b"zipped")),
    ];
    let (url, seen) = serve(replies);
    let mut h = container_host("net03");
    let mut e = Engine::new(Vec::new());
    let get = |opts: &str| fetch(&format!("{url}/x"), opts, true);
    // N02–N04.
    assert_eq!(run(&mut e, &mut h, get("")), 0);
    assert_eq!(g(&e, "$$r"), "é€😀");
    assert_eq!(run(&mut e, &mut h, get("")), 0);
    assert_eq!(g(&e, "$$r"), "é");
    assert_eq!(run(&mut e, &mut h, get("")), 0);
    assert_eq!(g(&e, "$$r"), "\u{FFFD}");
    // N05: 507 into a variable and a text field, nothing stored; into the
    // container, embedded, named `png`.
    assert_eq!(
        run(&mut e, &mut h, fetch(&format!("{url}/png"), "", true)),
        507
    );
    assert_eq!(g(&e, "$$r"), "\u{FFFD}");
    let s = into_field(fetch(&format!("{url}/png"), "", true), NAME);
    assert_eq!(run(&mut e, &mut h, s), 507);
    assert_eq!(h.h.db.tables[0].records[0].values[&NAME], "Ann");
    let s = into_field(fetch(&format!("{url}/png"), "", true), CONTAINER);
    assert_eq!(run(&mut e, &mut h, s), 0);
    assert_eq!(container_of(&h), ("png".into(), png));
    // N07: Content-Disposition names the file; text into a variable.
    let s = into_field(fetch(&format!("{url}/cd"), "", true), CONTAINER);
    assert_eq!(run(&mut e, &mut h, s), 0);
    assert_eq!(container_of(&h), ("named.txt".into(), b"named".to_vec()));
    assert_eq!(run(&mut e, &mut h, get("")), 0);
    assert_eq!(g(&e, "$$r"), "named");
    // JSON is text.
    assert_eq!(run(&mut e, &mut h, get("")), 0);
    assert_eq!(g(&e, "$$r"), "{\"a\":1}");
    // N08: 0 and the body; N09: --fail 1631, nothing stored.
    assert_eq!(run(&mut e, &mut h, get("")), 0);
    assert_eq!(g(&e, "$$r"), "nf");
    assert_eq!(run(&mut e, &mut h, get("")), 0);
    assert_eq!(g(&e, "$$r"), "err");
    assert_eq!(run(&mut e, &mut h, get("--fail --show-error")), 1631);
    assert_eq!(g(&e, "$$r"), "err");
    assert_eq!(detail(&e), "The requested URL returned error: 404");
    // N10: a redirect not followed is 10, nothing stored; N12: empty 10.
    assert_eq!(run(&mut e, &mut h, get("")), 10);
    assert_eq!(g(&e, "$$r"), "err");
    assert_eq!(run(&mut e, &mut h, get("")), 10);
    // N13, N14.
    assert_eq!(run(&mut e, &mut h, get(r#"--data "a=1&b=é""#)), 0);
    assert_eq!(run(&mut e, &mut h, get("--user u1:p1")), 0);
    // N15: -D; the body to the target.
    assert_eq!(run(&mut e, &mut h, get("-D $hd")), 0);
    assert_eq!(g(&e, "$$r"), "h");
    // N16: an unknown option is ignored.
    assert_eq!(run(&mut e, &mut h, get("--foobar")), 0);
    // --form, --data-urlencode, -X, -I.
    assert_eq!(run(&mut e, &mut h, get(r#"--form "f=1""#)), 0);
    assert_eq!(run(&mut e, &mut h, get(r#"--data-urlencode "q=a b""#)), 0);
    assert_eq!(run(&mut e, &mut h, get("-X PUT --data x")), 0);
    assert_eq!(run(&mut e, &mut h, get("-I")), 0);
    let head = g(&e, "$$r");
    assert!(
        head.starts_with("HTTP/1.1 200 OK\r\n") && head.ends_with("\r\n\r\n"),
        "{head:?}"
    );
    // 🔸 a gzip reply is decoded.
    assert_eq!(run(&mut e, &mut h, get("")), 0);
    assert_eq!(g(&e, "$$r"), "zipped");
    // N17: no request for an unknown scheme.
    assert_eq!(run(&mut e, &mut h, fetch("htp://127.0.0.1/x", "", true)), 5);
    let r = seen.lock().unwrap().clone();
    assert_eq!(r.len(), 23);
    let n13 = &r[14];
    assert_eq!(
        (n13.method.as_str(), n13.body.as_str()),
        ("POST", "a=1&b=é")
    );
    assert_eq!(
        n13.header("Content-Type"),
        Some("application/x-www-form-urlencoded")
    );
    assert_eq!(r[15].header("Authorization"), Some("Basic dTE6cDE="));
    assert_eq!(r[17].method, "GET");
    let form = &r[18];
    let ct = form.header("Content-Type").unwrap();
    let b = ct.strip_prefix("multipart/form-data; boundary=").unwrap();
    assert_eq!(
        form.body,
        format!("--{b}\r\nContent-Disposition: form-data; name=\"f\"\r\n\r\n1\r\n--{b}--\r\n")
    );
    assert_eq!(r[19].body, "q=a%20b");
    assert_eq!((r[20].method.as_str(), r[20].body.as_str()), ("PUT", "x"));
    assert_eq!(r[21].method, "HEAD");
}

/// N15: `$hd` holds the reply's headers.
#[test]
fn net03_dump_header_variable() {
    let (url, _) = serve(vec![("200 OK", "X-Test: abc\r\nSet-Cookie: k=v\r\n", "h")]);
    let mut h = host("net03-d");
    let mut e = Engine::new(Vec::new());
    assert_eq!(run(&mut e, &mut h, fetch(&url, "-D $$hd", true)), 0);
    let hd = g(&e, "$$hd").to_lowercase();
    assert!(hd.starts_with("http/1.1 200 ok\r"), "{hd:?}");
    assert!(
        hd.contains("\rx-test: abc\r") && hd.contains("\rset-cookie: k=v\r"),
        "{hd:?}"
    );
    assert_eq!(g(&e, "$$r"), "h");
}

/// N11: `--max-time` reached is 1629, nothing stored.
#[test]
fn net03_timeout() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/slow", l.local_addr().unwrap());
    let t = std::thread::spawn(move || {
        let (s, _) = l.accept().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1500));
        drop(s);
    });
    let mut h = host("net03-t");
    let mut e = Engine::new(Vec::new());
    assert_eq!(
        run(&mut e, &mut h, fetch(&url, "--max-time 0.3", true)),
        1629
    );
    assert_eq!(g(&e, "$$r"), "");
    t.join().unwrap();
}

/// N20–N22, §2.6: the three `file:` forms into a text field, a variable
/// (🔸 NET-03 §4: 0 and the text) and the container (named after the
/// file); a missing file is 1631, `filewin:` 5.
#[test]
fn net03_file_urls() {
    let dir = std::env::temp_dir().join(format!("basecraft-net03-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("f.txt");
    std::fs::write(&f, "file-ok é").unwrap();
    let p = f.to_string_lossy().replace('\\', "/");
    let p = p.trim_start_matches('/');
    let mut h = container_host("net03-f");
    let mut e = Engine::new(Vec::new());
    for u in [
        format!("file:/{p}"),
        format!("file://{p}"),
        format!("file:///{p}"),
    ] {
        h.h.db.tables[0].records[0]
            .values
            .insert(NAME, String::new());
        assert_eq!(
            run(&mut e, &mut h, into_field(fetch(&u, "", true), NAME)),
            0,
            "{u}"
        );
        assert_eq!(
            h.h.db.tables[0].records[0].values[&NAME], "file-ok é",
            "{u}"
        );
        assert_eq!(run(&mut e, &mut h, fetch(&u, "", true)), 0, "{u}");
        assert_eq!(g(&e, "$$r"), "file-ok é", "{u}");
        assert_eq!(
            run(&mut e, &mut h, into_field(fetch(&u, "", true), CONTAINER)),
            0
        );
        assert_eq!(
            container_of(&h),
            ("f.txt".into(), "file-ok é".as_bytes().to_vec())
        );
    }
    let missing = format!("file:/{}", p.replace("f.txt", "nope.txt"));
    assert_eq!(run(&mut e, &mut h, fetch(&missing, "", true)), 1631);
    assert_eq!(
        run(&mut e, &mut h, fetch(&format!("filewin:/{p}"), "", true)),
        5
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// People with a portal of their Pets on layout 1.
fn data_host(name: &str) -> FileHost {
    let mut h = host(name);
    let db = &mut h.h.db;
    let f = |id: u32, name: &str| {
        let mut x = db.tables[0].fields[0].clone();
        x.id = id;
        x.name = name.into();
        x
    };
    let mut pets = engine::Table::new(131, "Pets", vec![f(1, "Owner"), f(2, "Pet")]);
    for (o, p) in [("Ann", "Cat"), ("Ann", "Dog"), ("Cid", "Fish")] {
        let r = pets.new_record();
        pets.records[r].values = [(1, o.to_string()), (2, p.to_string())].into();
    }
    db.tables.push(pets);
    db.occurrences.push(fmp12::graph::TableOccurrence {
        id: 131,
        name: "Pets".into(),
        base_table: 131,
        ..Default::default()
    });
    db.relationships.push(fmp12::graph::Relationship {
        left: T,
        right: 131,
        predicates: vec![fmp12::graph::Predicate {
            op: fmp12::graph::JoinOp::Equal,
            left_field: NAME,
            right_field: 1,
        }],
        ..Default::default()
    });
    let obj = |id: u64, to: u64, field: u64, parent: Option<u64>| fmp12::layouts::LayoutObject {
        id,
        kind: 1,
        field: Some((0x104000 | to, field, 1)),
        parent,
        ..Default::default()
    };
    let l = &mut db.layouts[0];
    l.objects = vec![
        obj(1, 130, NAME as u64, None),
        obj(2, 130, AGE as u64, None),
        fmp12::layouts::LayoutObject {
            id: 3,
            kind: 9,
            portal: Some((0x104000 | 131, 5, 1)),
            ..Default::default()
        },
        obj(4, 131, 2, Some(3)),
    ];
    h.h.win.host.file_name = "People File".into();
    h
}

fn api(e: &mut Engine, h: &mut FileHost, req: &str) -> (u32, serde_json::Value) {
    set_global(e, "$$req", req);
    let s = st(DATA_API, 0x1000, 0, None, Some("$$out"), &["$$req"]);
    let code = run(e, h, s);
    (code, serde_json::from_str(&g(e, "$$out")).unwrap())
}

#[test]
fn data_api_reads_finds_sorts_and_writes() {
    let mut h = data_host("api");
    let mut e = Engine::new(Vec::new());
    let (code, j) = api(&mut e, &mut h, r#"{"layouts":"People","limit":1}"#);
    assert_eq!(code, 0);
    assert_eq!(
        j["messages"].to_string(),
        r#"[{"code":"0","message":"OK"}]"#
    );
    assert_eq!(
        j["response"].to_string(),
        r#"{"data":[{"fieldData":{"Age":34,"Name":"Ann"},"modId":"0","portalData":{"Pets":[{"Pets::Pet":"Cat","modId":"0","recordId":"1"},{"Pets::Pet":"Dog","modId":"0","recordId":"2"}]},"recordId":"1"}],"dataInfo":{"database":"People File","foundCount":4,"layout":"People","returnedCount":1,"table":"People","totalRecordCount":4}}"#
    );
    // Find (query as text), omit, sort, offset; portal rows limited.
    let (code, j) = api(
        &mut e,
        &mut h,
        r#"{"layouts":"People","query":"[{\"Age\":\"<40\"},{\"City\":\"Oslo\",\"omit\":\"true\"}]","sort":[{"fieldName":"Name","sortOrder":"descend"}],"offset":1,"limit.Pets":1,"offset.Pets":2}"#,
    );
    assert_eq!(code, 0);
    let names: Vec<&str> = j["response"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["fieldData"]["Name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Dee", "Ann"]);
    assert_eq!(
        j["response"]["data"][1]["portalData"]["Pets"][0]["Pets::Pet"],
        "Dog"
    );
    assert_eq!(j["response"]["dataInfo"]["foundCount"], 2);
    // Related criteria, recordId.
    let (_, j) = api(
        &mut e,
        &mut h,
        r#"{"layouts":"People","query":[{"Pets::Pet":"Fish"}],"portal":[]}"#,
    );
    assert_eq!(j["response"]["data"][0]["fieldData"]["Name"], "Cid");
    assert_eq!(
        j["response"]["data"][0]["portalData"],
        serde_json::json!({})
    );
    let (_, j) = api(&mut e, &mut h, r#"{"layouts":"People","recordId":"2"}"#);
    assert_eq!(j["response"]["data"][0]["fieldData"]["Name"], "Bob");
    // Errors: code and message in the reply, Get ( LastError / LastErrorDetail ).
    for (req, code, msg) in [
        (r#"{"layouts":"Nope"}"#, 105, "Modèle manquant"),
        (
            r#"{"layouts":"People","recordId":"99"}"#,
            101,
            "Enregistrement manquant",
        ),
        (
            r#"{"layouts":"People","query":[{"Age":"999"}]}"#,
            401,
            "No records match the request",
        ),
        (
            r#"{"layouts":"People","query":[{"Nope":"1"}]}"#,
            102,
            "Rubrique manquante",
        ),
        (
            r#"{"layouts":"People","limit":"x"}"#,
            1708,
            "Parameter value is invalid",
        ),
        ("{not json", 1710, "Invalid value at offset 1"),
    ] {
        let (c, j) = api(&mut e, &mut h, req);
        assert_eq!(
            (c, j["messages"][0]["code"].as_str()),
            (code, Some(code.to_string().as_str())),
            "{req}"
        );
        assert_eq!(j["messages"][0]["message"], msg);
        assert_eq!(detail(&e), msg);
    }
    // metaData: the layout's fields (SCR-25 §2.1; tests below).
    let (c, j) = api(
        &mut e,
        &mut h,
        r#"{"action":"metaData","layouts":"People"}"#,
    );
    assert_eq!(c, 0);
    assert_eq!(j["response"]["table"], "People");
    // create, update, duplicate, delete.
    let (c, j) = api(
        &mut e,
        &mut h,
        r#"{"action":"create","layouts":"People","fieldData":{"Name":"Eve","Age":50}}"#,
    );
    assert_eq!(c, 0);
    assert_eq!(j["response"]["recordId"], "5");
    let (c, _) = api(
        &mut e,
        &mut h,
        r#"{"action":"update","layouts":"People","recordId":"5","fieldData":{"City":"Bern"}}"#,
    );
    assert_eq!(c, 0);
    let t = &h.h.db.tables[0];
    assert_eq!(
        (
            t.records[4].values[&NAME].as_str(),
            t.records[4].values[&CITY].as_str()
        ),
        ("Eve", "Bern")
    );
    let (c, j) = api(
        &mut e,
        &mut h,
        r#"{"action":"duplicate","layouts":"People","recordId":"5"}"#,
    );
    assert_eq!((c, j["response"]["recordId"].as_str()), (0, Some("6")));
    let (c, _) = api(
        &mut e,
        &mut h,
        r#"{"action":"delete","layouts":"People","recordId":"1"}"#,
    );
    assert_eq!(c, 0);
    assert_eq!(h.h.db.tables[0].records.len(), 5);
    assert_eq!(h.h.win.found.len(), 3);
}

#[test]
fn save_records_as_jsonl() {
    let mut h = data_host("jsonl");
    let mut e = Engine::new(Vec::new());
    // Off: the completion field (City) inline; the other fields as the user message.
    let mut s = st(SAVE_AS_JSONL, 0, 0, Some("file:out.jsonl"), None, &[]);
    s.raw[6..11].copy_from_slice(&[4, 3, 0xD0, 0, (T - 128) as u8]);
    s.raw[12..15].copy_from_slice(&[2, 1, CITY as u8]);
    s.raw[18..20].copy_from_slice(&[0, 1]);
    s.options |= 1;
    h.h.db.tables[0].records[1].values.remove(&CITY);
    assert_eq!(run(&mut e, &mut h, s), 0);
    let dir = h.disk.folder.clone().unwrap();
    let out = std::fs::read_to_string(dir.join("out.jsonl")).unwrap();
    assert_eq!(
        out,
        "{\"messages\":[{\"content\":\"Name=Ann, Age=34\",\"role\":\"user\"},{\"content\":\"Paris\",\"role\":\"assistant\"}]}\n\
         {\"messages\":[{\"content\":\"Name=Cid, Age=41\",\"role\":\"user\"},{\"content\":\"Rome\",\"role\":\"assistant\"}]}\n\
         {\"messages\":[{\"content\":\"Name=Dee, Age=27\",\"role\":\"user\"},{\"content\":\"Paris\",\"role\":\"assistant\"}]}\n"
    );
    // On: system, user and assistant prompts ([130], [131], [132], as
    // FileMaker 26 writes them) evaluated on each record; [129] is not one.
    let s = st(
        SAVE_AS_JSONL,
        0x1000,
        0,
        Some("file:ft.jsonl"),
        None,
        &[
            "",
            "\"not a prompt\"",
            "\"Be brief\"",
            "People::Name",
            "People::Age",
        ],
    );
    h.h.win.found = vec![2, 0].into();
    assert_eq!(run(&mut e, &mut h, s), 0);
    let out = std::fs::read_to_string(dir.join("ft.jsonl")).unwrap();
    assert_eq!(
        out,
        "{\"messages\":[{\"content\":\"Be brief\",\"role\":\"system\"},{\"content\":\"Cid\",\"role\":\"user\"},{\"content\":\"41\",\"role\":\"assistant\"}]}\n\
         {\"messages\":[{\"content\":\"Be brief\",\"role\":\"system\"},{\"content\":\"Ann\",\"role\":\"user\"},{\"content\":\"34\",\"role\":\"assistant\"}]}\n"
    );
    assert_eq!(h.h.win.current, 0);
}

/// Save a Copy as XML writes `fmstore::xmlcopy`'s document (IO-07 §2.2)
/// of the host's file, the step's option bits as its root attributes; a
/// host without the file's bytes answers 3.
#[test]
fn save_a_copy_as_xml() {
    let mut h = data_host("xml");
    let mut e = Engine::new(Vec::new());
    let s = || st(SAVE_AS_XML, 0x100, 0, Some("file:copy.xml"), None, &[]);
    assert_eq!(run(&mut e, &mut h, s()), 3);
    h.file = Some(fmp12::schema_edit::new_file("People").unwrap());
    assert_eq!(run(&mut e, &mut h, s()), 0);
    let dir = h.disk.folder.clone().unwrap();
    let x = std::fs::read_to_string(dir.join("copy.xml")).unwrap();
    let root = x.lines().nth(1).unwrap();
    assert!(
        root.starts_with("<FMSaveAsXML version=\"2.3.0.0\""),
        "{root}"
    );
    assert!(root.contains(" File=\"People File.fmp12\" "), "{root}");
    assert!(
        root.contains(" Has_DDR_INFO=\"True\" binary_under_lo=\"False\""),
        "{root}"
    );
    assert!(x.contains("<BaseTable "), "{x}");
    assert!(x.contains("name=\"People\""), "{x}");
}

/// The step names the fields of another file's table in formulas.
#[test]
fn save_a_copy_as_xml_names_another_files_fields() {
    use fmp12::schema::DataType;
    use fmp12::schema_edit::FieldSpec;
    let mut h = data_host("xmlext");
    let f = fmp12::File::from_bytes(fmp12::schema_edit::new_file("People").unwrap()).unwrap();
    let mut b = f.bytes().to_vec();
    let who = fmstore::tables::Author {
        user: "u",
        account: "Admin",
    };
    let lines = [fmstore::occurrences::SourcePath::parse("file:other")];
    let src =
        fmstore::occurrences::add_source(&mut b, "other", &lines, who, Default::default()).unwrap();
    let mut f = f.replaced(b).unwrap();
    let mut main = Database::load(&f).unwrap();
    let other = super::db(PEOPLE).into_external(src, &main.locale);
    let (ext, field) = (other.tables[0].id, other.tables[0].fields[0].name.clone());
    main.add_occurrence(&mut f, ext, "Others").unwrap();
    let files: engine::ExternalFiles = [(src, Ok(std::sync::Arc::new(other)))].into();
    main.attach_external(&mut f, files.clone()).unwrap();
    let formula = format!("Count ( Others::{field} )");
    let own = main.tables[0].id;
    let spec = FieldSpec::calculated("N", DataType::Number, &formula);
    main.add_field(&mut f, own, &spec).unwrap();
    h.file = Some(f.bytes().to_vec());
    h.h.db.external = files;
    let s = st(SAVE_AS_XML, 0, 0, Some("file:copy.xml"), None, &[]);
    assert_eq!(run(&mut Engine::new(Vec::new()), &mut h, s), 0);
    let dir = h.disk.folder.clone().unwrap();
    let x = std::fs::read_to_string(dir.join("copy.xml")).unwrap();
    assert!(x.contains(&formula), "{x}");
}

/// A host that runs Insert from URL's request in the background.
struct Background(FileHost);

impl Host for Background {
    fn db(&mut self) -> &mut Database {
        self.0.db()
    }
    fn window(&mut self) -> &mut Window {
        self.0.window()
    }
    fn background_requests(&self) -> bool {
        true
    }
}

/// With a host that asks for it, Insert from URL suspends the run while
/// its request runs on another thread, and the run resumes with the
/// response once it has come.
#[test]
fn insert_from_url_in_the_background() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/x", l.local_addr().unwrap());
    let mut h = Background(host("url-bg"));
    let mut e = Engine::new(Vec::new());
    let mut r = e.start_step(&mut h, &fetch(&url, "", true));
    let st = r.resume(&mut e, &mut h, Answer::Start);
    assert!(
        matches!(&st, Status::Suspended(Suspend::Ui(UiRequest::Fetch { url: u })) if *u == url),
        "{st:?}"
    );
    // The server has not answered yet: the request is still running.
    assert!(!e.fetch_done());
    let (mut s, _) = l.accept().unwrap();
    let mut rd = BufReader::new(s.try_clone().unwrap());
    let mut line = String::new();
    while rd.read_line(&mut line).unwrap() > 0 && line != "\r\n" {
        line.clear();
    }
    s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nlater")
        .unwrap();
    while !e.fetch_done() {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let Status::Finished(o) = r.resume(&mut e, &mut h, Answer::Continue) else {
        panic!("still suspended")
    };
    assert_eq!(o.last_error, 0);
    assert_eq!(g(&e, "$$r"), "later");
    assert!(e.fetch_done());
}

/// NET-03 v1.1 vectors N23–N30 against a local server.
#[test]
fn net03_v11_vectors() {
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    let all: Vec<u8> = (0..=255).collect();
    let text = "Content-Type: text/plain\r\n";
    let ok = || ("200 OK", text, b"ok".to_vec());
    let replies: Vec<(&str, &str, Vec<u8>)> = vec![
        // N23.
        ("200 OK", text, b"ab\0cd".to_vec()),
        ("200 OK", text, png.clone()),
        ("200 OK", "Content-Type: image/png\r\n", b"hello".to_vec()),
        ("200 OK", "Content-Type: image/png\r\n", png.clone()),
        (
            "200 OK",
            "Content-Type: application/octet-stream\r\n",
            b"hello".to_vec(),
        ),
        ("200 OK", "Content-Type: application/octet-stream\r\n", all),
        ("200 OK", "", b"hello".to_vec()),
        ("200 OK", "", b"ab\0cd".to_vec()),
        // N24.
        ("401 Unauthorized", text, b"unauth".to_vec()),
        ("401 Unauthorized", text, b"unauth".to_vec()),
        // N25.
        (
            "200 OK",
            "X-MiXeD-Case: 1\r\nx-lower-case: 2\r\nX-UPPER: 3\r\n",
            b"m".to_vec(),
        ),
        ("200 OK", "X-MiXeD-Case: 1\r\n", b"m".to_vec()),
        // N26.
        ("404 Not Found", text, b"nf".to_vec()),
        ("404 Not Found", text, b"nf".to_vec()),
        ("404 Not Found", text, b"nf".to_vec()),
        // N27.
        ok(),
        ok(),
        ok(),
        // N28.
        ok(),
        ok(),
        // N29.
        ok(),
        ok(),
        ok(),
        ok(),
    ];
    let (url, seen) = serve(replies);
    let mut h = container_host("net03-v11");
    let mut e = Engine::new(Vec::new());
    let get = |opts: &str| fetch(&format!("{url}/x"), opts, true);
    // N23: 0, 17, 507, 507, 0, 507, 0, 507; nothing stored on an error,
    // and no detail for 17 even with --show-error.
    for (want, r) in [
        (0, "ab\0cd"),
        (17, "ab\0cd"),
        (507, "ab\0cd"),
        (507, "ab\0cd"),
        (0, "hello"),
        (507, "hello"),
        (0, "hello"),
        (507, "hello"),
    ] {
        assert_eq!(run(&mut e, &mut h, get("--show-error")), want, "{r:?}");
        assert_eq!(g(&e, "$$r"), r);
        assert_eq!(detail(&e), "");
    }
    // N24.
    assert_eq!(run(&mut e, &mut h, get("")), 1627);
    assert_eq!(g(&e, "$$r"), "unauth");
    set_global(&mut e, "$$r", "");
    assert_eq!(run(&mut e, &mut h, get("--fail")), 1631);
    assert_eq!(g(&e, "$$r"), "");
    // N25: status line, one break per line, the block ends with an empty
    // line. 🔸 the names come back lower case (the transport's).
    assert_eq!(run(&mut e, &mut h, get("-D $$h")), 0);
    let hd = g(&e, "$$h");
    assert!(
        hd.starts_with("HTTP/1.1 200 OK\r") && hd.ends_with("\r\r"),
        "{hd:?}"
    );
    for l in ["x-mixed-case: 1", "x-lower-case: 2", "x-upper: 3"] {
        assert!(hd.to_lowercase().contains(&format!("\r{l}\r")), "{hd:?}");
    }
    assert_eq!(run(&mut e, &mut h, get("-I")), 0);
    let head = g(&e, "$$r");
    assert!(
        head.starts_with("HTTP/1.1 200 OK\r\n") && head.ends_with("\r\n\r\n"),
        "{head:?}"
    );
    // N26.
    set_global(&mut e, "$$r", "");
    assert_eq!(run(&mut e, &mut h, get("--fail --show-error")), 1631);
    assert_eq!(detail(&e), "The requested URL returned error: 404");
    assert_eq!(run(&mut e, &mut h, get("--fail")), 1631);
    assert_eq!(detail(&e), "");
    assert_eq!(g(&e, "$$r"), "");
    assert_eq!(run(&mut e, &mut h, get("--show-error")), 1631);
    assert_eq!(detail(&e), "Response code: 404");
    assert_eq!(g(&e, "$$r"), "nf");
    // N27.
    set_global(&mut e, "$$d", "a\r\nb\rc\nd");
    for o in ["--data @$$d", "--data-binary @$$d", "--data-raw $$d"] {
        assert_eq!(run(&mut e, &mut h, get(o)), 0, "{o}");
    }
    // N28: encoded; with encoding off, as typed.
    let q = format!("{url}/echo?q=|{{}}\"<>\\^`x");
    assert_eq!(run(&mut e, &mut h, fetch(&q, "", true)), 0);
    let mut s = fetch(&q, "", true);
    s.options |= 0x100;
    assert_eq!(run(&mut e, &mut h, s), 0);
    // N29: container names.
    let port = url.rsplit(':').next().unwrap().to_string();
    for (u, name) in [
        (format!("{url}/dir/"), "dir"),
        (format!("{url}/dir/?a=1"), ""),
        (format!("{url}/dir/x.png"), "x.png"),
        (url.clone(), port.as_str()),
    ] {
        let s = into_field(fetch(&u, "", true), CONTAINER);
        assert_eq!(run(&mut e, &mut h, s), 0, "{u}");
        assert_eq!(container_of(&h).0, name, "{u}");
    }
    let r = seen.lock().unwrap().clone();
    assert_eq!(r.len(), 24);
    assert_eq!(r[15].body.as_bytes(), b"abcd");
    assert_eq!(r[16].body.as_bytes(), b"a\r\nb\rc\nd");
    assert_eq!(r[17].body.as_bytes(), b"$$d");
    assert_eq!(r[18].path, "/echo?q=%7C%7B%7D%22%3C%3E%5C%5E%60x");
    // 🔸 the transport refuses `"<>\^`{}` raw: they go encoded, `|` as is.
    assert_eq!(r[19].path, "/echo?q=|%7B%7D%22%3C%3E%5C%5E%60x");
    // N30: other schemes to a closed port.
    for (scheme, code) in [
        ("ftp", 1631),
        ("sftp", 1631),
        ("ldap", 1631),
        ("smb", 1630),
        ("gopher", 5),
        ("dict", 5),
        ("tftp", 5),
        ("telnet", 5),
        ("scp", 5),
        ("foo", 5),
    ] {
        let u = format!("{scheme}://127.0.0.1:1/x");
        assert_eq!(run(&mut e, &mut h, fetch(&u, "", true)), code, "{u}");
    }
}

/// SCR-25 v1.0 §2.1 (A01–A13): the reply's form and key order, the
/// errors and their messages, `modId`, dates, metaData with a field
/// placed twice, and record ids not reused after a failed create.
#[test]
fn data_api_scr25_vectors() {
    let mut h = data_host("api25");
    let mut e = Engine::new(Vec::new());
    // A date field `Born` (id 9) on the layout, after Name and Age, and
    // Name placed a second time.
    let mut born = h.h.db.tables[0].fields[0].clone();
    born.id = 9;
    born.name = "Born".into();
    born.data_type = fmp12::schema::DataType::Date;
    h.h.db.tables[0].fields.push(born);
    let d = calc::Value::Date(calc::value::day_number(2021, 3, 4));
    let text = h.h.db.store_value(T, 9, &d);
    h.h.db.tables[0].records[0].values.insert(9, text);
    h.h.db.tables[0].records[0].modifications = 38;
    let mut o = h.h.db.layouts[0].objects[0].clone();
    o.id = 5;
    o.field = Some((0x104000 | T as u64, 9, 1));
    let mut twice = o.clone();
    twice.id = 6;
    twice.field = Some((0x104000 | T as u64, NAME as u64, 1));
    h.h.db.layouts[0].objects.insert(2, o);
    h.h.db.layouts[0].objects.push(twice);
    let raw = |e: &mut Engine, h: &mut FileHost, req: &str| {
        set_global(e, "$$req", req);
        let s = st(DATA_API, 0x1000, 0, None, Some("$$out"), &["$$req"]);
        (run(e, h, s), g(e, "$$out"))
    };
    // A01: the whole reply, keys in FileMaker's order, no spaces.
    let (c, out) = raw(
        &mut e,
        &mut h,
        r#"{"layouts":"People","action":"read","limit":1,"portal":[]}"#,
    );
    assert_eq!(c, 0);
    assert_eq!(
        out,
        r#"{"response":{"dataInfo":{"database":"People File","layout":"People","table":"People","totalRecordCount":4,"foundCount":4,"returnedCount":1},"data":[{"fieldData":{"Name":"Ann","Age":34,"Born":"03/04/2021"},"portalData":{},"recordId":"1","modId":"38"}]},"messages":[{"code":"0","message":"OK"}]}"#
    );
    // A02: metaData, the field placed twice listed twice.
    let (c, out) = raw(
        &mut e,
        &mut h,
        r#"{"layouts":"People","action":"metaData"}"#,
    );
    assert_eq!(c, 0);
    let j: serde_json::Value = serde_json::from_str(&out).unwrap();
    let names: Vec<&str> = j["response"]["fieldMetaData"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Name", "Age", "Born", "Name"]);
    assert!(
        out.contains(r#"{"name":"Born","type":"normal","displayType":"editText","result":"date","global":false,"autoEnter":false,"#),
        "{out}"
    );
    assert!(
        out.contains(r#""portalMetaData":{"Pets":[{"name":"Pets::Pet""#),
        "{out}"
    );
    // A03, A12, A13, the update's modId 0: the Data API's own messages.
    for (req, code, msg) in [
        (r#"{"action":"metaData"}"#, 1708, "Layout name required"),
        (
            r#"{"action":"bogus","layouts":"People"}"#,
            1708,
            "Unknown action (bogus)",
        ),
        ("not json", 1710, "Invalid value at offset 1"),
        (
            r#"{"layouts":"People","action":"update","recordId":"1","modId":"0","fieldData":{"City":"x"}}"#,
            1708,
            "Value must be an integer with a value of 1 through 72624976668147839",
        ),
        (
            r#"{"layouts":"People","action":"delete","recordId":"999999"}"#,
            101,
            "Enregistrement manquant",
        ),
        (
            r#"{"layouts":"zz","action":"read"}"#,
            105,
            "Modèle manquant",
        ),
    ] {
        let (c, out) = raw(&mut e, &mut h, req);
        assert_eq!(c, code, "{req}");
        assert_eq!(
            out,
            format!(r#"{{"response":{{}},"messages":[{{"code":"{code}","message":"{msg}"}}]}}"#)
        );
    }
    // A07: an update counts one modification (38 → 39).
    let (c, out) = raw(
        &mut e,
        &mut h,
        r#"{"layouts":"People","action":"update","recordId":"1","fieldData":{"City":"up"}}"#,
    );
    assert_eq!(c, 0);
    assert!(out.starts_with(r#"{"response":{"modId":"39"},"#), "{out}");
    // A04: create; A05: a portalData key naming no portal: 102, and the
    // id it took is not reused (A10: the duplicate gets the next one).
    let (c, out) = raw(
        &mut e,
        &mut h,
        r#"{"layouts":"People","action":"create","fieldData":{"Name":"da1"}}"#,
    );
    assert_eq!(c, 0);
    assert!(
        out.starts_with(r#"{"response":{"recordId":"5","modId":"0"},"#),
        "{out}"
    );
    let n = h.h.db.tables[0].records.len();
    let (c, _) = raw(
        &mut e,
        &mut h,
        r#"{"layouts":"People","action":"create","fieldData":{"Name":"x"},"portalData":{"H":[{"H::t":"p1"}]}}"#,
    );
    assert_eq!(c, 102);
    assert_eq!(h.h.db.tables[0].records.len(), n);
    let (c, out) = raw(
        &mut e,
        &mut h,
        r#"{"layouts":"People","action":"duplicate","recordId":"1"}"#,
    );
    assert_eq!(c, 0);
    assert!(
        out.starts_with(r#"{"response":{"recordId":"7","modId":"0"},"#),
        "{out}"
    );
}

/// SEC-02 §2.4, §2.5 through the Data API step: each action refused gives
/// 200 (201 for a field) and changes nothing; an unseen field reads empty.
/// Delete Portal Row, with the same portal, is refused too.
#[test]
fn data_api_keeps_to_the_privileges() {
    use super::privileges::access;
    use fmp12::security::{NO_ACCESS, TableAccess};
    let mut h = data_host("api-privileges");
    let mut e = Engine::new(Vec::new());
    h.h.db.access = access(|_| {});
    let before = format!("{:?}", h.h.db.tables);
    for req in [
        r#"{"action":"delete","layouts":"People","recordId":"1"}"#,
        r#"{"action":"create","layouts":"People","fieldData":{"Name":"x"}}"#,
        r#"{"action":"duplicate","layouts":"People","recordId":"1"}"#,
        r#"{"action":"update","layouts":"People","recordId":"1","fieldData":{"Name":"x"}}"#,
    ] {
        let (code, j) = api(&mut e, &mut h, req);
        assert_eq!(
            (code, &j["messages"][0]["code"]),
            (200, &"200".into()),
            "{req}"
        );
    }
    h.h.win.portal_row = 1;
    h.h.win.portal_record = Some(PortalRecord {
        to: 131,
        record: 1,
        portal: 3,
        layout: h.h.win.layout,
        parent: 0,
    });
    let row = step(
        crate::steps::sid::DELETE_PORTAL_ROW,
        StepParams::Records {
            dialog: false,
            count: None,
        },
    );
    let mut raw = raw_step(row.id, T, NAME, &[], 0x80);
    raw.raw[6..20].fill(0);
    assert_eq!(run(&mut e, &mut h, raw.clone()), 200);
    assert_eq!(format!("{:?}", h.h.db.tables), before);

    // A field the account cannot see or set; the record made goes again.
    h.h.db.access = access(|s| {
        let mut t = TableAccess {
            access: fmp12::security::RecordAccess::ALL,
            ..Default::default()
        };
        t.fields.insert(NAME, NO_ACCESS);
        s.tables.insert(T, t);
    });
    let (code, j) = api(&mut e, &mut h, r#"{"layouts":"People","limit":1}"#);
    assert_eq!(
        (code, &j["response"]["data"][0]["fieldData"]["Name"]),
        (0, &"".into())
    );
    let req = r#"{"action":"create","layouts":"People","fieldData":{"Name":"x"}}"#;
    assert_eq!(api(&mut e, &mut h, req).0, 201);
    assert_eq!(h.h.db.tables[0].records.len(), 4);

    // With every right the related records go with theirs (SCH-04 cascade).
    h.h.db.access = Default::default();
    h.h.db.relationships[0].raw = vec![fmp12::graph::RIGHT_DELETE];
    let (code, _) = api(
        &mut e,
        &mut h,
        r#"{"action":"delete","layouts":"People","recordId":"1"}"#,
    );
    assert_eq!((code, h.h.db.tables[1].records.len()), (0, 1));
    assert_eq!(*h.h.win.found, [0, 1, 2]);
}

/// « Enregistrements via ce modèle » holds for a request through that
/// layout, and only for it: the script itself still reads the field.
#[test]
fn data_api_follows_the_layouts_record_access() {
    use fmp12::security::{LAYOUTS, NO_ACCESS, RecordAccess, TableAccess, VIEW_ONLY};
    for through in [NO_ACCESS, VIEW_ONLY] {
        let mut h = data_host("api-layout");
        let id = h.h.db.layouts[0].id;
        h.h.db.access = super::privileges::access(|s| {
            for t in [T, 131] {
                let t = (
                    t,
                    TableAccess {
                        access: RecordAccess::ALL,
                        ..Default::default()
                    },
                );
                s.tables.extend([t]);
            }
            s.set_item(LAYOUTS, Some(id), VIEW_ONLY, through);
        });
        h.h.db.access.layout = Some(id);
        let mut e = Engine::new(Vec::new());
        let (code, j) = api(&mut e, &mut h, r#"{"layouts":"People","limit":1}"#);
        let row = &j["response"]["data"][0];
        let want = if through == VIEW_ONLY {
            ("Ann", "Cat")
        } else {
            ("", "")
        };
        let name = row["fieldData"]["Name"].as_str().unwrap();
        let pet = row["portalData"]["Pets"][0]["Pets::Pet"].as_str().unwrap();
        assert_eq!((code, (name, pet)), (0, want));
        let find = r#"{"layouts":"People","query":[{"Name":"Ann"}]}"#;
        let found = if through == VIEW_ONLY { 0 } else { 401 };
        assert_eq!(api(&mut e, &mut h, find).0, found);
        for req in [
            r#"{"action":"create","layouts":"People","fieldData":{"Name":"x"}}"#,
            r#"{"action":"update","layouts":"People","recordId":"1","fieldData":{"Name":"x"}}"#,
            r#"{"action":"delete","layouts":"People","recordId":"1"}"#,
        ] {
            assert_eq!(api(&mut e, &mut h, req).0, 200, "{req}");
        }
        assert_eq!(h.h.db.tables[0].records.len(), 4);
        // The script's own steps are not held to it; the window's layout
        // is the user's again after the run.
        assert_eq!(run(&mut e, &mut h, set_field(NAME, "\"Zoe\"")), 0);
        assert_eq!(h.h.db.tables[0].records[0].values[&NAME], "Zoe");
        assert_eq!(h.h.db.access.layout, Some(id));
    }
}

/// A create refused on another file's table leaves no record pending there.
#[test]
fn data_api_create_refused_in_another_file_leaves_nothing() {
    let mut h = data_host("api-foreign");
    let locale = h.h.db.locale.clone();
    let view = super::db(PEOPLE).into_writable_external(1, &locale);
    let ext = view.tables[0].id;
    h.h.db.external = [(1, Ok(std::sync::Arc::new(view)))].into();
    let home = (h.h.db.layouts[0].table_occurrence & 0xFFF) as u32;
    let o = h.h.db.occurrences.iter_mut().find(|o| o.id == home);
    o.unwrap().base_table = ext;
    let mut e = Engine::new(Vec::new());
    // The table itself takes new records.
    assert!(h.h.db.clone().new_record(ext).is_some());
    for data in [r#"{"Name":"x"}"#, "{}"] {
        for portal in ["", r#","portalData":{"Nope":[]}"#] {
            let req =
                format!(r#"{{"action":"create","layouts":"People","fieldData":{data}{portal}}}"#);
            assert_eq!(api(&mut e, &mut h, &req).0, 200, "{req}");
            assert!(!h.h.db.foreign_pending(), "{req}");
            assert_eq!(h.h.db.table(ext).unwrap().records.len(), 4);
        }
    }
}

/// A delete that moves the records after it keeps the open one: Revert
/// Record puts its own values back, not over the next record.
#[test]
fn open_record_follows_a_delete() {
    let mut h = data_host("open-follows");
    h.h.win.current = 2;
    let mut e = Engine::new(Vec::new());
    set_global(
        &mut e,
        "$$req",
        r#"{"action":"delete","layouts":"People","recordId":"1"}"#,
    );
    e.scripts = vec![script(
        1,
        vec![
            set_field(CITY, "\"Lyon\""),
            st(DATA_API, 0x1000, 0, None, Some("$$out"), &["$$req"]),
            super::steps::exit_c(&h.h, "Get ( RecordOpenState ) & People::Name"),
        ],
    )];
    let o = e.perform(&mut h, 1, None);
    assert_eq!(o.result.to_text(), "2Cid", "{}", g(&e, "$$out"));
    e.scripts[0].steps = vec![plain(id::REVERT_RECORD)];
    assert_eq!(e.perform(&mut h, 1, None).last_error, 0);
    let cities: Vec<_> = (h.h.db.tables[0].records.iter())
        .map(|r| (&*r.values[&NAME], &*r.values[&CITY]))
        .collect();
    assert_eq!(cities, [("Bob", "Oslo"), ("Cid", "Rome"), ("Dee", "Paris")]);
    assert_eq!((&h.h.win.found[..], h.h.win.current), (&[0, 1, 2][..], 1));
}
