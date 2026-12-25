//! Data file steps, PDF documents, Go to List of Records, Configure
//! Persistent Data: what FileMaker 26 returned for the same steps
//! (`tools/oracle/datafiles`, FORMAT.md §8), on a temporary folder.

use super::*;
use crate::datafiles::*;
use crate::files::{Disk, encode_path_list};

pub(super) struct FileHost {
    pub(super) h: TestHost,
    pub(super) disk: Disk,
    pub(super) asked: Vec<String>,
    pub(super) ui: Vec<UiRequest>,
    /// [`Host::file_bytes`].
    pub(super) file: Option<Vec<u8>>,
}

impl Host for FileHost {
    fn db(&mut self) -> &mut Database {
        &mut self.h.db
    }
    fn window(&mut self) -> &mut Window {
        &mut self.h.win
    }
    fn file_stat(&mut self, path: &str) -> Result<Option<crate::FileStat>, u32> {
        self.disk.stat(path)
    }
    fn file_read(&mut self, path: &str) -> Result<Vec<u8>, u32> {
        self.disk.read(path)
    }
    fn database_folder(&mut self) -> Option<std::path::PathBuf> {
        self.disk.folder.clone()
    }
    fn folder_source(
        &mut self,
        path: &str,
        o: fmstore::textio::FolderOptions,
    ) -> Result<engine::import::FolderSource, u32> {
        self.disk.folder(path, o)
    }
    fn file_write(&mut self, path: &str, data: &[u8], folders: bool) -> Result<(), u32> {
        self.disk.write(path, data, folders)
    }
    fn file_write_at(&mut self, path: &str, pos: usize, data: &[u8]) -> Result<(), u32> {
        self.disk.write_at(path, pos, data)
    }
    fn file_delete(&mut self, path: &str) -> Result<(), u32> {
        self.disk.delete(path)
    }
    fn file_rename(&mut self, from: &str, to: &str) -> Result<(), u32> {
        self.disk.rename(from, to)
    }
    fn file_confirm(&mut self, path: &str) {
        self.asked.push(path.to_string());
        self.disk.confirm(path);
    }
    fn file_bytes(&mut self) -> Option<Vec<u8>> {
        self.file.clone()
    }
    fn ui(&mut self, r: &UiRequest) -> Answer {
        self.ui.push(r.clone());
        match r {
            UiRequest::Index { .. } | UiRequest::FolderPath { .. } => Answer::Cancel,
            _ => Answer::Continue,
        }
    }
}

