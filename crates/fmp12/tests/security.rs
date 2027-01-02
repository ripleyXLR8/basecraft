//! Accounts and privileges (`[23]`): digests, passwords, writing.
//! Template checks are skipped when FileMaker's starter files are not
//! installed (override the directory with FMP12_TEMPLATES).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use fmp12::security::{self, Account, Security};

fn blank() -> fmp12::File {
    fmp12::File::from_bytes(include_bytes!("../assets/blank.fmp12").to_vec()).unwrap()
}

fn template_files() -> Vec<PathBuf> {
    let dir = std::env::var_os("FMP12_TEMPLATES")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\Program Files\FileMaker\FileMaker Pro\DynamicTemplates".into());
    let mut out = Vec::new();
    for t in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        for f in std::fs::read_dir(t.path()).into_iter().flatten().flatten() {
            if f.path().extension().is_some_and(|e| e == "fmp12") {
                out.push(f.path());
            }
        }
    }
    out.sort();
    out
}

#[test]
fn blank_decodes() {
    let s = Security::load(&blank()).unwrap();
    let names: Vec<_> = s.accounts.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["[Guest]", "Admin"]);
    let guest = &s.accounts[0];
    assert!(!guest.active && guest.privilege_set == 3);
    let admin = &s.accounts[1];
    assert!(admin.active && !admin.must_change && admin.privilege_set == 1);
    assert!(admin.check_password("") && !admin.check_password("x"));
    let sets: Vec<_> = s.sets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        sets,
        [
            "[Accès intégral]",
            "[Saisie de données uniquement]",
            "[Accès en lecture seule]"
        ]
    );
    let de = &s.sets[1];
    assert!(de.allows(security::flag::PRINT) && de.allows(security::flag::EXPORT));
    assert!(!de.allows(security::flag::MANAGE_DATABASE));
    assert_eq!(de.layout(5), security::VIEW_ONLY);
    assert_eq!(de.layout_records(5), security::MODIFIABLE);
    assert_eq!(de.script(9), security::EXECUTABLE);
    let ro = &s.sets[2];
    assert_eq!(ro.table(130).edit, security::Level::No);
    assert_eq!(ro.table(130).view, security::Level::Yes);
    let kw: Vec<_> = s.extended.iter().map(|e| e.keyword.as_str()).collect();
    assert!(
        kw.contains(&"fmapp") && kw.contains(&"fmwebdirect"),
        "{kw:?}"
    );
    assert_eq!(s.auto_login, Some(("Admin".into(), String::new())));
    assert!(!s.needs_login());
    assert!(Security::check(&blank()).unwrap().is_empty());
}

#[test]
fn template_digests_recompute() {
    let mut n = 0;
    for f in template_files() {
        let file = fmp12::File::open(&f).unwrap();
        let bad = Security::check(&file).unwrap();
        assert!(bad.is_empty(), "{}: {bad:?}", f.display());
        let s = Security::load(&file).unwrap();
        let admin = s.account_named("Admin").unwrap();
        assert!(admin.check_password(""), "{}", f.display());
        n += 1;
    }
    eprintln!("{n} templates: every account, set and extended privilege digest matches");
}

#[test]
fn login_rules() {
    let s = Security::load(&blank()).unwrap();
    assert!(s.login("admin", "").is_ok(), "names ignore case");
    assert_eq!(s.login("Admin", "nope"), Err(security::LoginError::Invalid));
    assert_eq!(s.login("Nobody", ""), Err(security::LoginError::Invalid));
    assert_eq!(s.login_guest(), Err(security::LoginError::Inactive));
    let sess = s.login("Admin", "").unwrap();
    assert_eq!(sess.account_name(), "Admin");
    assert!(sess.full_access());
}

