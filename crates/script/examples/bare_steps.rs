//! Adds a script "BC Steps" to a copy of a file, for FileMaker's XML export
//! (`tools/oracle/fms_check.sh out.fmp12 Admin "" out.xml`) or to run it in
//! FileMaker Pro. Used to decode step parameters by writing candidates.
//! `cargo run -p script --example bare_steps -- <in.fmp12> <out.fmp12> <spec>`
//! `spec` is a list of ids (`188,189`: new steps with no parameters) or a
//! file of lines:
//!   `step <id> [opt=<hex>] [arg=<n>] [inline=<hex, bytes 6–19>]`
//!   `calc <p> <calculation>` → `[128 + p].[5]`
//!   `text <p> <text>` → `[128 + p]` key 1
//!   `kv <path.dotted> <key> <hex>` → a raw key of the step's tree
//!   `field <TO::Field>`, `layout <name>`, `table <name>`, `ref <script>` →
//!   the object in the record (a script is one of the file or an earlier one)
//!   `sortby <TO::Field>` → a Sort Records step with this order
//!   `findfor <id> <TO::Field> <criterion>` → a find step (28, 22, 126, 127)
//!   with this stored request
//!   `with <hex>` → more option bits
//!   `script <name>` → the next lines go to a new script
//! applying to the step above, and
//!   `autorun` → FileMaker runs the first script when it opens the file
//!   (OnFirstWindowOpen: experiments with no keyboard or mouse).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use fmp12::calc::{FileNames, compile};
use fmp12::scripts::{Calc, FieldRef, LayoutDest, Script, SortOrder, Step, StepParams, scripts};
use fmp12::scripts_save::save_scripts;

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// The record's object slots (bytes 6–19) as the typed `params` write them.
fn slots(id: u16, params: StepParams) -> Vec<u8> {
    let mut s = Step::new(id);
    s.params = params;
    s.rewrite();
    s.raw[6..20].to_vec()
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let file = fmp12::File::open(&a[0]).unwrap();
    let names = FileNames::load(&file).unwrap();
    let mut list = scripts(&file).unwrap();
    let id = list.iter().map(|s| s.id).max().unwrap_or(0) + 1;
    let tables = fmp12::schema::tables(&file).unwrap();
    let layouts = fmp12::layouts::layouts(&file).unwrap();
    let field = |n: &str| {
        let (to, f) = n.split_once("::").unwrap();
        let o = names.occurrences.iter().find(|o| o.name == to).unwrap();
        let t = tables.iter().find(|t| t.id == o.base_table).unwrap();
        FieldRef {
            to: o.id,
            field: *t.fields.iter().find(|(_, x)| x.name == f).unwrap().0,
            repetition: 1,
        }
    };
    let mut autorun = false;
    // (name, steps) of each script added; `script <name>` starts the next
    // one (ids follow each other: a step can call the next one).
    let mut parts: Vec<(String, Vec<Step>)> = vec![("BC Steps".into(), Vec::new())];
    match std::fs::read_to_string(&a[2]) {
        Err(_) => {
            parts[0].1 = a[2]
                .split(',')
                .map(|i| Step::new(i.trim().parse().unwrap()))
                .collect()
        }
        Ok(spec) => {
            for line in spec.lines().map(str::trim) {
                let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
                let script_id = |n: &str| {
                    let old = list.iter().find(|s| s.name == n).map(|s| s.id);
                    let new = || parts.iter().position(|p| p.0 == n).map(|i| id + i as u32);
                    old.or_else(new).unwrap()
                };
                let inline = match cmd {
                    "field" => Some(slots(
                        76,
                        StepParams::SetField {
                            field: Some(field(rest)),
                            value: None,
                            repetition: None,
                        },
                    )),
                    "layout" => Some(slots(
                        6,
                        StepParams::GoToLayout {
                            dest: LayoutDest::Layout(
                                layouts.iter().find(|l| l.name == rest).unwrap().id,
                            ),
                            animation: 0,
                        },
                    )),
                    "ref" => Some(slots(
                        1,
                        StepParams::PerformScript {
                            script: Some(script_id(rest)),
                            parameter: None,
                        },
                    )),
                    // The slot of an object id, as a script's.
                    "table" => Some(slots(
                        1,
                        StepParams::PerformScript {
                            script: Some(tables.iter().find(|t| t.name == rest).unwrap().id),
                            parameter: None,
                        },
                    )),
                    _ => None,
                };
                let steps = &mut parts.last_mut().unwrap().1;
                if let Some(b) = inline {
                    steps.last_mut().unwrap().raw[6..20].copy_from_slice(&b);
                }
                match cmd {
                    "autorun" => autorun = true,
                    "sortby" => {
                        let mut s = Step::new(39);
                        s.params = StepParams::Sort {
                            dialog: false,
                            restore: true,
                            keys: vec![(field(rest), SortOrder::Ascending)],
                        };
                        s.rewrite();
                        steps.push(s);
                    }
                    "findfor" => {
                        let w: Vec<&str> = rest.splitn(3, ' ').collect();
                        let requests = vec![fmp12::scripts::FindRequest {
                            omit: false,
                            criteria: vec![(field(w[1]), w[2].into())],
                        }];
                        let mut s = Step::new(28);
                        s.params = StepParams::Find {
                            pause: false,
                            restore: true,
                            requests,
                        };
                        s.rewrite();
                        s.id = w[0].parse().unwrap();
                        if s.id != 28 && s.id != 22 {
                            s.params = StepParams::Other;
                        }
                        steps.push(s);
                    }
                    "with" => {
                        steps.last_mut().unwrap().options |= u32::from_str_radix(rest, 16).unwrap()
                    }
                    "script" => parts.push((rest.into(), Vec::new())),
                    "step" => {
                        let mut w = rest.split_whitespace();
                        let mut s = Step::new(w.next().unwrap().parse().unwrap());
                        s.raw = vec![0; 28];
                        // Raw parameters only: typed ones would overwrite them.
                        s.params = fmp12::scripts::StepParams::Other;
                        for kv in w {
                            let (k, v) = kv.split_once('=').unwrap();
                            match k {
                                "opt" => s.options = u32::from_str_radix(v, 16).unwrap(),
                                "arg" => s.arg = v.parse().unwrap(),
                                "inline" => {
                                    let b = hex(v);
                                    s.raw[6..6 + b.len()].copy_from_slice(&b);
                                }
                                _ => panic!("{k}"),
                            }
                        }
                        steps.push(s);
                    }
                    "calc" => {
                        let (p, src) = rest.split_once(' ').unwrap();
                        let c = Calc(compile(src, 0, &names).unwrap().tokens);
                        let s = steps.last_mut().unwrap();
                        s.raw_params.set_calc(p.parse().unwrap(), Some(&c));
                    }
                    "text" => {
                        let (p, t) = rest.split_once(' ').unwrap();
                        let s = steps.last_mut().unwrap();
                        s.raw_params.set_text(p.parse().unwrap(), Some(t));
                    }
                    "path" => {
                        // `path <p> <kind> <path>`: a path list in key 130.
                        let w: Vec<&str> = rest.splitn(3, ' ').collect();
                        let kind = w.get(1).copied().unwrap_or("");
                        let path = w.get(2).copied().unwrap_or("");
                        let full = if kind.is_empty() {
                            path.to_string()
                        } else {
                            format!("{kind}:{path}")
                        };
                        let b = script::files::encode_path_list(&[&full]);
                        let p: u32 = w[0].parse().unwrap();
                        steps.last_mut().unwrap().raw_params.put(&[128 + p], 130, b);
                    }
                    "kv" => {
                        let w: Vec<&str> = rest.split_whitespace().collect();
                        let path: Vec<u32> = w[0]
                            .split('.')
                            .filter(|x| !x.is_empty())
                            .map(|x| x.parse().unwrap())
                            .collect();
                        let s = steps.last_mut().unwrap();
                        s.raw_params.put(&path, w[1].parse().unwrap(), hex(w[2]));
                    }
                    _ => {}
                }
            }
        }
    }
    for (i, (name, mut steps)) in parts.into_iter().enumerate() {
        fmp12::scripts_save::block_links(&mut steps);
        list.push(Script {
            id: id + i as u32,
            name,
            options: 0,
            steps,
        });
    }
    let mut out = save_scripts(&file, &list).unwrap();
    if autorun {
        let mut o = fmstore::file_options::read_file_options(&out)
            .unwrap()
            .unwrap_or_default();
        o.on_first_window_open = Some(id);
        fmstore::file_options::write_file_options(&mut out, &o, Default::default()).unwrap();
    }
    std::fs::write(&a[1], out).unwrap();
}