/// A fresh folder under the system's temporary folder.
pub(super) fn folder(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("basecraft-df-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub(super) fn host(name: &str) -> FileHost {
    FileHost {
        h: TestHost::new(PEOPLE),
        disk: Disk {
            folder: Some(folder(name)),
            confirmed: Vec::new(),
        },
        asked: Vec::new(),
        ui: Vec::new(),
        file: None,
    }
}

pub(super) fn compile(src: &str) -> Calc {
    text::Names {
        db: &TestHost::new(PEOPLE).db,
        scripts: &[],
    }
    .compile(src)
    .unwrap()
}

/// A step as FileMaker 26 stores it: option bits, bytes 22–23, a path
/// list (`[128]` key 130, option 0x20), a target variable (`[160]`) and
/// calculations at `[128 + i]`.
pub(super) fn st(
    id: u16,
    opt: u32,
    arg: u16,
    path: Option<&str>,
    target: Option<&str>,
    calcs: &[&str],
) -> Step {
    let mut raw = vec![0u8; 28];
    let mut p = fmp12::scripts::RawParams::default();
    let mut options = opt;
    if let Some(path) = path {
        p.kv.insert((vec![128], 130), encode_path_list(&[path]));
        options |= 0x20;
    }
    if let Some(t) = target {
        p.kv.insert((vec![160], 1), t.bytes().map(|c| c ^ 0x5A).collect());
        raw[6..9].copy_from_slice(&[2, 1, 0]);
        raw[12..15].copy_from_slice(&[2, 1, 0x20]);
        raw[18..20].copy_from_slice(&[0, 1]);
        options |= 0x5;
    }
    for (i, c) in calcs.iter().enumerate() {
        if !c.is_empty() {
            p.kv.insert((vec![128 + i as u32, 5], 5), compile(c).0);
        }
    }
    Step {
        id,
        enabled: true,
        options,
        arg,
        raw,
        raw_params: p,
        params: StepParams::Other,
    }
}

/// Runs one step; its error.
pub(super) fn run(e: &mut Engine, h: &mut FileHost, s: Step) -> u32 {
    e.run_step(h, &s).last_error
}

pub(super) fn g(e: &Engine, name: &str) -> String {
    e.session
        .globals
        .get(&(name.to_lowercase(), 1))
        .map(|v| v.to_text())
        .unwrap_or_default()
}

#[test]
fn data_files_as_filemaker() {
    let mut h = host("seq");
    let mut e = Engine::new(Vec::new());
    let f = "file:bc.txt";
    // Missing file: Get File Exists 0, Get File Size and Open 100.
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(GET_FILE_EXISTS, 0, 0, Some(f), Some("$$x"), &[])
        ),
        0
    );
    assert_eq!(g(&e, "$$x"), "0");
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(GET_FILE_SIZE, 0, 0, Some(f), Some("$$x"), &[])
        ),
        100
    );
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(OPEN_DATA_FILE, 0, 0, Some(f), Some("$$id"), &[])
        ),
        100
    );
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(CREATE_DATA_FILE, 0, 0, Some(f), None, &[])
        ),
        0
    );
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(GET_FILE_EXISTS, 0, 0, Some(f), Some("$$x"), &[])
        ),
        0
    );
    assert_eq!(g(&e, "$$x"), "1");
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(OPEN_DATA_FILE, 0, 0, Some(f), Some("$$id"), &[])
        ),
        0
    );
    assert_eq!(g(&e, "$$id"), "1");
    // Already open: 300.
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(OPEN_DATA_FILE, 0, 0, Some(f), Some("$$id2"), &[])
        ),
        300
    );
    let pos = |e: &mut Engine, h: &mut FileHost| {
        let s = st(
            GET_DATA_FILE_POSITION,
            0x4000,
            0,
            None,
            Some("$$pos"),
            &["$$id"],
        );
        assert_eq!(run(e, h, s), 0);
        g(e, "$$pos")
    };
    // Written in place, not swapped in: no temporary file is needed.
    let tmp = h.disk.folder.as_ref().unwrap().join("bc.txt.basecraft-tmp");
    std::fs::create_dir(&tmp).unwrap();
    // Write UTF-8 "héllo" + line feed: 7 bytes; UTF-16 "ab": 4 more.
    e.session
        .globals
        .insert(("$$d".into(), 1), Value::text("héllo"));
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(WRITE_DATA_FILE, 0x4200, 2, None, Some("$$d"), &["$$id"])
        ),
        0
    );
    assert_eq!(pos(&mut e, &mut h), "7");
    e.session
        .globals
        .insert(("$$d".into(), 1), Value::text("ab"));
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(WRITE_DATA_FILE, 0x4000, 1, None, Some("$$d"), &["$$id"])
        ),
        0
    );
    assert_eq!(pos(&mut e, &mut h), "11");
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(CLOSE_DATA_FILE, 0x4000, 0, None, None, &["$$id"])
        ),
        0
    );
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(GET_FILE_SIZE, 0, 0, Some(f), Some("$$x"), &[])
        ),
        0
    );
    assert_eq!(g(&e, "$$x"), "11");
    let disk = std::fs::read(h.disk.folder.as_ref().unwrap().join("bc.txt")).unwrap();
    assert_eq!(disk, b"h\xc3\xa9llo\na\0b\0");
    // A new file id; closing twice, unknown ids: 100.
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(CLOSE_DATA_FILE, 0x4000, 0, None, None, &["$$id"])
        ),
        100
    );
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(OPEN_DATA_FILE, 0, 0, Some(f), Some("$$id"), &[])
        ),
        0
    );
    assert_eq!(g(&e, "$$id"), "2");
    // Overwrite "abcdefghij", then positions and counts (sem5).
    std::fs::write(
        h.disk.folder.as_ref().unwrap().join("bc.txt"),
        b"abcdefghij",
    )
    .unwrap();
    let set = |e: &mut Engine, h: &mut FileHost, n: &str| {
        let s = st(SET_DATA_FILE_POSITION, 0xC000, 0, None, None, &["$$id", n]);
        run(e, h, s)
    };
    let read = |e: &mut Engine, h: &mut FileHost, arg: u16, n: Option<&str>| {
        let s = match n {
            Some(n) => st(READ_DATA_FILE, 0xC000, arg, None, Some("$$r"), &["$$id", n]),
            None => st(READ_DATA_FILE, 0x4000, arg, None, Some("$$r"), &["$$id"]),
        };
        let err = run(e, h, s);
        (err, g(e, "$$r"))
    };
    assert_eq!(set(&mut e, &mut h, "3"), 0);
    assert_eq!(read(&mut e, &mut h, 2, Some("2")), (0, "de".into()));
    assert_eq!(pos(&mut e, &mut h), "5");
    assert_eq!(set(&mut e, &mut h, "100"), 0);
    assert_eq!(pos(&mut e, &mut h), "100");
    assert_eq!(set(&mut e, &mut h, "-2"), 14);
    assert_eq!(pos(&mut e, &mut h), "100");
    assert_eq!(set(&mut e, &mut h, "10"), 0);
    assert_eq!(read(&mut e, &mut h, 2, Some("1")), (10, "".into()));
    // No count: the whole file, whatever the position.
    assert_eq!(read(&mut e, &mut h, 2, None), (0, "abcdefghij".into()));
    assert_eq!(set(&mut e, &mut h, "0"), 0);
    assert_eq!(read(&mut e, &mut h, 2, Some("0")), (0, "".into()));
    assert_eq!(
        read(&mut e, &mut h, 2, Some("100")),
        (10, "abcdefghij".into())
    );
    // UTF-16: the count is in characters, little-endian.
    assert_eq!(set(&mut e, &mut h, "0"), 0);
    let (err, r) = read(&mut e, &mut h, 1, Some("2"));
    assert_eq!(
        (err, r.encode_utf16().collect::<Vec<_>>()),
        (0, vec![0x6261, 0x6463])
    );
    // Bytes: a container named after the file.
    assert_eq!(set(&mut e, &mut h, "0"), 0);
    run(
        &mut e,
        &mut h,
        st(READ_DATA_FILE, 0xC000, 3, None, Some("$$r"), &["$$id", "4"]),
    );
    match e.session.globals.get(&("$$r".into(), 1)) {
        Some(Value::Container(c)) => assert_eq!(
            (c.name.as_str(), c.data.as_slice()),
            ("bc.txt", &b"abcd"[..])
        ),
        v => panic!("{v:?}"),
    }
    // Writes overwrite at the position: "XY" + LF at 2.
    assert_eq!(set(&mut e, &mut h, "2"), 0);
    e.session
        .globals
        .insert(("$$d".into(), 1), Value::text("XY"));
    run(
        &mut e,
        &mut h,
        st(WRITE_DATA_FILE, 0x4200, 2, None, Some("$$d"), &["$$id"]),
    );
    assert_eq!(read(&mut e, &mut h, 2, None), (0, "abXY\nfghij".into()));
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(CLOSE_DATA_FILE, 0x4000, 0, None, None, &["$$id"])
        ),
        0
    );
    std::fs::remove_dir(&tmp).unwrap();
    // Create Data File empties an existing file.
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(CREATE_DATA_FILE, 0, 0, Some(f), None, &[])
        ),
        0
    );
    run(
        &mut e,
        &mut h,
        st(GET_FILE_SIZE, 0, 0, Some(f), Some("$$x"), &[]),
    );
    assert_eq!(g(&e, "$$x"), "0");
    // Rename, delete; missing files 100.
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(RENAME_FILE, 0x4000, 0, Some(f), None, &["\"bc2.txt\""])
        ),
        0
    );
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(RENAME_FILE, 0x4000, 0, Some(f), None, &["\"bc3.txt\""])
        ),
        100
    );
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(DELETE_FILE, 0, 0, Some("file:bc2.txt"), None, &[])
        ),
        0
    );
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(DELETE_FILE, 0, 0, Some("file:bc2.txt"), None, &[])
        ),
        100
    );
    // A folder is not a file: exists 0, size 100.
    std::fs::create_dir(h.disk.folder.as_ref().unwrap().join("sub")).unwrap();
    run(
        &mut e,
        &mut h,
        st(GET_FILE_EXISTS, 0, 0, Some("file:sub"), Some("$$x"), &[]),
    );
    assert_eq!(g(&e, "$$x"), "0");
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(GET_FILE_SIZE, 0, 0, Some("file:sub"), Some("$$x"), &[])
        ),
        100
    );
    // A path list in a variable: Open takes the first file that exists.
    run(
        &mut e,
        &mut h,
        st(CREATE_DATA_FILE, 0, 0, Some("file:b3.txt"), None, &[]),
    );
    e.session
        .globals
        .insert(("$$p".into(), 1), Value::text("file:nope.txt\rfile:b3.txt"));
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(OPEN_DATA_FILE, 0, 0, Some("$$p"), Some("$$id"), &[])
        ),
        0
    );
    assert_eq!(g(&e, "$$id"), "3");
    // A step that finds no file system: 3.
    let mut plain = TestHost::new(PEOPLE);
    let s = st(GET_FILE_EXISTS, 0, 0, Some(f), Some("$$x"), &[]);
    assert_eq!(e.run_step(&mut plain, &s).last_error, 3);
}