#[test]
fn accounts_round_trip() {
    let file = blank();
    let s = Security::load(&file).unwrap();
    let admin = s.login("Admin", "").unwrap();
    let mut new = s.clone();
    let alice = new.add_account(Account::new("Alice", "test123", 2));
    let mut bob = Account::new("Bob", "test123", 3);
    bob.must_change = true;
    new.add_account(bob);
    let a = new.accounts.iter_mut().find(|a| a.name == "Admin").unwrap();
    a.set_password("adm1n");
    let ro = new.sets[2].clone();
    let mut custom = ro.clone();
    custom.name = "Viewers".into();
    custom.set_flag(security::flag::EXPORT, false);
    let vid = new.add_set(custom);
    new.extended[0].sets.insert(vid);
    let out = security::save(&file, &admin, &new).unwrap();
    let f2 = fmp12::File::from_bytes(out).unwrap();
    assert!(Security::check(&f2).unwrap().is_empty());
    let s2 = Security::load(&f2).unwrap();
    assert_eq!(s2.account(alice).unwrap().name, "Alice");
    assert!(s2.login("alice", "test123").is_ok());
    assert_eq!(
        s2.login("bob", "test123"),
        Err(security::LoginError::MustChange)
    );
    assert!(s2.login("Admin", "").is_err() && s2.login("Admin", "adm1n").is_ok());
    // "Log in using" Admin no longer logs in: the file asks.
    assert!(s2.needs_login());
    let v = s2.set(vid).unwrap();
    assert_eq!(v.name, "Viewers");
    assert!(!v.allows(security::flag::EXPORT));
    assert!(s2.extended.iter().any(|e| e.sets.contains(&vid)));
    // Untouched content keeps its bytes.
    assert_eq!(
        fmp12::schema::tables(&f2).unwrap(),
        fmp12::schema::tables(&file).unwrap()
    );

    // Delete again, as the new admin.
    let admin2 = s2.login("Admin", "adm1n").unwrap();
    let mut back = s2.clone();
    back.accounts.retain(|a| a.id != alice);
    back.sets.retain(|s| s.id != vid);
    let f3 = fmp12::File::from_bytes(security::save(&f2, &admin2, &back).unwrap()).unwrap();
    assert!(Security::check(&f3).unwrap().is_empty());
    let s3 = Security::load(&f3).unwrap();
    assert!(s3.account(alice).is_none() && s3.set(vid).is_none());
    assert!(s3.extended.iter().all(|e| !e.sets.contains(&vid)));
}

#[test]
fn only_full_access_writes() {
    let file = blank();
    let s = Security::load(&file).unwrap();
    let admin = s.login("Admin", "").unwrap();
    let mut new = s.clone();
    new.add_account(Account::new("clerk", "test123", 2));
    let f2 = fmp12::File::from_bytes(security::save(&file, &admin, &new).unwrap()).unwrap();
    let s2 = Security::load(&f2).unwrap();
    let clerk = s2.login("clerk", "test123").unwrap();
    // Without full access (or "manage accounts"): no new account, no
    // change to a set, no other account's password.
    let mut more = s2.clone();
    more.add_account(Account::new("x", "test123", 3));
    let mut set = s2.clone();
    set.sets[2].set_flag(security::flag::PRINT, false);
    let mut other = s2.clone();
    for a in other.accounts.iter_mut().filter(|a| a.name == "Admin") {
        a.set_password("test123");
    }
    for bad in [more, set, other] {
        assert!(matches!(
            security::save(&f2, &clerk, &bad),
            Err(security::SaveError::NotFullAccess)
        ));
    }
    // Its own password (Change Password): allowed.
    let mut own = s2.clone();
    own.change_password("clerk", "test123", "test456").unwrap();
    let f3 = fmp12::File::from_bytes(security::save(&f2, &clerk, &own).unwrap()).unwrap();
    assert!(Security::check(&f3).unwrap().is_empty());
    assert!(
        Security::load(&f3)
            .unwrap()
            .login("clerk", "test456")
            .is_ok()
    );
    // The last full access account cannot go.
    let mut bad = s2.clone();
    bad.accounts.retain(|a| a.name != "Admin");
    assert!(security::save(&f2, &admin_of(&s2), &bad).is_err());
}

fn admin_of(s: &Security) -> security::Session {
    s.login("Admin", "").unwrap()
}

