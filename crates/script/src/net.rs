//! Insert from URL, Execute FileMaker Data API, Save Records as JSONL and
//! Save a Copy as XML, as Claris documents them. Native builds only: the
//! web build has no sockets and returns FileMaker's "not supported" (3)
//! for all four, as before.
//!
//! Where FileMaker keeps their options was read from steps FileMaker 26
//! wrote (pasted, then read back in its XML export and the file; FORMAT.md
//! §8): Insert from URL's URL at parameter 0 and cURL options at 1, its
//! target like Insert Text's (`[160]` key 1 or the inline field), option
//! bits `0x1000` select, `0x80` no dialog, `0x100` do not encode the URL,
//! `0x1000_0000` verify SSL certificates; Execute FileMaker Data API the
//! request at 0, `0x1000` select, the same targets; Save Records as JSONL
//! `0x1000` format for fine-tuning (prompts at 2 system, 3 user, 4
//! assistant), `0x1` with a completion field (inline), `0x200` create
//! folders; Save a Copy as XML `0x100` details for analysis tools, `0x200`
//! each object's binary data, `0x8000` options as JSON (parameter 1;
//! parameter 0 is the window). Output files: `[128]` key 130.

use super::*;

pub const SAVE_AS_XML: u16 = 3;
pub const INSERT_FROM_URL: u16 = 160;
pub const DATA_API: u16 = 203;
pub const SAVE_AS_JSONL: u16 = 225;

/// Whether `id` is one of the steps run here.
pub fn handles(id: u16) -> bool {
    matches!(id, SAVE_AS_XML | INSERT_FROM_URL | DATA_API | SAVE_AS_JSONL)
}

/// Insert from URL's request running in the background: its URL and
/// thread ([`Host::background_requests`]).
#[derive(Default)]
pub(crate) struct Fetch(
    #[cfg(not(target_arch = "wasm32"))] Option<(String, std::thread::JoinHandle<curl::Outcome>)>,
);