#[test]
fn writes_outside_the_folder_ask_first() {
    let mut h = host("ask");
    let outside = folder("ask-out").join("x.txt");
    let fm = format!("/{}", outside.to_string_lossy().replace('\\', "/"));
    let fm = fm.replacen("//", "/", 1);
    let mut e = Engine::new(Vec::new());
    let s = st(CREATE_DATA_FILE, 0, 0, Some(&fm), None, &[]);
    let mut run = e.start_step(&mut h, &s);
    match run.resume(&mut e, &mut h, Answer::Start) {
        Status::Suspended(Suspend::Ui(UiRequest::ConfirmFile { path })) => assert_eq!(path, fm),
        st => panic!("{st:?}"),
    }
    assert!(!outside.exists());
    // Allowed: the step runs again and writes.
    match run.resume(&mut e, &mut h, Answer::Continue) {
        Status::Finished(o) => assert_eq!(o.last_error, 0),
        st => panic!("{st:?}"),
    }
    assert!(outside.exists());
    assert_eq!(h.asked, std::slice::from_ref(&fm));
    // Refused: error 1, nothing written.
    let other = fm.replace("x.txt", "y.txt");
    let s = st(CREATE_DATA_FILE, 0, 0, Some(&other), None, &[]);
    let mut run = e.start_step(&mut h, &s);
    assert!(matches!(
        run.resume(&mut e, &mut h, Answer::Start),
        Status::Suspended(_)
    ));
    match run.resume(&mut e, &mut h, Answer::Cancel) {
        Status::Finished(o) => assert_eq!(o.last_error, 1),
        st => panic!("{st:?}"),
    }
    assert!(!outside.with_file_name("y.txt").exists());
}

#[test]
fn pdf_documents_as_filemaker() {
    let mut h = host("pdf");
    let mut e = Engine::new(Vec::new());
    let out = "file:out.pdf";
    // Nothing open: Cancel 0, Close 5, Append 829.
    assert_eq!(
        run(&mut e, &mut h, st(CANCEL_PDF, 0, 0, None, None, &[])),
        0
    );
    assert_eq!(
        run(&mut e, &mut h, st(CLOSE_PDF, 0, 0, Some(out), None, &[])),
        5
    );
    assert_eq!(
        run(&mut e, &mut h, st(APPEND_PDF, 0, 0, Some(out), None, &[])),
        829
    );
    assert_eq!(
        run(&mut e, &mut h, st(CREATE_PDF, 0, 0, None, None, &[])),
        0
    );
    assert_eq!(
        run(&mut e, &mut h, st(CREATE_PDF, 0, 0, None, None, &[])),
        833
    );
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(APPEND_PDF, 0, 0, Some("file:none.pdf"), None, &[])
        ),
        100
    );
    // Two documents of 1 and 2 pages.
    let dir = h.disk.folder.clone().unwrap();
    for (name, n) in [("a.pdf", 1), ("b.pdf", 2)] {
        use fmstore::pdf::{PdfOptions, PdfPage, write_pdf};
        let pages = vec![PdfPage::default(); n];
        let p = write_pdf(&pages, &Default::default(), &[], &PdfOptions::default()).unwrap();
        std::fs::write(dir.join(name), p).unwrap();
    }
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(APPEND_PDF, 0, 0, Some("file:a.pdf"), None, &[])
        ),
        0
    );
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(APPEND_PDF, 0, 0, Some("file:b.pdf"), None, &[])
        ),
        0
    );
    assert_eq!(
        run(&mut e, &mut h, st(CLOSE_PDF, 0, 0, Some(out), None, &[])),
        0
    );
    let merged = std::fs::read(dir.join("out.pdf")).unwrap();
    let pages = |b: &[u8]| fmstore::pdfsteps::PdfDoc::open(b, String::new()).map(|d| d.pages.len());
    assert_eq!(pages(&merged), Some(3));
    // Open PDF, append, cancel: the file stays as it was.
    assert_eq!(
        run(&mut e, &mut h, st(OPEN_PDF, 0, 0, Some(out), None, &[])),
        0
    );
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(APPEND_PDF, 0, 0, Some("file:a.pdf"), None, &[])
        ),
        0
    );
    assert_eq!(
        run(&mut e, &mut h, st(CANCEL_PDF, 0, 0, None, None, &[])),
        0
    );
    assert_eq!(std::fs::read(dir.join("out.pdf")).unwrap(), merged);
    // Print PDF of a missing file: 100.
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(PRINT_PDF, 0x80, 0, Some("file:nope.pdf"), None, &[])
        ),
        100
    );
    // An empty document saves a PDF with no pages.
    run(&mut e, &mut h, st(CREATE_PDF, 0, 0, None, None, &[]));
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(CLOSE_PDF, 0, 0, Some("file:e.pdf"), None, &[])
        ),
        0
    );
    assert_eq!(pages(&std::fs::read(dir.join("e.pdf")).unwrap()), Some(0));
}