/// Extended privileges as FileMaker lays them out (`fmreauthenticate10` in
/// every template; `fmrest` read back by FMDeveloperTool's Save as XML):
/// key 02 `01 01` switches the `[5]` set list on, and its second byte
/// enters the digest. Without key 02 FileMaker ignores the list.
#[test]
fn extended_privilege_bytes() {
    let file = blank();
    let s = Security::load(&file).unwrap();
    let admin = s.login("Admin", "").unwrap();
    let mut new = s.clone();
    let mut api = new.sets[2].clone();
    api.name = "API Access".into();
    let vid = new.add_set(api);
    let rest = new
        .extended
        .iter_mut()
        .find(|e| e.keyword == "fmrest")
        .unwrap();
    rest.sets.insert(vid);
    let rid = rest.id;
    let f2 = fmp12::File::from_bytes(security::save(&file, &admin, &new).unwrap()).unwrap();
    assert!(Security::check(&f2).unwrap().is_empty());

    let base: Vec<Vec<u8>> = vec![vec![23], vec![3], vec![5], vec![rid as u8]];
    let es = fmp12::write::entries(&f2).unwrap();
    let at = |p: &[Vec<u8>]| -> Vec<Vec<u8>> {
        es.iter()
            .filter(|e| e.path == p)
            .map(|e| e.item.clone())
            .collect()
    };
    // The copy has its original's digest: one index node holds both ids
    // (two node markers there were a damaged block for FMDeveloperTool).
    let mut nodes: Vec<_> = es
        .iter()
        .filter(|e| e.path.len() == 5 && e.path[..4] == [vec![23], vec![2], vec![1], vec![8]])
        .filter(|e| e.item == [0x80])
        .map(|e| e.path.clone())
        .collect();
    let n = nodes.len();
    nodes.dedup();
    assert_eq!(nodes.len(), n, "one marker per digest node");
    let own = at(&base);
    assert!(
        own.contains(&vec![0x02, 0x02, 0x01, 0x01]),
        "key 02 = 01 01"
    );
    let list = at(&[base.clone(), vec![vec![5]]].concat());
    assert!(list.contains(&vec![0x00, vid as u8]), "{list:?}");
    let mut h: Vec<u8> = "fmrest".encode_utf16().flat_map(u16::to_be_bytes).collect();
    h.extend([1, 2, 1, vid as u8]);
    let mut digest = vec![0x06, 0x04, 0x10];
    digest.extend(fmstore::containers::md5(&h));
    assert!(own.contains(&digest), "digest");
    let s2 = Security::load(&f2).unwrap();
    assert!(
        s2.extended
            .iter()
            .any(|e| e.id == rid && e.sets.contains(&vid))
    );

    // A list without key 02 (what BaseCraft wrote before) is no list.
    let mut raw = fmp12::write::entries(&f2).unwrap();
    raw.retain(|e| !(e.path == base && e.item.starts_with(&[0x02, 0x02])));
    let f3 =
        fmp12::File::from_bytes(fmp12::write::build(&f2.bytes()[..fmp12::SECTOR], &raw).unwrap())
            .unwrap();
    let s3 = Security::load(&f3).unwrap();
    assert!(s3.extended.iter().all(|e| e.id != rid || e.sets.is_empty()));

    // Taking the set off again drops key 02.
    let mut back = s2.clone();
    for e in &mut back.extended {
        e.sets.remove(&vid);
    }
    let f4 = fmp12::File::from_bytes(security::save(&f2, &admin_of(&s2), &back).unwrap()).unwrap();
    assert!(Security::check(&f4).unwrap().is_empty());
    let es4 = fmp12::write::entries(&f4).unwrap();
    assert!(
        !es4.iter()
            .any(|e| e.path == base && e.item.starts_with(&[0x02, 0x02]))
    );
}

#[test]
fn password_vectors() {
    // Admin of blank.fmp12: the empty password.
    let s = Security::load(&blank()).unwrap();
    assert!(s.account_named("Admin").unwrap().check_password(""));
    // Precomposed and decomposed text hash alike.
    let salt = [1u8; 10];
    assert_eq!(
        security::password_hash("caf\u{e9}", &salt),
        security::password_hash("cafe\u{301}", &salt)
    );

    // Account key 6 as FileMaker Pro 26 wrote it for test passwords set by
    // its own script steps (tools/oracle/account_steps.xml: Add Account,
    // Reset Account Password, Change Password): version 1, salt, hash,
    // then `hash[1] & 0x1F` check bytes.
    let hex = |s: &str| -> Vec<u8> {
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    };
    for (password, data) in [
        (
            "test789",
            "018144805194b21fd5ab449adc82493af2f0db77e0b392ceb475d55f4b0b941b980218ae40ef0edca4294e4cfd4f27af907c74a80accacdb95b045",
        ),
        (
            "Test-\u{e9}123",
            "0190ccf619a8cc5d4ea0e61110e8b8bdaa1e276a1ec66c309ff4cc4617bc2681dc1ea115664369caf8d77cd8274966",
        ),
        (
            "test123",
            "011047c37758352c2355f514954a581fcbe458ab9a5614e71cc78f3fc3496604d2892f47fec87bfe6f4281ad44d844db9be2fc52",
        ),
        (
            "test456",
            "01da12b9f01cb391dd85c0659790fb65b7e58bbadb85012e56652d9fa4b204bf85290b790474563f1be096bead009a7a2f08df3a8407",
        ),
    ] {
        let d = hex(data);
        assert_eq!(d[0], 1);
        assert_eq!(
            security::password_hash(password, &d[1..11])[..],
            d[11..31],
            "{password}"
        );
        assert_eq!(d.len(), 31 + (d[12] & 0x1F) as usize, "{password}");
        for i in 31..d.len() {
            assert_eq!(d[i], d[i - 20] ^ d[i - 30], "{password} check byte {i}");
        }
        assert_ne!(security::password_hash("test", &d[1..11])[..], d[11..31]);
    }
}