impl Engine {
    /// Whether Insert from URL's background request has its answer (or
    /// none runs): the run can go on ([`UiRequest::Fetch`]).
    pub fn fetch_done(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.fetch.0.as_ref().is_none_or(|(_, h)| h.is_finished())
        }
        #[cfg(target_arch = "wasm32")]
        {
            let Fetch() = self.fetch;
            true
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl Engine {
    pub(crate) fn exec_net(
        &mut self,
        _host: &mut dyn Host,
        _frame: &mut Frame,
        _s: &Step,
    ) -> Result<Flow, u32> {
        Err(error::UNAVAILABLE)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod curl;
#[cfg(not(target_arch = "wasm32"))]
pub mod dataapi;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use crate::datafiles::{target, variable, write_result};

    /// Option bits (record bytes 24–27).
    const SELECT: u32 = 0x1000;
    const FINE_TUNING: u32 = 0x1000;
    /// Save Records as JSONL: the inline field is the completion field.
    const COMPLETION: u32 = 0x1;
    const CREATE_FOLDERS: u32 = 0x200;
    /// Save Records as JSONL: a table ([128] key 17).
    const TABLE: u32 = 0x100;
    /// « Requested data is missing ».
    const DATA_MISSING: u32 = 10;
    /// Save a Copy as XML: details for analysis tools, binary data.
    const DETAILS: u32 = 0x100;
    const BINARY: u32 = 0x200;

    impl Engine {
        pub(crate) fn exec_net(
            &mut self,
            host: &mut dyn Host,
            frame: &mut Frame,
            s: &Step,
        ) -> Result<Flow, u32> {
            match s.id {
                INSERT_FROM_URL => self.insert_from_url(host, frame, s),
                DATA_API => {
                    let req = match s.raw_params.calc(0) {
                        Some(c) => self.eval(host, frame, &c)?.to_text(),
                        None => String::new(),
                    };
                    let file = host.window().host.file_name.clone();
                    let (code, out, msg) = dataapi::execute(self, host, &file, &req);
                    self.deliver(host, frame, s, Value::text(out), s.options & SELECT != 0)?;
                    if code != 0 {
                        self.step_detail = msg;
                        return Err(code);
                    }
                    Ok(Flow::Next)
                }
                SAVE_AS_JSONL if !host.db().can_export() => Err(engine::PRIVILEGES),
                // IO-07 §2: files open with full access only.
                SAVE_AS_XML if !host.db().full_access() => Err(engine::PRIVILEGES),
                SAVE_AS_JSONL => {
                    let data = self.jsonl(host, frame, s)?;
                    self.save(host, s, "Records.jsonl", &data)
                }
                _ => {
                    let w = host.window().host.file_name.clone();
                    let bytes = host.file_bytes().ok_or(error::UNAVAILABLE)?;
                    let invalid = u32::from(fmstore::runtime::COMMAND_INVALID);
                    let mut file = fmp12::File::from_bytes(bytes).map_err(|_| invalid)?;
                    file.set_external_tables(host.db().external_schema());
                    let w = if w.is_empty() { "Untitled" } else { &w };
                    let xml = crate::xmlcopy::save_as_xml(
                        &file,
                        &format!("{w}.fmp12"),
                        s.options & DETAILS != 0,
                        s.options & BINARY != 0,
                    )
                    .map_err(|_| invalid)?;
                    self.save(host, s, &format!("{w}.xml"), xml.as_bytes())
                }
            }
        }

        /// Writes `data` to the step's output file, or asks where
        /// (`Host::save_file`; cancelled: 1).
        fn save(
            &mut self,
            host: &mut dyn Host,
            s: &Step,
            name: &str,
            data: &[u8],
        ) -> Result<Flow, u32> {
            match crate::stored_path(&s.raw_params) {
                Some(path) => {
                    let folders = s.id == SAVE_AS_JSONL && s.options & CREATE_FOLDERS != 0;
                    write_result(host.file_write(&path, data, folders), &path)
                }
                None if host.save_file(name, data) => Ok(Flow::Next),
                None => Err(error::USER_CANCELED),
            }
        }

        /// Puts a result in the step's target: a variable (appended to
        /// unless `select` or container data), the inline field or the
        /// active one (inserted, or replacing with `select`).
        fn deliver(
            &mut self,
            host: &mut dyn Host,
            frame: &mut Frame,
            s: &Step,
            v: Value,
            select: bool,
        ) -> Result<(), u32> {
            let t = match target(s) {
                Target::None => host.window().field.map_or(Target::None, Target::Field),
                t => t,
            };
            match t {
                Target::Variable(name) => {
                    let old = variable(&self.session.globals, frame, &name);
                    let v = match (&v, &old) {
                        (Value::Container(_), _) | (_, Value::Container(_)) => v,
                        _ if select => v,
                        _ => Value::text(format!("{}{}", old.to_text(), v.to_text())),
                    };
                    self.put_var(frame, &name, 1, v);
                    Ok(())
                }
                Target::Field(f) => match v {
                    Value::Container(_) => self.set_field(host, f, v),
                    v => self.insert(host, f, &v.to_text(), select),
                },
                Target::None => Err(error::FIELD_MISSING),
            }
        }

        /// NET-03: the request, the storage rules and the codes are
        /// `fmstore::urlfetch`'s; the exchange is [`curl`]'s.
        fn insert_from_url(
            &mut self,
            host: &mut dyn Host,
            frame: &mut Frame,
            s: &Step,
        ) -> Result<Flow, u32> {
            use fmstore::urlfetch::{self as uf, Source, Stored};
            // SCR-13 v1.3 §2.4: a named field the layout does not show is
            // 102 and nothing written, checked before any request (v1.4
            // V15: none is made).
            if let Target::Field(f) = target(s)
                && crate::off_layout(host, f)
            {
                return Err(error::FIELD_MISSING);
            }
            let p = &s.raw_params;
            let url = match p.calc(0) {
                Some(c) => self.eval(host, frame, &c)?.to_text().trim().to_string(),
                None => String::new(),
            };
            let opts = match p.calc(1) {
                Some(c) => self.eval(host, frame, &c)?.to_text(),
                None => String::new(),
            };
            let (o, x) = curl::parse(&opts);
            // `$var` values of the options (`--data @$var`, `-T $var`…).
            let globals = &self.session.globals;
            let read = |name: &str| match variable(globals, frame, name) {
                Value::Container(c) => c.data,
                v => v.to_text().into_bytes(),
            };
            let dont_encode = s.options & uf::DONT_ENCODE_URL != 0;
            let (resp, code, keep) = match uf::request(&url, dont_encode, &o, &read)? {
                Source::File(path) => {
                    let body = std::fs::read(&path).map_err(|_| curl::CONNECTION_FAILED)?;
                    let (code, keep) = uf::status_error(200, &Default::default(), body.is_empty());
                    let r = remote::http::Response {
                        body,
                        ..Default::default()
                    };
                    (r, u32::from(code), keep)
                }
                Source::Http(r) => {
                    let verify = s.options & uf::VERIFY_SSL != 0;
                    let req = curl::request(r, &o, &x, verify, &read);
                    // ponytail: the step runs twice in the background case
                    // (to start the request, then to take its response),
                    // so its calculations are evaluated twice; keep the
                    // request in the pending state if one ever has side
                    // effects that matter.
                    let outcome = match self.fetch.0.take() {
                        Some((u, h)) if u == req.url => {
                            h.join().unwrap_or_else(|_| curl::Outcome {
                                response: None,
                                store: false,
                                code: curl::CONNECTION_FAILED,
                                detail: String::new(),
                            })
                        }
                        _ if host.background_requests() => {
                            let (r, opts) = (req.clone(), o.clone());
                            let h = std::thread::spawn(move || curl::exchange(&r, &opts));
                            self.fetch.0 = Some((req.url.clone(), h));
                            return Ok(Flow::Suspend(
                                Suspend::Ui(UiRequest::Fetch { url: req.url }),
                                Pending::Ui(UiPending::Rerun),
                            ));
                        }
                        _ => curl::exchange(&req, &o),
                    };
                    if let Some(v) = &o.dump_header {
                        let text = outcome.response.as_ref().map(|r| r.header_text());
                        let val = Value::text(uf::dumped_headers(&text.unwrap_or_default()));
                        self.put_var(frame, v, 1, val);
                    }
                    self.step_detail = outcome.detail;
                    let Some(resp) = outcome.response else {
                        return Err(outcome.code);
                    };
                    (resp, outcome.code, outcome.store)
                }
            };
            // §2.5: nothing stored after `--fail`, a redirect, an empty
            // body; 401 and `--show-error` store the body with their code.
            if !keep {
                return Err(code);
            }
            let container = x.container
                || match target(s) {
                    Target::Field(f) => host
                        .db()
                        .table_of(f.to)
                        .and_then(|t| t.field(f.field))
                        .is_some_and(|x| x.data_type == fmp12::schema::DataType::Container),
                    _ => false,
                };
            let v = if o.head {
                // §2.3: `-I`'s headers keep their CR LF.
                Value::text(resp.header_text())
            } else {
                let (ct, cd) = (
                    resp.header("Content-Type"),
                    resp.header("Content-Disposition"),
                );
                match uf::store(&url, ct, cd, &resp.body, container) {
                    Ok(Stored::Text(t)) => Value::text(t),
                    Ok(Stored::File { name, data }) => Value::Container(calc::value::Container {
                        name: x.output.unwrap_or(name),
                        data,
                        ..Default::default()
                    }),
                    Err(c) => return Err(c.into()),
                }
            };
            self.deliver(host, frame, s, v, s.options & uf::SELECT_ALL != 0)?;
            match code {
                0 => Ok(Flow::Next),
                c => Err(c),
            }
        }

        /// Save Records as JSONL: one line per record of the table's found
        /// set (the window's, or the current record's related records).
        fn jsonl(
            &mut self,
            host: &mut dyn Host,
            frame: &mut Frame,
            s: &Step,
        ) -> Result<Vec<u8>, u32> {
            use serde_json::json;
            let (table, layout_to, _) = Self::context(host);
            let completion = s.inline_field().filter(|_| s.options & COMPLETION != 0);
            // The Table option (`0x100`): its occurrence at [128] key 17.
            let table_to = (s.options & TABLE != 0)
                .then(|| s.raw_params.get(&[128], 17))
                .flatten()
                .and_then(|b| fmp12::graph::to_ref(&b));
            // SCR-24 §2.6 (J01): nothing to save from (no table, no
            // completion field, no user prompt, as every pasted form): 10,
            // no file.
            if table_to.is_none() && completion.is_none() && s.raw_params.calc(3).is_none() {
                return Err(DATA_MISSING);
            }
            let to = table_to.unwrap_or(completion.map_or(layout_to, |f| f.to));
            let tid = host.db().table_of(to).ok_or(error::FIELD_MISSING)?.id;
            let w = host.window().clone();
            let records: Vec<usize> = if tid == table {
                w.found.to_vec()
            } else {
                match w.record() {
                    Some(r) => host.db().related(layout_to, r, to),
                    None => Vec::new(),
                }
            };
            let mut out = Vec::new();
            let fine = s.options & FINE_TUNING != 0;
            if !fine && completion.is_none() {
                return Err(error::FIELD_MISSING);
            }
            for &r in &records {
                let mut messages = Vec::new();
                if fine {
                    // ponytail: the prompts are evaluated on each record
                    // only for the layout's table; related records see the
                    // current one.
                    if tid == table
                        && let Some(pos) = w.found.iter().position(|&x| x == r)
                    {
                        host.window().current = pos;
                    }
                    let mut text = |e: &mut Self, h: &mut dyn Host, p: u32| -> Result<_, u32> {
                        Ok(match s.raw_params.calc(p) {
                            Some(c) => Some(e.eval(h, frame, &c)?.to_text()),
                            None => None,
                        })
                    };
                    let system = text(self, host, 2)?;
                    let user = text(self, host, 3)?.unwrap_or_default();
                    let assistant = text(self, host, 4)?.unwrap_or_default();
                    if let Some(sys) = system.filter(|x| !x.is_empty()) {
                        messages.push(json!({"content": sys, "role": "system"}));
                    }
                    messages.push(json!({"content": user, "role": "user"}));
                    messages.push(json!({"content": assistant, "role": "assistant"}));
                } else {
                    let db = host.db();
                    let Some(t) = db.table(tid) else { break };
                    let c = completion.map(|f| f.field);
                    let shown = |f| {
                        db.shown_value(tid, r, f, 1, None)
                            .map_or(String::new(), |v| v.to_text())
                    };
                    let answer = c.map(shown).unwrap_or_default();
                    if answer.is_empty() {
                        continue;
                    }
                    let user: Vec<String> = t
                        .fields
                        .iter()
                        .filter(|f| {
                            Some(f.id) != c && f.data_type != fmp12::schema::DataType::Container
                        })
                        .map(|f| format!("{}={}", f.name, shown(f.id)))
                        .collect();
                    // ponytail: FileMaker's predefined system prompt is
                    // not documented; no system message is written.
                    messages.push(json!({"content": user.join(", "), "role": "user"}));
                    messages.push(json!({"content": answer, "role": "assistant"}));
                }
                out.extend(json!({ "messages": messages }).to_string().into_bytes());
                out.push(b'\n');
            }
            if fine && tid == table {
                host.window().current = w.current;
            }
            Ok(out)
        }
    }
}