#[test]
fn list_of_records_persistent_data_and_inserts() {
    let mut h = host("misc");
    let mut e = Engine::new(Vec::new());
    let ids: Vec<u32> = h.h.db.tables[0].records.iter().map(|r| r.id).collect();
    // The list at parameter 7, in its order; ids that match nothing: 101.
    let list = |l: &str| {
        let mut calcs = vec![""; 7];
        calcs.push(l);
        st(GO_TO_LIST_OF_RECORDS, 0x4000, 1, None, None, &calcs)
    };
    let l = format!("\"{}¶{}\"", ids[2], ids[0]);
    assert_eq!(run(&mut e, &mut h, list(&l)), 0);
    assert_eq!(*h.h.win.found, [2, 0]);
    let l = format!("\"{}¶999¶{}\"", ids[1], ids[1]);
    assert_eq!(run(&mut e, &mut h, list(&l)), 101);
    assert_eq!(*h.h.win.found, [1]);
    assert_eq!(run(&mut e, &mut h, list("\"999\"")), 401);
    assert!(h.h.win.found.is_empty());
    assert_eq!(run(&mut e, &mut h, list("\"\"")), 401);
    // Configure Persistent Data: the name is required.
    let mut s = st(
        CONFIGURE_PERSISTENT_DATA,
        0xC004,
        0,
        None,
        None,
        &["", "\"v1\""],
    );
    assert_eq!(run(&mut e, &mut h, s.clone()), 5);
    s.raw_params
        .kv
        .insert((vec![128], 1), b"key".iter().map(|c| c ^ 0x5A).collect());
    assert_eq!(run(&mut e, &mut h, s), 0);
    // Claris help: entries by name and instance id, types kept, IDs in
    // creation order, "?" when missing, deleting a missing one 10.
    let named = |calcs: &[&str]| {
        let mut x = st(CONFIGURE_PERSISTENT_DATA, 0xC004, 0, None, None, calcs);
        let name = b"key".iter().map(|c| c ^ 0x5A).collect();
        x.raw_params.kv.insert((vec![128], 1), name);
        x
    };
    assert_eq!(run(&mut e, &mut h, named(&["", "41 + 1", "\"A\""])), 0);
    assert_eq!(run(&mut e, &mut h, named(&["", "\"v2\""])), 0);
    let ev =
        |e: &mut Engine, h: &mut FileHost, c: &str| e.evaluate(h, &compile(c)).unwrap().to_text();
    assert_eq!(
        ev(&mut e, &mut h, "GetPersistentData ( \"key\" ; \"\" )"),
        "v2"
    );
    assert_eq!(
        ev(&mut e, &mut h, "GetPersistentData ( \"key\" ; \"A\" ) + 1"),
        "43"
    );
    assert_eq!(
        ev(&mut e, &mut h, "GetPersistentData ( \"key\" ; \"B\" )"),
        "?"
    );
    assert_eq!(
        ev(&mut e, &mut h, "ListPersistentDataIDs ( \"key\" )"),
        "\rA"
    );
    assert_eq!(run(&mut e, &mut h, named(&[""])), 0);
    assert_eq!(ev(&mut e, &mut h, "ListPersistentDataIDs ( \"key\" )"), "A");
    assert_eq!(run(&mut e, &mut h, named(&[""])), 10);
    // Insert Object is obsolete (4); Insert PDF / Audio-Video with no field 3.
    assert_eq!(run(&mut e, &mut h, Step::new(INSERT_OBJECT)), 4);
    assert_eq!(run(&mut e, &mut h, Step::new(INSERT_PDF)), 3);
    assert_eq!(run(&mut e, &mut h, Step::new(INSERT_AUDIO_VIDEO)), 3);
    // Configure Local Notification / AI Account with no parameters: 5.
    assert_eq!(run(&mut e, &mut h, Step::new(187)), 5);
    assert_eq!(run(&mut e, &mut h, Step::new(212)), 5);
}