/// SEC-01 v1.3 L22: a new account takes the last number used + 1, so a
/// deleted account's number is not given again, in memory and in the
/// file (`fmstore::accounts::create_account` numbers it the same way).
#[test]
fn sec01_v13_account_numbers() {
    let file = blank();
    let s = Security::load(&file).unwrap();
    let mut new = s.clone();
    let a = new.add_account(Account::new("a", "x", 3));
    let b = new.add_account(Account::new("b", "x", 3));
    assert_eq!((a, b), (3, 4));
    let f2 = fmp12::File::from_bytes(security::save(&file, &admin_of(&s), &new).unwrap()).unwrap();
    let s2 = Security::load(&f2).unwrap();
    let mut gone = s2.clone();
    gone.accounts.retain(|x| x.id != b);
    let f3 = fmp12::File::from_bytes(security::save(&f2, &admin_of(&s2), &gone).unwrap()).unwrap();
    let s3 = Security::load(&f3).unwrap();
    let mut more = s3.clone();
    let c = more.add_account(Account::new("c", "x", 3));
    assert_eq!(c, 5);
    let f4 = fmp12::File::from_bytes(security::save(&f3, &admin_of(&s3), &more).unwrap()).unwrap();
    assert!(Security::check(&f4).unwrap().is_empty());
    assert_eq!(
        Security::load(&f4).unwrap().account_named("c").unwrap().id,
        5
    );
}

/// SEC-01 v1.3 L24: with "change every 30 days", the login refuses (211)
/// a password set 30 calendar days ago even late that day (less than
/// 30 × 24 h), and accepts one set 29 calendar days ago at midnight.
#[test]
fn sec01_v13_expiry_by_calendar_days() {
    let s = Security::load(&blank()).unwrap();
    let mut new = s.clone();
    let mut px = new.sets[2].clone();
    px.name = "PX".into();
    px.expire_days = 30;
    let px = new.add_set(px);
    new.add_account(Account::new("k5", "", px));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let today = now.div_euclid(86_400);
    let at = |stamp: security::Stamp| {
        let mut s = new.clone();
        s.accounts
            .iter_mut()
            .find(|a| a.name == "k5")
            .unwrap()
            .stamp = stamp;
        s.login("k5", "").map(|_| ())
    };
    let late = security::Stamp::at((today - 30) * 86_400 + 86_399, 0);
    assert_eq!(at(late), Err(security::LoginError::MustChange));
    assert_eq!(security::LoginError::MustChange.code(), 211);
    let early = security::Stamp::at((today - 29) * 86_400, 0);
    assert_eq!(at(early), Ok(()));
}

/// Items stored at `path` (one byte string per level).
fn items_at(f: &fmp12::File, path: &[&[u8]]) -> Vec<Vec<u8>> {
    fmp12::write::entries(f)
        .unwrap()
        .into_iter()
        .filter(|e| e.path.iter().map(Vec::as_slice).eq(path.iter().copied()))
        .map(|e| e.item)
        .collect()
}

/// The blank file's only table (`8001`, SCH-01), and a copy of it saved
/// with a new set made by `f` (SEC-02 §2.2 *Créer…*, id 4).
fn with_new_set(name: &str, f: impl FnOnce(&mut security::PrivilegeSet)) -> fmp12::File {
    let file = blank();
    let s = Security::load(&file).unwrap();
    let mut new = s.clone();
    let id = new.new_set(name);
    assert_eq!(id, 4);
    f(new.sets.iter_mut().find(|s| s.id == id).unwrap());
    fmp12::File::from_bytes(security::save(&file, &admin_of(&s), &new).unwrap()).unwrap()
}

const FND: u32 = 0x81;

/// SEC-02 S20: `PS1`, `fnd` *Affichage* oui, *Rubriques* limité… with
/// field 5 lecture seule and field 6 modifiable.
#[test]
fn sec02_s20_view_and_limited_fields() {
    let f = with_new_set("PS1", |s| {
        let mut ta = security::TableAccess {
            access: security::RecordAccess {
                fields: security::FIELDS_LIMITED,
                ..security::RecordAccess::VIEW
            },
            ..Default::default()
        };
        ta.fields.insert(5, security::VIEW_ONLY);
        ta.fields.insert(6, security::MODIFIABLE);
        s.tables.insert(FND, ta);
    });
    let set: &[&[u8]] = &[&[0x17], &[2], &[5], &[4]];
    let own = items_at(&f, set);
    assert!(own.contains(&vec![0x02, 0x0A, 0x60, 0x00]), "0A = 6000");
    let table = items_at(&f, &[set, &[&[5], &[0x80, 0x01]]].concat());
    assert!(
        table.contains(&vec![0x02, 0x02, 0x10, 0x01]),
        "{table:02X?}"
    );
    let fields = items_at(&f, &[set, &[&[5], &[0x80, 0x01], &[5]]].concat());
    assert!(fields.contains(&vec![0x01, 0x05, 0x02]) && fields.contains(&vec![0x01, 0x06, 0x03]));
    // Read back: the name, the rights, each field's access.
    let s = Security::load(&f).unwrap();
    let ps1 = s.set(4).unwrap();
    assert_eq!(ps1.name, "PS1");
    let a = ps1.table(FND);
    assert_eq!((a.view, a.edit, a.create, a.delete), {
        use security::Level::*;
        (Yes, No, No, No)
    });
    assert_eq!(ps1.field(FND, 5), security::VIEW_ONLY);
    assert_eq!(ps1.field(FND, 6), security::MODIFIABLE);
    assert_eq!(ps1.field(FND, 7), security::NO_ACCESS);
    assert!(Security::check(&f).unwrap().is_empty());
}

/// SEC-02 S21: `PS2`, `fnd` oui / oui / oui / oui / toutes; the new set
/// has `fmreauthenticate10`, whose entry gains `05` key `04`.
#[test]
fn sec02_s21_all_yes() {
    let f = with_new_set("PS2", |s| {
        s.tables.insert(
            FND,
            security::TableAccess {
                access: security::RecordAccess::ALL,
                ..Default::default()
            },
        );
    });
    let table = items_at(&f, &[&[0x17], &[2], &[5], &[4], &[5], &[0x80, 0x01]]);
    assert!(
        table.contains(&vec![0x02, 0x02, 0x55, 0x03]),
        "{table:02X?}"
    );
    let reauth = items_at(&f, &[&[0x17], &[3], &[5], &[4], &[5]]);
    assert!(reauth.contains(&vec![0x00, 0x04]), "{reauth:02X?}");
    let s = Security::load(&f).unwrap();
    assert_eq!(s.set(4).unwrap().table(FND), security::RecordAccess::ALL);
    assert!(
        s.extended
            .iter()
            .any(|e| e.keyword == security::REAUTHENTICATE && e.sets.contains(&4))
    );
}

/// SEC-02 §2.7: field access `aucune` (only presumed `00`) is refused.
#[test]
fn sec02_no_field_access_refused() {
    let file = blank();
    let s = Security::load(&file).unwrap();
    let mut new = s.clone();
    let id = new.new_set("PX");
    let set = new.sets.iter_mut().find(|s| s.id == id).unwrap();
    set.tables.insert(
        FND,
        security::TableAccess {
            access: security::RecordAccess {
                fields: security::FIELDS_NONE,
                ..security::RecordAccess::ALL
            },
            ..Default::default()
        },
    );
    match security::save(&file, &admin_of(&s), &new) {
        Err(security::SaveError::Rule(m)) => {
            assert!(m.contains(security::UNSTORED_NO_FIELDS), "{m}")
        }
        other => panic!("{:?}", other.map(|_| ())),
    }
}

/// A set whose *Affichage* is « limité… » by a calculation round-trips:
/// the right, the calculation, and the digests (`check` reports nothing).
#[test]
fn limited_view_round_trips() {
    limited_view("1 = 1");
    // Its two forms over 1 000 bytes: in pieces.
    limited_view(&["1 = 1"; 400].join(" and "));
}