/// Import Records, Export Records and Export Field Contents with a stored
/// file and no dialog, laid out as FileMaker 26 writes them (root keys 132
/// and 133, FORMAT.md §8).
#[test]
fn stored_import_and_export() {
    let mut h = host("io");
    let mut e = Engine::new(Vec::new());
    let dir = h.disk.folder.clone().unwrap();
    std::fs::write(dir.join("in.csv"), "Eve,50\r\nFay,60\r\n").unwrap();
    let to = [4, 3, 0xD0, 0, (T - 128) as u8];
    // Add; auto-enter; UTF-8; Name ← 1, Age ← 2.
    let mut imp = st(35, 0x80, 1, Some("file:in.csv"), None, &[]);
    let mut b = to.to_vec();
    b.extend([0, 2, 5, 0, 2, 2, 1, NAME as u8, 0, 2, 1, AGE as u8, 0]);
    imp.raw_params.kv.insert((vec![], 132), b);
    assert_eq!(run(&mut e, &mut h, imp.clone()), 0);
    assert_eq!(h.h.names(), ["Eve", "Fay"]);
    assert_eq!(h.h.db.tables[0].records.len(), 6);
    // A missing file: 100, nothing imported.
    let mut named = imp.clone();
    imp.raw_params
        .kv
        .insert((vec![128], 130), encode_path_list(&["file:none.csv"]));
    assert_eq!(run(&mut e, &mut h, imp), 100);
    assert_eq!(h.h.db.tables[0].records.len(), 6);
    // Export the found set's Name, Age as UTF-16 text.
    let mut exp = st(36, 0x80, 0, Some("file:out.tab"), None, &[]);
    let mut b = vec![0, 2];
    for f in [NAME, AGE] {
        b.extend(to);
        b.extend([2, 1, f as u8, 0, 1, 2, 1, 0, 2, 1, 0, 0, 1]);
    }
    b.extend([0, 0, 0, 3, 1]);
    exp.raw_params.kv.insert((vec![], 133), b);
    assert_eq!(run(&mut e, &mut h, exp), 0);
    let out = std::fs::read(dir.join("out.tab")).unwrap();
    let text: Vec<u16> = out[2..]
        .chunks(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    assert_eq!(out[..2], [0xFF, 0xFE]);
    assert_eq!(String::from_utf16_lossy(&text), "Eve\t50\r\nFay\t60\r\n");
    // Export Field Contents [People::Name; file:sub/n.txt; create folders].
    let mut ef = st(132, 0x200, 0, Some("file:sub/n.txt"), None, &[]);
    ef.raw[6..11].copy_from_slice(&to);
    ef.raw[12..15].copy_from_slice(&[2, 1, NAME as u8]);
    ef.raw[18..20].copy_from_slice(&[0, 1]);
    assert_eq!(run(&mut e, &mut h, ef), 0);
    // SCR-24 §2.5: UTF-16LE after a byte order mark.
    assert_eq!(
        std::fs::read(dir.join("sub/n.txt")).unwrap(),
        [0xFF, 0xFE, b'E', 0, b'v', 0, b'e', 0]
    );
    // Field names in row 1 (key 135 = 0001…): rows 0 and 1 are skipped.
    std::fs::write(dir.join("in.csv"), "x,1\r\nName,Age\r\nGil,70\r\n").unwrap();
    named
        .raw_params
        .kv
        .insert((vec![], 135), vec![0, 1, 0xFF, 0xFF, 0xFF, 0xFF, 1, 0x53]);
    assert_eq!(run(&mut e, &mut h, named), 0);
    assert_eq!(h.h.names(), ["Gil"]);
    assert_eq!(h.h.db.tables[0].records.len(), 7);
}

/// Import Records [No dialog; folder "file:imp/"; pictures by reference,
/// no subfolders] (IO-06, `fmstore::folderimport`): one record per
/// picture by name, the first two source fields on the fields marked
/// Import, 700 for the text file; a missing folder 100.
#[test]
fn import_stored_folder() {
    let mut h = host("folder");
    let mut e = Engine::new(Vec::new());
    let dir = h.disk.folder.clone().unwrap().join("imp");
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["b.jpg", "a.png", "t.txt"] {
        std::fs::write(dir.join(f), "x").unwrap();
    }
    let mut imp = st(35, 0x80, crate::io::FOLDER, Some("file:imp/"), None, &[]);
    let to = [4, 3, 0xD0, 0, (T - 128) as u8];
    let mut b = to.to_vec();
    // Add; UTF-8; City ← Image, Age skipped, Name ← Nom du fichier.
    b.extend([0, 0, 5, 0, 3]);
    b.extend([2, 1, CITY as u8, 0, 2, 1, AGE as u8, 1, 2, 1, NAME as u8, 0]);
    imp.raw_params.kv.insert((vec![], 132), b);
    imp.raw_params
        .kv
        .insert((vec![], 134), b"BTCH\x00\x01\x01\x01\x00".to_vec());
    assert_eq!(run(&mut e, &mut h, imp.clone()), 700);
    assert_eq!(h.h.names(), ["a.png", "b.jpg"]);
    let t = &h.h.db.tables[0];
    let city = &t.records[h.h.win.found[0]].values[&CITY];
    assert!(
        city.starts_with("image:/") && city.ends_with("/imp/a.png"),
        "{city}"
    );
    imp.raw_params
        .kv
        .insert((vec![128], 130), encode_path_list(&["file:none/"]));
    assert_eq!(run(&mut e, &mut h, imp), 100);
}

/// Import Records whose stored target (key 132's occurrence, IO-01 v1.1
/// §2.6) is another table than the window's: the records go there, the
/// window's found set stays (🔸).
#[test]
fn import_stored_into_another_table() {
    let mut h = host("othertable");
    let db = &mut h.h.db;
    let mut pet = db.tables[0].fields[0].clone();
    (pet.id, pet.name) = (1, "Pet".into());
    db.tables.push(engine::Table::new(131, "Pets", vec![pet]));
    db.occurrences.push(fmp12::graph::TableOccurrence {
        id: 131,
        name: "Pets".into(),
        base_table: 131,
        ..Default::default()
    });
    let people = h.h.names();
    let dir = h.disk.folder.clone().unwrap();
    std::fs::write(
        dir.join("pets.csv"),
        "Cat
Dog
",
    )
    .unwrap();
    let mut imp = st(35, 0x80, 1, Some("file:pets.csv"), None, &[]);
    // Occurrence 131; add; UTF-8; column 1 on field 1.
    let k = vec![4, 3, 0xD0, 0, 3, 0, 0, 5, 0, 1, 2, 1, 1, 0];
    imp.raw_params.kv.insert((vec![], 132), k);
    assert_eq!(run(&mut Engine::new(Vec::new()), &mut h, imp), 0);
    let pets = &h.h.db.tables[1].records;
    let pets: Vec<&str> = pets.iter().map(|r| r.values[&1].as_str()).collect();
    assert_eq!(pets, ["Cat", "Dog"]);
    assert_eq!(h.h.names(), people);
}

/// Import Records [No dialog; XML data source "people.xml" through the
/// style sheet "people.xsl"] as FileMaker 26 stored it (root key 134), no
/// mapping stored: the columns go to the fields of the same name.
#[test]
fn import_stored_xml_with_style_sheet() {
    let mut h = host("xmlimport");
    let dir = h.disk.folder.clone().unwrap();
    std::fs::write(
        dir.join("people.xml"),
        r#"<people><person city="Lyon"><name>Eve</name></person><person city="Nice"><name>Fay</name></person></people>"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("people.xsl"),
        r#"<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
<xsl:template match="/"><FMPXMLRESULT xmlns="http://www.filemaker.com/fmpxmlresult">
<METADATA><FIELD NAME="Name"/><FIELD NAME="City"/></METADATA><RESULTSET>
<xsl:for-each select="people/person"><ROW><COL><DATA><xsl:value-of select="name"/></DATA></COL>
<COL><DATA><xsl:value-of select="@city"/></DATA></COL></ROW></xsl:for-each>
</RESULTSET></FMPXMLRESULT></xsl:template></xsl:stylesheet>"#,
    )
    .unwrap();
    let hex = |s: &str| -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    };
    let mut e = Engine::new(vec![]);
    let mut imp = st(35, 0x80, 4, Some("file:people.xml"), None, &[]);
    imp.raw_params.kv.insert(
        (vec![], 134),
        hex("584d4c200001010a2a3f352a363f742237360100000001043c33363f000a2a3f352a363f74222936"),
    );
    // With the dialog: the dialog opens with the stored source.
    let mut with_dialog = imp.clone();
    with_dialog.options &= !0x80;
    assert_eq!(run(&mut e, &mut h, with_dialog), 0);
    assert_eq!(
        h.ui,
        [UiRequest::Import {
            dialog: true,
            source: 4,
            stored: Some(crate::io::ImportSource::Xml {
                xml: "file:people.xml".into(),
                xsl: Some("file:people.xsl".into()),
            }),
        }]
    );
    assert_eq!(h.h.db.tables[0].records.len(), 4);
    assert_eq!(run(&mut e, &mut h, imp.clone()), 0);
    assert_eq!(h.h.names(), ["Eve", "Fay"]);
    let t = &h.h.db.tables[0];
    assert_eq!(t.records.len(), 6);
    assert_eq!(t.records[5].values[&CITY], "Nice");
    // A style sheet that is not one: FileMaker's XSL error.
    std::fs::write(dir.join("people.xsl"), "<x/>").unwrap();
    assert_eq!(run(&mut e, &mut h, imp.clone()), crate::io::XSL_ERROR);
    // IO-03 v1.2: a result that is not FMPXMLRESULT is 717.
    std::fs::write(
        dir.join("people.xsl"),
        r#"<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
<xsl:template match="/"><FMPDSORESULT/></xsl:template></xsl:stylesheet>"#,
    )
    .unwrap();
    assert_eq!(run(&mut e, &mut h, imp.clone()), 717);
    // An ODBC source in a build without ODBC: 1400; with ODBC, a data
    // source that does not exist: 802 (IO-05 I09).
    let mut odbc = st(35, 0x80, 5, None, None, &[]);
    odbc.raw_params.kv.insert(
        (vec![], 134),
        // DSN "BCNoDSN", no account, query "SELECT 1".
        hex("4f444243000107181914351e0914000000000008091f161f190e7a6b"),
    );
    // IO-05 v1.2: a step stored by `fmstore` (source 0005, key 134 =
    // I13's form, a query of 128 bytes or more); with an import order its
    // line names the table, the method and the character set (I11), and
    // holds the whole query.
    let q = format!("SELECT {} FROM t", "a".repeat(200));
    let profile = fmstore::odbcimport::Profile {
        dsn: "BCNoDSN".into(),
        query: Some(q.clone()),
        ..Default::default()
    };
    let mut pasted = st(35, 0x80, fmstore::odbcimport::SOURCE, None, None, &[]);
    pasted
        .raw_params
        .kv
        .insert((vec![], 134), profile.bytes().unwrap());
    let to = h.db().occurrences[0].id;
    let occ = h.db().occurrences[0].name.clone();
    let [hi, lo] = u16::try_from(to - 128).unwrap().to_be_bytes();
    // The occurrence, Add, no option, Windows ANSI, no field.
    let k132 = vec![4, 3, 0xD0, hi, lo, 0, 0, 0, 0, 0];
    pasted.raw_params.kv.insert((vec![], 132), k132);
    // IO-05 §2.6: the step's line.
    let names = crate::text::Names {
        db: h.db(),
        scripts: &[],
    };
    assert_eq!(
        crate::text::step_text_in(&odbc, &names, true),
        "Importer enregistrements [Avec boîte de dialogue:Non; DSN : BCNoDSN; Texte SQL : SELECT 1]"
    );
    assert_eq!(
        crate::text::step_text_in(&pasted, &names, true),
        format!(
            "Importer enregistrements [Avec boîte de dialogue:Non; Table: {occ}; DSN : BCNoDSN; Texte SQL : {q}; Ajouter; Windows ANSI]"
        )
    );
    let want = match engine::odbc::AVAILABLE {
        true => u32::from(fmstore::odbcimport::DSN_ERROR),
        false => crate::io::ODBC_UNAVAILABLE,
    };
    assert_eq!(run(&mut e, &mut h, odbc), want);
    assert_eq!(run(&mut e, &mut h, pasted), want);
}

/// REC-08 v1.3 R01–R06: Insert File by reference stores `file:` +
/// the path relative to the database's folder, then the absolute line;
/// Insert Picture `size:w,h`, `image:` + the relative path, then the
/// absolute line; Insert Picture given a file path: 100, nothing stored.
#[test]
fn insert_by_reference() {
    const C: u32 = 20;
    let mut h = host("ref");
    let def = fmp12::schema::Field {
        name: "C".into(),
        options: [&[1u8, 6][..], &fmstore::options::Options::PLAIN.bytes()].concat(),
        ..Default::default()
    };
    h.h.db.tables[0].fields.push(engine::Field {
        id: C,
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
    let src_name = format!("basecraft-df-src-{}", std::process::id());
    let src = h
        .disk
        .folder
        .clone()
        .unwrap()
        .parent()
        .unwrap()
        .join(&src_name);
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("ref.txt"), b"a reference file....").unwrap();
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend([0, 0, 0, 3, 0, 0, 0, 2, 8, 6, 0, 0, 0, 0, 0, 0, 0]);
    std::fs::write(src.join("pn.png"), &png).unwrap();
    let fm = |p: std::path::PathBuf| {
        let s = p.to_string_lossy().replace('\\', "/");
        if s.starts_with('/') {
            s
        } else {
            format!("/{s}")
        }
    };
    let plat = if cfg!(windows) { "win" } else { "mac" };
    let mut e = Engine::new(vec![]);
    let mut insert = |h: &mut FileHost, id: u16, path: &str| {
        let mut s = raw_step(id, T, C, &[], crate::io::REFERENCE);
        s.raw_params
            .kv
            .insert((vec![128], 130), encode_path_list(&[path]));
        let code = e.run_step(h, &s).last_error;
        let text = h.h.db.tables[0]
            .raw(0, engine::rep_key(C, 1))
            .cloned()
            .unwrap_or_default();
        (code, text)
    };
    let rel = format!("../{src_name}/ref.txt");
    let abs = fm(src.join("ref.txt"));
    let want = (0, format!("file:{rel}\rfile{plat}:{abs}"));
    assert_eq!(insert(&mut h, 131, &format!("file:{rel}")), want, "R03");
    if cfg!(windows) {
        assert_eq!(insert(&mut h, 131, &format!("filewin:{abs}")), want, "R01");
    }
    h.h.db.tables[0].records[0]
        .values
        .remove(&engine::rep_key(C, 1));
    let rel = format!("../{src_name}/pn.png");
    let abs = fm(src.join("pn.png"));
    assert_eq!(
        insert(&mut h, 56, &format!("image:{rel}")),
        (0, format!("size:3,2\rimage:{rel}\rimage{plat}:{abs}")),
        "R04"
    );
    h.h.db.tables[0].records[0]
        .values
        .remove(&engine::rep_key(C, 1));
    assert_eq!(
        insert(&mut h, 56, &format!("file:{rel}")),
        (100, String::new()),
        "R06"
    );
    let _ = std::fs::remove_dir_all(&src);
}

/// IO-01 v1.1 §2.6: the file type stored in key `86` (`TABS`, `COMS`,
/// `MRGE`) decides over the path's extension; the character set byte of
/// key `85` gives Windows (ANSI) 0, ASCII (DOS) 1 and Macintosh 2.
#[test]
fn stored_file_type_and_character_sets() {
    let mut h = host("type");
    let mut e = Engine::new(Vec::new());
    let dir = h.disk.folder.clone().unwrap();
    h.h.db.tables[0].records[0]
        .values
        .insert(NAME, "Anné".into());
    let to = [4, 3, 0xD0, 0, (T - 128) as u8];
    let export = |path: &str, code: &[u8], charset: u8| {
        let mut exp = st(36, 0x80, 0, Some(path), None, &[]);
        let mut b = vec![0, 1];
        b.extend(to);
        b.extend([2, 1, NAME as u8, 0, 1, 2, 1, 0, 2, 1, 0, 0, 1]);
        b.extend([0, 0, 0, charset, 1]);
        exp.raw_params.kv.insert((vec![], 133), b);
        let mut k86 = code.to_vec();
        k86.extend([0, 1]);
        exp.raw_params.kv.insert((vec![], 134), k86);
        exp
    };
    // COMS in a .txt file: CSV, every value quoted; Windows (ANSI).
    assert_eq!(run(&mut e, &mut h, export("file:o1.txt", b"COMS", 0)), 0);
    let o1 = std::fs::read(dir.join("o1.txt")).unwrap();
    assert!(o1.starts_with(b"\"Ann\xE9\"\r\n\"Bob\"\r\n"), "{o1:?}");
    // MRGE: the field names first, `;` between values; Macintosh: é = 8E.
    assert_eq!(run(&mut e, &mut h, export("file:o2.csv", b"MRGE", 2)), 0);
    let o2 = std::fs::read(dir.join("o2.csv")).unwrap();
    assert!(o2.starts_with(b"Name\r\n\"Ann\x8E\"\r\n"), "{o2:?}");
    // TABS in a .csv file: tab text; ASCII (DOS).
    assert_eq!(run(&mut e, &mut h, export("file:o3.csv", b"TABS", 1)), 0);
    let o3 = std::fs::read(dir.join("o3.csv")).unwrap();
    assert!(o3.starts_with(b"Ann?\r\nBob\r\n"), "{o3:?}");
    // Import: COMS from a .txt file splits at commas and drops quotes.
    std::fs::write(dir.join("in.txt"), "\"Eve\",50\r\n").unwrap();
    let mut imp = st(35, 0x80, 1, Some("file:in.txt"), None, &[]);
    let mut b = to.to_vec();
    b.extend([0, 2, 5, 0, 2, 2, 1, NAME as u8, 0, 2, 1, AGE as u8, 0]);
    imp.raw_params.kv.insert((vec![], 132), b);
    imp.raw_params
        .kv
        .insert((vec![], 134), b"COMS\x00\x01".to_vec());
    assert_eq!(run(&mut e, &mut h, imp), 0);
    assert_eq!(h.h.names(), ["Eve"]);
}

/// SCR-24 v1.0 §2.4 (I01–I04) and §2.5 (E01–E05): Insert Picture into the
/// active field, and Export Field Contents of text and of a container.
#[test]
fn scr24_insert_picture_and_export_field() {
    const C: u32 = 20;
    let mut h = host("scr24");
    let def = fmp12::schema::Field {
        name: "cz".into(),
        options: [&[1u8, 6][..], &fmstore::options::Options::PLAIN.bytes()].concat(),
        ..Default::default()
    };
    h.h.db.tables[0].fields.push(engine::Field {
        id: C,
        name: "cz".into(),
        kind: def.kind(),
        data_type: def.data_type(),
        calc: None,
        auto_calc: None,
        validation_calc: None,
        range: None,
        context: 0,
        def,
    });
    let dir = h.disk.folder.clone().unwrap();
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend([0, 0, 0, 3, 0, 0, 0, 2, 8, 6, 0, 0, 0, 0, 0, 0, 0]);
    std::fs::write(dir.join("p.png"), &png).unwrap();
    std::fs::write(dir.join("t.txt"), b"text").unwrap();
    let mut e = Engine::new(Vec::new());
    let picture = |path: &str| st(56, 0, 0, Some(path), None, &[]);
    let cz = |h: &FileHost| h.h.db.tables[0].raw(0, engine::rep_key(C, 1)).cloned();
    // I01: no active field: 3.
    h.h.win.field = None;
    assert_eq!(run(&mut e, &mut h, picture("image:p.png")), 3);
    // I02: the active field is a text field: 3, unchanged.
    h.h.win.field = Some(FieldRef {
        to: T,
        field: NAME,
        repetition: 1,
    });
    assert_eq!(run(&mut e, &mut h, picture("image:p.png")), 3);
    assert_eq!(h.h.names()[0], "Ann");
    // I03: into the container, embedded, `image:` relative to the file.
    h.h.win.field = Some(FieldRef {
        to: T,
        field: C,
        repetition: 1,
    });
    assert_eq!(run(&mut e, &mut h, picture("image:p.png")), 0);
    let v = h.h.db.value(T, 0, C);
    assert_eq!(v.to_text(), "p.png");
    let calc::Value::Container(c) = v else {
        panic!("a container")
    };
    assert_eq!(c.data, png);
    // I04: a `file:` path to a text file, a missing image: 100, kept.
    let before = cz(&h);
    assert_eq!(run(&mut e, &mut h, picture("file:t.txt")), 100);
    assert_eq!(run(&mut e, &mut h, picture("image:none.png")), 100);
    assert_eq!(cz(&h), before);
    // E05: the container's file byte for byte, no extension added.
    let to = [4, 3, 0xD0, 0, (T - 128) as u8];
    let export = |field: u32, path: &str, opt: u32| {
        let mut s = st(132, opt | 1, 0, Some(path), None, &[]);
        s.raw[6..11].copy_from_slice(&to);
        s.raw[12..15].copy_from_slice(&[2, 1, field as u8]);
        s.raw[18..20].copy_from_slice(&[0, 1]);
        s
    };
    h.h.win.field = None;
    assert_eq!(run(&mut e, &mut h, export(C, "file:z1.png", 0)), 0);
    assert_eq!(std::fs::read(dir.join("z1.png")).unwrap(), png);
    assert_eq!(run(&mut e, &mut h, export(C, "file:z1b", 0)), 0);
    assert_eq!(std::fs::read(dir.join("z1b")).unwrap(), png);
    // E01: `é€a¶b` as UTF-16LE with a BOM, ¶ as CR, no line end.
    h.h.db.tables[0].records[0]
        .values
        .insert(NAME, "é€a\rb".into());
    assert_eq!(run(&mut e, &mut h, export(NAME, "file:e1.txt", 0)), 0);
    let e1 = [
        0xFF, 0xFE, 0xE9, 0x00, 0xAC, 0x20, 0x61, 0x00, 0x0D, 0x00, 0x62, 0x00,
    ];
    assert_eq!(std::fs::read(dir.join("e1.txt")).unwrap(), e1);
    // E02: a missing folder without « create folders »: 800, nothing.
    assert_eq!(run(&mut e, &mut h, export(NAME, "file:sub/e2.txt", 0)), 800);
    assert!(!dir.join("sub").exists());
    // E03: with it, the folder is made.
    assert_eq!(
        run(&mut e, &mut h, export(NAME, "file:sub/e3.txt", 0x200)),
        0
    );
    assert_eq!(std::fs::read(dir.join("sub/e3.txt")).unwrap(), e1);
    // E04: an empty field: the byte order mark only.
    h.h.db.tables[0].records[0].values.remove(&NAME);
    assert_eq!(run(&mut e, &mut h, export(NAME, "file:e6.txt", 0)), 0);
    assert_eq!(std::fs::read(dir.join("e6.txt")).unwrap(), [0xFF, 0xFE]);
}

/// SCR-24 v1.0 §2.2, §2.3, §2.5, §2.6 and SCR-25 v1.0 §2.2, §2.3, §2.5,
/// §2.6: Execute URL and Validate Scripts 4 (X01, X02); Close Popover 0
/// (X03); Install Plug-In File 1551 (P01); Save Records as JSONL with no
/// table 10 and no file (J01); Perform JavaScript without a web viewer
/// 116 (J01); Flush Web Viewer Cookies 0 (J02); Set Dictionary and
/// Execute SQL with no options 5 (S01, Q01).
#[test]
fn scr24_scr25_step_errors() {
    let mut h = host("scr25");
    let mut e = Engine::new(Vec::new());
    let dir = h.disk.folder.clone().unwrap();
    assert_eq!(run(&mut e, &mut h, Step::new(224)), 4);
    assert_eq!(run(&mut e, &mut h, Step::new(239)), 4);
    assert_eq!(run(&mut e, &mut h, st(239, 0, 0, None, None, &[])), 4);
    h.ui.clear();
    assert_eq!(run(&mut e, &mut h, Step::new(169)), 0);
    assert!(matches!(h.ui.as_slice(), [UiRequest::ClosePopover]));
    assert_eq!(run(&mut e, &mut h, Step::new(157)), 1551);
    let jsonl = st(
        225,
        0x5000,
        0,
        Some("file:j3.jsonl"),
        None,
        &["", "", "\"sys\""],
    );
    assert_eq!(run(&mut e, &mut h, jsonl), 10);
    assert!(!dir.join("j3.jsonl").exists());
    let js = st(175, 0, 0, None, None, &["\"wv\"", "\"f\""]);
    assert_eq!(run(&mut e, &mut h, js), 116);
    assert_eq!(run(&mut e, &mut h, Step::new(237)), 0);
    assert_eq!(run(&mut e, &mut h, Step::new(209)), 5);
    let mut uk = Step::new(209);
    uk.arg = 0x000D;
    assert_eq!(run(&mut e, &mut h, uk), 0);
    assert_eq!(run(&mut e, &mut h, st(117, 0x80, 0, None, None, &[])), 5);
}

/// SCR-24 v1.0 §2.8 (R01): Recover File without dialog writes
/// `rv Récupéré.fmp12` and `Recuperer.log` next to the source; with its
/// dialog it is refused as before.
#[test]
fn scr24_recover_file_without_dialog() {
    let mut h = host("recover");
    let mut e = Engine::new(Vec::new());
    let dir = h.disk.folder.clone().unwrap();
    let blank = include_bytes!("../../../fmp12/assets/blank.fmp12");
    std::fs::write(dir.join("rv.fmp12"), blank).unwrap();
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(95, 0x80, 0, Some("file:rv.fmp12"), None, &[])
        ),
        0
    );
    let out = std::fs::read(dir.join("rv Récupéré.fmp12")).unwrap();
    assert!(fmp12::File::from_bytes(out).is_ok());
    let log = std::fs::read_to_string(dir.join("Recuperer.log")).unwrap();
    assert!(log.starts_with('\u{FEFF}'), "{log}");
    assert!(log.contains("rv.fmp12"), "{log}");
    assert_eq!(std::fs::read(dir.join("rv.fmp12")).unwrap(), blank);
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(95, 0, 0, Some("file:rv.fmp12"), None, &[])
        ),
        3
    );
}