fn limited_view(formula: &str) {
    let file = blank();
    let names = fmp12::calc::FileNames::load(&file).unwrap();
    let to = names
        .occurrences
        .iter()
        .find(|o| o.base_table == FND)
        .unwrap()
        .id;
    let limit = security::limit(formula, to, &names).unwrap();
    let f = with_new_set("PL", |s| {
        let mut ta = security::TableAccess {
            access: security::RecordAccess {
                view: security::Level::Limited,
                ..security::RecordAccess::ALL
            },
            ..Default::default()
        };
        ta.limits[1] = Some(limit.clone());
        s.tables.insert(FND, ta);
    });
    assert!(Security::check(&f).unwrap().is_empty());
    let s = Security::load(&f).unwrap();
    let pl = s.set(4).unwrap();
    assert_eq!(pl.table(FND).view, security::Level::Limited);
    assert_eq!(pl.limit(FND, 1), Some(&limit));
    let at = [&[0x17][..], &[2], &[5], &[4], &[5], &[0x80, 1], &[7]];
    for (key, form) in [(5, &limit.tokens), (6, &limit.compiled)] {
        let pieces = items_at(&f, &[&at[..], &[&[key]]].concat()).len();
        assert_eq!(pieces > 1, form.len() > 1000, "{}", form.len());
    }
    // Saved again unchanged (a rename elsewhere): still clean.
    let mut again = s.clone();
    again.accounts[1].description = "x".into();
    let f2 = fmp12::File::from_bytes(security::save(&f, &admin_of(&s), &again).unwrap()).unwrap();
    assert!(Security::check(&f2).unwrap().is_empty());
    assert_eq!(
        Security::load(&f2).unwrap().set(4).unwrap().limit(FND, 1),
        Some(&limit)
    );
}

/// SEC-02 S22: extended privilege `xtest` is `17/03/05/0C` (12, after
/// `fmplugin` 11): `10` the keyword, `03` the description, `04` 16 bytes;
/// the header's last id and count become 12.
#[test]
fn sec02_s22_new_extended_privilege() {
    let file = blank();
    let s = Security::load(&file).unwrap();
    let mut new = s.clone();
    let id = new.add_extended("xtest", "test extended privilege", Default::default());
    assert_eq!(id, 0x0C);
    let f = fmp12::File::from_bytes(security::save(&file, &admin_of(&s), &new).unwrap()).unwrap();
    let own = items_at(&f, &[&[0x17], &[3], &[5], &[0x0C]]);
    assert!(
        own.iter()
            .any(|i| i.starts_with(&[0x06, 0x04, 0x10]) && i.len() == 19),
        "04 = 16 bytes"
    );
    let head = items_at(&f, &[&[0x17], &[3], &[1]]);
    assert!(head.contains(&vec![0x02, 0x00, 0x01, 0x0C]), "{head:02X?}");
    assert!(
        head.contains(&vec![0x03, 0x04, 0, 0, 0, 0x0C]),
        "{head:02X?}"
    );
    let s2 = Security::load(&f).unwrap();
    let x = s2.extended.iter().find(|e| e.id == 0x0C).unwrap();
    assert_eq!(
        (x.keyword.as_str(), x.description.as_str()),
        ("xtest", "test extended privilege")
    );
    assert!(Security::check(&f).unwrap().is_empty());
    // Without a description, no key 03 (§2.7).
    let mut new = s.clone();
    new.add_extended("xtest2", "", Default::default());
    let f = fmp12::File::from_bytes(security::save(&file, &admin_of(&s), &new).unwrap()).unwrap();
    let own = items_at(&f, &[&[0x17], &[3], &[5], &[0x0C]]);
    assert!(!own.iter().any(|i| i.get(1) == Some(&0x03)), "{own:02X?}");
}

/// SEC-01 v1.7 §2.2: unticking *Connexion via* removes key `10` of
/// `17/01/01`; the next opening needs the login dialog.
#[test]
fn sec01_v17_log_in_using_off() {
    let file = blank();
    let s = Security::load(&file).unwrap();
    assert!(!s.needs_login());
    let mut new = s.clone();
    new.auto_login = None;
    let f = fmp12::File::from_bytes(security::save(&file, &admin_of(&s), &new).unwrap()).unwrap();
    let head = items_at(&f, &[&[0x17], &[1], &[1]]);
    assert!(!head.iter().any(|i| i.get(1) == Some(&0x10)), "{head:02X?}");
    let s2 = Security::load(&f).unwrap();
    assert_eq!(s2.auto_login, None);
    assert!(s2.needs_login());
    assert!(s2.login("Admin", "").is_ok());
}