/// SCR-24 v1.0 §2.7, APP-15 §2.3.2: Save Records as Snapshot Link writes
/// the `.fmpsl` file of the found set (`01`) or the current record (`02`).
#[test]
fn scr24_save_records_as_snapshot_link() {
    let mut h = host("fmpsl");
    let mut e = Engine::new(Vec::new());
    let dir = h.disk.folder.clone().unwrap();
    h.h.win.host.file_path = "file:/C:/x/People.fmp12".into();
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(152, 0x200, 1, Some("file:s1.fmpsl"), None, &[])
        ),
        0
    );
    let x = std::fs::read_to_string(dir.join("s1.fmpsl")).unwrap();
    assert!(x.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<FPSL><UIState><UniversalPathList>filewin:/C:/x/People.fmp12"), "{x}");
    assert!(
        x.contains(&format!(
            "<Rows type=\"nativeIDList\" rowCount=\"4\" baseTableId=\"{T}\"><![CDATA[1-4]]></Rows>"
        )),
        "{x}"
    );
    assert!(
        x.ends_with("<Mode value=\"browseMode\"></Mode></UIState></FPSL>"),
        "{x}"
    );
    h.h.win.current = 2;
    assert_eq!(
        run(
            &mut e,
            &mut h,
            st(152, 0, 2, Some("file:s2.fmpsl"), None, &[])
        ),
        0
    );
    let x = std::fs::read_to_string(dir.join("s2.fmpsl")).unwrap();
    assert!(x.contains("rowCount=\"1\""), "{x}");
    assert!(x.contains("<![CDATA[3]]>"), "{x}");
}
