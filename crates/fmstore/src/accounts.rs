//! SEC-01 v1.4: accounts and authentication: reading, checking, writing.
//!
//! - [`read_accounts`]: the account records of catalogue `17/01` (§2.6):
//!   name, verifier, password-set time and flags, privilege set,
//!   description;
//! - [`verify`]: a password against an account's verifier (§2.5):
//!   PBKDF2-HMAC-SHA1 of the masked UTF-16BE NFD password;
//! - [`find`] / [`login`]: the matching rules of the login dialog (§2.3,
//!   §2.8), [`check_change`] the forced change's rules (§2.4),
//!   [`MAX_ATTEMPTS`];
//! - [`sha1`] (cal01's), [`hmac_sha1`] (RFC 2104), [`pbkdf2_sha1`]
//!   (RFC 8018).
//!
//! - v1.1 writing: [`new_verifier`] (salt, hash, tail, §2.5),
//!   [`verifier_valid`], [`tag`] (key `04`, §2.7), [`check_tags`], and
//!   [`create_account`] / [`change_account`] / [`delete_account`], which
//!   write `06`, `0A`, `0B`, `03`, then `04` last (§2.8).
//!
//! The writer refuses ([`AccountError::Unsupported`]) what §4 leaves 🔸:
//! record keys ≥ 128 (and privilege sets ≥ 128) and files whose `02/05`
//! is ≤ 10 (no file seed). `0A` and `0B` are always written, so their
//! deduced defaults (§2.7 parts 7–8) serve [`check_tags`] only.
//!
//! v1.2: a 31-byte verifier (no tail) is valid and may be written;
//! activating the guest writes [`guest_verifier`], the verifier of its
//! own name [`GUEST_NAME_TEXT`] (L21), which is also what its `10` node
//! holds (`10/00`–`10/01`); new = old in the forced change is compared
//! after NFD (L19); [`MAX_ATTEMPTS`] counts wrong passwords, inactive
//! accounts (L16) and wrong old passwords in the change dialog (L14).
//!
//! v1.3: [`create_account`] numbers a new account header `00` (the last
//! number used) + 1 and updates `00` and the count `04`; deleted numbers
//! are never reused (L22). `0A` is the local time the caller gives (L23).
//! [`password_expired`]: the login's expiry check by calendar days (L24).
//! v1.4 (L25): [`login`] checks the account's state before the password.
//!
//! Limits:
//! - [`nfd`] decomposes Latin-1 Supplement and Latin Extended-A
//!   (U+00C0–U+017F) only and does not reorder combining marks; a caller
//!   with a full UAX #15 normaliser passes the NFD text (NFD is
//!   idempotent, so it is unchanged here).

use crate::stream::{EncodeError, FileError, Key};
use crate::tables::{
    Author, Items, TableError, add_entry, base, commit, get, get_text, id_value, items_under, join,
    key_number, parse_key_number, remove_under, set_text, touch,
};
use crate::tree::{ItemKey, ItemKind};
use crate::update::{Layout, UpdateError};

/// The accounts catalogue `17/01` (§2.6).
pub const CATALOGUE: [u8; 2] = [0x17, 0x01];
/// `17/01/05/<n>`: account *n*.
const ENTRIES: u8 = 0x05;
const HEADER: u8 = 0x01;
const NAME_INDEX: u8 = 0x01;
const ORDER_INDEX: u8 = 0x03;
const COUNT: u8 = 0x04;
const EMPTY_LIST: u8 = 0x07;
const KIND: u8 = 0x02;
const TAG: u8 = 0x04;
const DESCRIPTION: u8 = 0x03;
const VERIFIER: u8 = 0x06;
const SET_TIME: u8 = 0x0A;
const PRIVILEGE_SET: u8 = 0x0B;
const NAME: u8 = 0x10;

/// Account 1 is `[Invité]`, 2 `Admin` in a new file.
pub const GUEST: u32 = 1;
/// Key `0A` micro-seconds: the account is inactive (2^19).
pub const INACTIVE: u32 = 1 << 19;
/// Key `0A` micro-seconds: a password change is required (2^18).
pub const CHANGE_REQUIRED: u32 = 1 << 18;
/// Failed logins allowed per opening (§2.3, §2.8): wrong names or
/// passwords, inactive accounts, wrong old passwords in the change dialog
/// (v1.2). Its *Annuler* is not counted; successes do not reset the count.
pub const MAX_ATTEMPTS: u32 = 4;

/// The fixed 30-byte mask XORed over the UTF-16BE password (§2.5).
pub const MASK: [u8; 30] = [
    0x46, 0x69, 0x6C, 0x65, 0x4D, 0x61, 0x6B, 0x65, 0x72, 0x2C, 0x20, 0x49, 0x6E, 0x63, 0x2E, 0x00,
    0xCA, 0x3C, 0x23, 0x90, 0xA5, 0x5B, 0x71, 0x74, 0xB6, 0x1D, 0xF5, 0xB2, 0x6D, 0x00,
];

/// The login dialog's alert (§2.3), also for a wrong old password (§2.4).
pub const REFUSED: &str =
    "Le nom de compte et le mot de passe fournis ne permettent pas d'accéder à ce fichier.";
/// §2.4: new = old.
pub const SAME_PASSWORD: &str =
    "Le nouveau mot de passe doit être différent de l'ancien mot de passe.";
/// §2.1: new ≠ confirmation.
pub const MISMATCH: &str = "Les mots de passe indiqués dans les champs “Nouveau mot de passe” et “Retapez le nouveau mot de passe” ne concordent pas. Réessayez.";
/// §2.4: the forced change dialog's title and text.
pub const CHANGE_TITLE: &str = "Modifier mot de passe";
pub const CHANGE_TEXT: &str = "Vous devez modifier le mot de passe de votre compte FileMaker avant d'ouvrir ce fichier.  Veuillez entrer votre ancien mot de passe une fois et votre nouveau mot de passe deux fois.";
/// v1.5 (L29): the text of *Modifier mot de passe*'s dialog in a script.
pub const CHANGE_STEP_TEXT: &str = "Ces rubriques vous permettent de modifier le mot de passe de votre compte FileMaker. Veuillez entrer votre ancien mot de passe une fois et votre nouveau mot de passe deux fois.";
/// v1.5 (L29): its labels: account name (read-only), old password, new
/// password, *Qualité*, confirmation.
pub const CHANGE_LABELS: [&str; 5] = [
    "Nom de compte :",
    "Ancien mot de passe :",
    "Nouveau mot de passe :",
    "Qualité :",
    "Confirmation du mot de passe :",
];
/// §2.3: the guest button (only while `[Invité]` is active).
pub const GUEST_BUTTON: &str = "Se connecter en tant qu'invité";

/// Key `0A` (§2.6): the time the password was set; the fraction of a
/// second carries the flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    /// Whole seconds of the day.
    pub seconds: u32,
    /// The fraction, in micro-seconds: [`INACTIVE`] + [`CHANGE_REQUIRED`].
    pub micros: u32,
}

impl SetTime {
    /// A length byte, then a timestamp key (REC-04 §2.3): the 3-byte date
    /// part (`0x800000 + year × 1024 + month × 64 + day`), then the number
    /// key of the seconds (`80`, the count of integer digits, each digit
    /// + 1 as a nibble, a `0` nibble ending an odd count).
    pub fn decode(v: &[u8]) -> Option<Self> {
        let (&n, rest) = v.split_first()?;
        let k = rest.get(..usize::from(n))?;
        let d =
            u32::from_be_bytes([0, *k.first()?, *k.get(1)?, *k.get(2)?]).checked_sub(0x80_0000)?;
        if k.get(3) != Some(&0x80) {
            return None;
        }
        let int = usize::from(*k.get(4)?);
        let digits: Vec<u32> = k[5..]
            .iter()
            .flat_map(|b| [b >> 4, b & 15])
            .take_while(|&x| x != 0)
            .map(|x| u32::from(x) - 1)
            .collect();
        let num = |ds: &[u32]| {
            ds.iter()
                .fold(0u32, |a, x| a.saturating_mul(10).saturating_add(*x))
        };
        let (i, f) = digits.split_at(int.min(digits.len()));
        let f = &f[..f.len().min(6)];
        Some(Self {
            year: u16::try_from(d >> 10).ok()?,
            month: ((d >> 6) & 15) as u8,
            day: (d & 63) as u8,
            seconds: num(i).saturating_mul(10u32.checked_pow(int.saturating_sub(i.len()) as u32)?),
            micros: num(f) * 10u32.pow(6 - f.len() as u32),
        })
    }

    /// The stored form [`SetTime::decode`] reads: a length byte, the date
    /// part, then REC-04's number key of the seconds and fraction.
    pub fn encode(&self) -> Vec<u8> {
        let d = 0x80_0000
            + u32::from(self.year) * 1024
            + u32::from(self.month) * 64
            + u32::from(self.day);
        let micros = u64::from(self.seconds) * 1_000_000 + u64::from(self.micros);
        let n =
            crate::index::number_key(&cal02::Decimal::from_digits(false, &micros.to_string(), -6));
        let k = [&d.to_be_bytes()[1..], &n[..]].concat();
        [vec![k.len() as u8], k].concat()
    }

    /// The guest's `0A` (§2.6): 1024-01-01 at 0 s, plus the flags.
    pub fn guest(micros: u32) -> Self {
        Self {
            year: 1024,
            month: 1,
            day: 1,
            seconds: 0,
            micros,
        }
    }
}

/// One account record (§2.6).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Account {
    /// *n* of `17/01/05/<n>`; the order is the *Priorité* column.
    pub id: u32,
    /// Key `10`.
    pub name: String,
    /// Key `06`: `01`, salt (10), hash (20), tail.
    pub verifier: Vec<u8>,
    /// Key `0B`: 1 [Accès intégral], 2 [Saisie de données uniquement],
    /// 3 [Accès en lecture seule].
    pub privilege_set: u32,
    /// Key `03`, empty when absent.
    pub description: String,
    /// Key `0A`.
    pub set_time: Option<SetTime>,
}

impl Account {
    pub fn is_guest(&self) -> bool {
        self.id == GUEST
    }

    fn flags(&self) -> u32 {
        self.set_time.map_or(0, |t| t.micros)
    }

    pub fn active(&self) -> bool {
        self.flags() & INACTIVE == 0
    }

    pub fn change_required(&self) -> bool {
        self.flags() & CHANGE_REQUIRED != 0
    }
}

/// The accounts of `file`, in number order.
pub fn read_accounts(file: &[u8]) -> Result<Vec<Account>, FileError> {
    let base: Vec<Key> = CATALOGUE.iter().map(|&b| vec![b]).collect();
    Ok(accounts_in(&items_under(file, &base)?))
}

fn accounts_in(m: &Items) -> Vec<Account> {
    let e: Vec<Key> = [CATALOGUE[0], CATALOGUE[1], ENTRIES]
        .iter()
        .map(|&b| vec![b])
        .collect();
    let mut ids: Vec<(u32, Key)> = m
        .keys()
        .filter(|k| k.full.len() > e.len() && k.full.starts_with(&e))
        .filter_map(|k| Some((parse_key_number(&k.full[e.len()])?, k.full[e.len()].clone())))
        .collect();
    ids.dedup();
    ids.into_iter()
        .map(|(id, key)| {
            let at = |k: u8| [e.clone(), vec![key.clone(), vec![k]]].concat();
            let value = |k: u8| get(m, at(k)).cloned();
            Account {
                id,
                name: get_text(m, &at(NAME)).unwrap_or_default(),
                verifier: value(VERIFIER).unwrap_or_default(),
                privilege_set: value(PRIVILEGE_SET)
                    .and_then(|v| {
                        let (&n, rest) = v.split_first()?;
                        let b = rest.get(..usize::from(n))?;
                        Some(b.iter().fold(0u32, |a, x| a << 8 | u32::from(*x)))
                    })
                    .unwrap_or(0),
                description: get_text(m, &at(DESCRIPTION)).unwrap_or_default(),
                set_time: value(SET_TIME).and_then(|v| SetTime::decode(&v)),
            }
        })
        .collect()
}

// ---------------------------------------------------------------- checking

/// P (§2.5): `password` in NFD ([`nfd`]), UTF-16BE, XORed with [`MASK`].
pub fn password_bytes(password: &str) -> Vec<u8> {
    nfd(password)
        .encode_utf16()
        .flat_map(u16::to_be_bytes)
        .enumerate()
        .map(|(i, b)| b ^ MASK[i % MASK.len()])
        .collect()
}

/// The 20-byte hash of `password` with `salt` (§2.5).
pub fn password_hash(password: &str, salt: &[u8]) -> Vec<u8> {
    pbkdf2_sha1(&password_bytes(password), salt, 1, 20)
}

/// Whether `password` matches the verifier `v` (`01` + salt + hash + tail).
pub fn check_verifier(v: &[u8], password: &str) -> bool {
    match (v.first(), v.get(1..11), v.get(11..31)) {
        (Some(1), Some(salt), Some(hash)) => password_hash(password, salt) == hash,
        _ => false,
    }
}

/// Whether `password` is `account`'s password (§2.5). Exact: case and
/// trailing spaces count; the empty password is a password.
pub fn verify(account: &Account, password: &str) -> bool {
    check_verifier(&account.verifier, password)
}

/// The account named `name`, ignoring case, not trimmed (§2.8). The guest
/// account is not looked up by name (its button logs it in).
pub fn find<'a>(accounts: &'a [Account], name: &str) -> Option<&'a Account> {
    let n = name.to_lowercase();
    accounts
        .iter()
        .find(|a| !a.is_guest() && a.name.to_lowercase() == n)
}

/// Why a login is refused. Both show [`REFUSED`] and count as a failure
/// (v1.2, L16).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// No such account, or the wrong password.
    Invalid,
    /// The account is inactive (checked before the password, §2.8).
    Inactive,
}

/// §2.8: look up, refuse an inactive account, check the password. The
/// caller then asks for the forced change when
/// [`Account::change_required`].
pub fn login<'a>(
    accounts: &'a [Account],
    name: &str,
    password: &str,
) -> Result<&'a Account, Refusal> {
    let a = find(accounts, name).ok_or(Refusal::Invalid)?;
    if !a.active() {
        return Err(Refusal::Inactive);
    }
    if !verify(a, password) {
        return Err(Refusal::Invalid);
    }
    Ok(a)
}

/// §2.6a (v1.3, L24): at login, a password set at `set` (key `0A`, local
/// time) has expired when its calendar date plus `days` is `today` (local)
/// or earlier; the time of day does not count. `days` 0: no expiry.
/// (`Get ( AccountPasswordDaysRemaining )` counts 24-hour periods
/// instead, CAL-30 §2.4.)
pub fn password_expired(set: &SetTime, today: (i32, u8, u8), days: u32) -> bool {
    let day = |y: i64, m: u8, d: u8| cal15::cal::serial(y, i64::from(m), i64::from(d));
    days != 0
        && day(i64::from(set.year), set.month, set.day) + i64::from(days)
            <= day(i64::from(today.0), today.1, today.2)
}

/// What the forced change dialog does with its input (§2.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeRefusal {
    /// [`REFUSED`], then back to the login dialog.
    WrongOld,
    /// [`SAME_PASSWORD`], then back to the login dialog.
    Same,
    /// [`MISMATCH`]; the change dialog stays.
    Mismatch,
}

impl ChangeRefusal {
    pub fn message(self) -> &'static str {
        match self {
            Self::WrongOld => REFUSED,
            Self::Same => SAME_PASSWORD,
            Self::Mismatch => MISMATCH,
        }
    }

    /// Whether the dialog goes back to the login dialog.
    pub fn back_to_login(self) -> bool {
        self != Self::Mismatch
    }
}

/// §2.4's checks, in the table's order. `Ok` means the new password is
/// accepted (an empty one too); writing it is not supported (§2.7).
pub fn check_change(
    account: &Account,
    old: &str,
    new: &str,
    confirm: &str,
) -> Result<(), ChangeRefusal> {
    if !verify(account, old) {
        return Err(ChangeRefusal::WrongOld);
    }
    // v1.2 (L19): compared after NFD.
    if nfd(new) == nfd(old) {
        return Err(ChangeRefusal::Same);
    }
    if new != confirm {
        return Err(ChangeRefusal::Mismatch);
    }
    Ok(())
}

// ---------------------------------------------------------------- verifier (v1.1)

/// The tail of a verifier whose first 31 bytes are `head` (§2.5): N =
/// byte 12 AND `1F`; byte 31+i = byte 11+i XOR byte 1+i, in order (from
/// i = 20 on, byte 11+i is a tail byte written before). `None` when
/// `head` is shorter than 31 bytes.
pub fn verifier_tail(head: &[u8]) -> Option<Vec<u8>> {
    let mut v = head.get(..31)?.to_vec();
    for i in 0..usize::from(v[12] & 0x1F) {
        v.push(v[11 + i] ^ v[1 + i]);
    }
    Some(v.split_off(31))
}

/// §2.5: `01` first, at least 31 bytes, and beyond 31 exactly the tail
/// (v1.2: none at all, 31 bytes, is valid too).
pub fn verifier_valid(v: &[u8]) -> bool {
    v.first() == Some(&1)
        && v.len() >= 31
        && (v.len() == 31 || verifier_tail(v).is_some_and(|t| v[31..] == t[..]))
}

/// The verifier of `password` with `salt`: `01` + salt + hash + tail.
pub fn make_verifier(password: &str, salt: &[u8; 10]) -> Vec<u8> {
    let mut v = [&[1u8][..], salt, &password_hash(password, salt)].concat();
    let tail = verifier_tail(&v).unwrap_or_default();
    v.extend(tail);
    v
}

/// The guest's stored name (§2.5, §2.6): `[`, U+E002, `]`.
pub const GUEST_NAME_TEXT: &str = "[\u{E002}]";

/// The guest's verifier (v1.2, L21): the verifier of its own name, with a
/// new salt. Never checked against a typed password.
pub fn guest_verifier() -> Vec<u8> {
    new_verifier(GUEST_NAME_TEXT)
}

/// [`make_verifier`] with a new random salt, from std's randomly keyed
/// hasher (no clock: it would panic on wasm). ponytail: on targets without
/// OS randomness the keys are fixed, so salts repeat across sessions; a
/// CSPRNG when one is allowed as a dependency.
pub fn new_verifier(password: &str) -> Vec<u8> {
    use std::hash::{BuildHasher, Hasher};
    let mut salt = [0u8; 10];
    for (i, chunk) in salt.chunks_mut(8).enumerate() {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_usize(i);
        chunk.copy_from_slice(&h.finish().to_be_bytes()[..chunk.len()]);
    }
    make_verifier(password, &salt)
}

// ---------------------------------------------------------------- tag `04` (v1.1)

/// Why an account was not written. The file is then unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountError {
    /// No account with this number.
    NotFound(u32),
    /// The name is empty.
    EmptyName,
    /// Another account has this name, ignoring case (§2.1).
    Duplicate,
    /// Not possible on the guest account (§2.1: no name, no password, no
    /// change option; it cannot be deleted).
    Guest,
    /// A case the spec leaves 🔸 (§4): not written rather than guessed.
    Unsupported(&'static str),
    File(FileError),
    Encode(EncodeError),
    Update(UpdateError),
}

impl std::fmt::Display for AccountError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound(n) => write!(f, "no account {n}"),
            Self::EmptyName => f.write_str("the account name is empty"),
            Self::Duplicate => f.write_str(DUPLICATE),
            Self::Guest => f.write_str("not possible on the guest account"),
            Self::Unsupported(why) => write!(f, "accounts cannot be written: {why}"),
            Self::File(e) => e.fmt(f),
            Self::Encode(e) => e.fmt(f),
            Self::Update(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for AccountError {}

impl From<FileError> for AccountError {
    fn from(e: FileError) -> Self {
        Self::File(e)
    }
}
impl From<EncodeError> for AccountError {
    fn from(e: EncodeError) -> Self {
        Self::Encode(e)
    }
}
impl From<UpdateError> for AccountError {
    fn from(e: UpdateError) -> Self {
        Self::Update(e)
    }
}
impl From<TableError> for AccountError {
    fn from(e: TableError) -> Self {
        match e {
            TableError::File(e) => Self::File(e),
            TableError::Encode(e) => Self::Encode(e),
            TableError::Update(e) => Self::Update(e),
            TableError::NotFound(n) => Self::NotFound(n),
            TableError::Name(_) | TableError::NoId => Self::Unsupported("no account number left"),
        }
    }
}

/// §2.1: a duplicate name.
pub const DUPLICATE: &str = "Ce nom est déjà utilisé. Veuillez indiquer un nom unique.";

/// The guest's name for the tag (§2.7 part 4): `[`, U+E002, `]`.
const GUEST_NAME: [u8; 6] = [0x00, 0x5B, 0xE0, 0x02, 0x00, 0x5D];
/// §2.7 parts 7–8 when the key is absent (deduced 🔸).
const NO_SET_TIME: [u8; 7] = [0x06, 0x05, 0x90, 0x00, 0x41, 0x80, 0x00];
const NO_PRIVILEGE_SET: [u8; 3] = [0x02, 0x01, 0x00];

/// The stored values of one account record that key `04` covers.
#[derive(Debug, Clone, Copy, Default)]
pub struct TagParts<'a> {
    /// *n* of `17/01/05/<n>`.
    pub id: u32,
    /// Key `02`, absent = 0.
    pub kind: u8,
    /// Key `10` (ignored for the guest).
    pub name: &'a str,
    /// Key `06`.
    pub verifier: &'a [u8],
    /// Key `03`, empty when absent.
    pub description: &'a str,
    /// Key `0A` and key `0B`, as stored.
    pub set_time: Option<&'a [u8]>,
    pub privilege_set: Option<&'a [u8]>,
}

fn utf16be(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_be_bytes).collect()
}

fn with_length(v: &[u8]) -> Result<Vec<u8>, AccountError> {
    let n = u8::try_from(v.len()).map_err(|_| AccountError::Unsupported("value too long"))?;
    Ok([&[n][..], v].concat())
}

/// The MD5 input of key `04` (§2.7): `seed` (empty when the file has none),
/// `02 01 n`, the type, the name, the valid verifier's first 31 bytes, the
/// description, then `0A` and `0B` each after a length byte.
pub fn tag_input(seed: &[u8], p: &TagParts<'_>) -> Result<Vec<u8>, AccountError> {
    let n = u8::try_from(p.id)
        .ok()
        .filter(|&n| n < 0x80)
        .ok_or(AccountError::Unsupported("record key ≥ 128 (§4)"))?;
    let mut d = seed.to_vec();
    d.extend([0x02, 0x01, n, p.kind]);
    if p.id == GUEST {
        d.extend(GUEST_NAME);
    } else {
        d.extend(utf16be(p.name));
    }
    if verifier_valid(p.verifier) {
        d.extend(&p.verifier[..31]);
    }
    d.extend(utf16be(p.description));
    match p.set_time {
        Some(v) => d.extend(with_length(v)?),
        None => d.extend(NO_SET_TIME),
    }
    match p.privilege_set {
        Some(v) => d.extend(with_length(v)?),
        None => d.extend(NO_PRIVILEGE_SET),
    }
    Ok(d)
}

/// Key `04`: MD5 (fmstore's) of [`tag_input`].
pub fn tag(seed: &[u8], p: &TagParts<'_>) -> Result<[u8; 16], AccountError> {
    Ok(crate::containers::md5(&tag_input(seed, p)?))
}

/// The file seed (§2.7 part 1): `17/04/01` › `10` then `02` › `FE`, when
/// `02/05` (2 bytes, big-endian) is above 10; `None` when it is not (or
/// absent). Missing seed keys in a file that needs them are an error.
pub fn file_seed(file: &[u8]) -> Result<Option<Vec<u8>>, AccountError> {
    let m = items_under(file, &[vec![0x02]])?;
    let version = get(&m, vec![vec![0x02], vec![0x05]])
        .and_then(|v| Some(u16::from_be_bytes(v.as_slice().try_into().ok()?)));
    if version.is_none_or(|v| v <= 10) {
        return Ok(None);
    }
    let fe = get(&m, vec![vec![0x02], vec![0xFE]]).cloned();
    let s = items_under(file, &[vec![0x17], vec![0x04], vec![0x01]])?;
    let ten = get(&s, vec![vec![0x17], vec![0x04], vec![0x01], vec![0x10]]).cloned();
    match (ten, fe) {
        (Some(a), Some(b)) => Ok(Some([a, b].concat())),
        _ => Err(AccountError::Unsupported("the file seed keys are missing")),
    }
}

fn entry(id: u32) -> Result<Vec<Key>, AccountError> {
    let k = key_number(id).ok_or(AccountError::NotFound(id))?;
    Ok(vec![
        vec![CATALOGUE[0]],
        vec![CATALOGUE[1]],
        vec![ENTRIES],
        k,
    ])
}

/// The tag of record `at` (account `id`) as it stands in `m`.
fn record_tag(m: &Items, at: &[Key], id: u32, seed: &[u8]) -> Result<[u8; 16], AccountError> {
    let value = |k: u8| get(m, join(at, &[&[k]]));
    let name = get_text(m, &join(at, &[&[NAME]])).unwrap_or_default();
    let description = get_text(m, &join(at, &[&[DESCRIPTION]])).unwrap_or_default();
    tag(
        seed,
        &TagParts {
            id,
            kind: value(KIND).and_then(|v| v.first().copied()).unwrap_or(0),
            name: &name,
            verifier: value(VERIFIER).map_or(&[][..], |v| v.as_slice()),
            description: &description,
            set_time: value(SET_TIME).map(|v| v.as_slice()),
            privilege_set: value(PRIVILEGE_SET).map(|v| v.as_slice()),
        },
    )
}

/// §2.7 for a reader: the accounts whose stored `04` differs from the
/// recomputed tag (FileMaker would refuse the file). A record key ≥ 128
/// is an error (🔸).
pub fn check_tags(file: &[u8]) -> Result<Vec<u32>, AccountError> {
    let seed = file_seed(file)?.unwrap_or_default();
    let m = items_under(file, &base(&CATALOGUE))?;
    let mut bad = vec![];
    for a in accounts_in(&m) {
        let at = entry(a.id)?;
        let stored = get(&m, join(&at, &[&[TAG]]));
        if stored.map(|v| v.as_slice()) != Some(&record_tag(&m, &at, a.id, &seed)?[..]) {
            bad.push(a.id);
        }
    }
    Ok(bad)
}

// ---------------------------------------------------------------- writing (v1.1)

/// What [`change_account`] changes; `None` keeps the stored value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountChange {
    pub name: Option<String>,
    /// A new verifier ([`new_verifier`]), with its tail; `0A` set to now.
    pub verifier: Option<Vec<u8>>,
    pub privilege_set: Option<u32>,
    pub active: Option<bool>,
    pub change_required: Option<bool>,
    pub description: Option<String>,
}

/// The writer's seed: refused when the file has none (🔸 §4).
fn write_seed(file: &[u8]) -> Result<Vec<u8>, AccountError> {
    file_seed(file)?.ok_or(AccountError::Unsupported(
        "file without a seed (02/05 ≤ 10, §4)",
    ))
}

fn set_value(m: &mut Items, at: &[Key], k: u8, v: Vec<u8>) {
    m.insert(ItemKey::value(join(at, &[&[k]])), v);
}

fn privilege_value(set: u32) -> Result<Vec<u8>, AccountError> {
    u8::try_from(set)
        .ok()
        .filter(|&n| n < 0x80)
        .map(|n| vec![1, n])
        .ok_or(AccountError::Unsupported("privilege set ≥ 128 (§4)"))
}

fn check_name(m: &Items, name: &str, except: u32) -> Result<(), AccountError> {
    if name.is_empty() {
        return Err(AccountError::EmptyName);
    }
    let n = name.to_lowercase();
    if accounts_in(m)
        .iter()
        .any(|a| a.id != except && !a.is_guest() && a.name.to_lowercase() == n)
    {
        return Err(AccountError::Duplicate);
    }
    Ok(())
}

/// `04` last (§2.8), then the one write.
fn finish(
    file: &mut Vec<u8>,
    before: &Items,
    mut m: Items,
    at: &[Key],
    id: u32,
    seed: &[u8],
) -> Result<(), AccountError> {
    let t = record_tag(&m, at, id, seed)?;
    set_value(&mut m, at, TAG, t.to_vec());
    commit(file, before, &m, Layout::default())?;
    Ok(())
}

/// The verifier the writer accepts: a valid one, with or without its
/// tail (§2.5, v1.2).
fn check_verifier_form(v: &[u8]) -> Result<Vec<u8>, AccountError> {
    if verifier_valid(v) {
        Ok(v.to_vec())
    } else {
        Err(AccountError::Unsupported("an invalid verifier (§2.5)"))
    }
}

/// *+ Nouveau* with a name, verifier ([`new_verifier`]) and privilege set
/// (§2.1): a FileMaker account, active, no change required, no
/// description; `0A` is `now`. Returns its number.
pub fn create_account(
    file: &mut Vec<u8>,
    name: &str,
    verifier: &[u8],
    privilege_set: u32,
    now: SetTime,
    who: Author<'_>,
) -> Result<u32, AccountError> {
    let seed = write_seed(file)?;
    let cat = base(&CATALOGUE);
    let before = items_under(file, &cat)?;
    let mut m = before.clone();
    check_name(&m, name, 0)?;
    let set = privilege_value(privilege_set)?;
    let verifier = check_verifier_form(verifier)?;
    let (id, at) = add_entry(&mut m, &cat, GUEST, name, None, who)?;
    if id >= 0x80 {
        return Err(AccountError::Unsupported("record key ≥ 128 (§4)"));
    }
    set_value(
        &mut m,
        &join(&cat, &[&[HEADER], &[EMPTY_LIST]]),
        id as u8,
        vec![],
    );
    set_value(&mut m, &at, VERIFIER, verifier);
    set_value(&mut m, &at, SET_TIME, SetTime { micros: 0, ..now }.encode());
    set_value(&mut m, &at, PRIVILEGE_SET, set);
    finish(file, &before, m, &at, id, &seed)?;
    Ok(id)
}

/// Changes account `id` (§2.1, §2.4): `0A` keeps its time unless the
/// password changes (then `now`), and carries the flags; the record's
/// `FC…` are touched and `04` recomputed. Activating the guest gives it
/// [`guest_verifier`] (v1.2).
pub fn change_account(
    file: &mut Vec<u8>,
    id: u32,
    change: &AccountChange,
    now: SetTime,
    who: Author<'_>,
) -> Result<(), AccountError> {
    let seed = write_seed(file)?;
    let cat = base(&CATALOGUE);
    let before = items_under(file, &cat)?;
    let mut m = before.clone();
    let old = accounts_in(&m)
        .into_iter()
        .find(|a| a.id == id)
        .ok_or(AccountError::NotFound(id))?;
    let at = entry(id)?;
    let guest = old.is_guest();
    if guest
        && (change.name.is_some() || change.verifier.is_some() || change.change_required.is_some())
    {
        return Err(AccountError::Guest);
    }
    if let Some(name) = change.name.as_deref().filter(|n| *n != old.name) {
        check_name(&m, name, id)?;
        crate::tables::rename_entry(&mut m, &cat, id, &old.name, name, who)?;
    }
    if let Some(v) = &change.verifier {
        set_value(&mut m, &at, VERIFIER, check_verifier_form(v)?);
    } else if guest && change.active == Some(true) && !old.active() {
        // v1.2 (L21): activating the guest writes its name's verifier.
        set_value(&mut m, &at, VERIFIER, guest_verifier());
    }
    if let Some(s) = change.privilege_set {
        set_value(&mut m, &at, PRIVILEGE_SET, privilege_value(s)?);
    }
    if let Some(d) = &change.description {
        set_text(&mut m, &join(&at, &[&[DESCRIPTION]]), d)?;
    }
    let mut micros = old.set_time.map_or(0, |t| t.micros);
    for (on, bit) in [
        (change.active.map(|a| !a), INACTIVE),
        (change.change_required, CHANGE_REQUIRED),
    ] {
        match on {
            Some(true) => micros |= bit,
            Some(false) => micros &= !bit,
            None => {}
        }
    }
    let time = match old.set_time {
        _ if change.verifier.is_some() => Some(SetTime { micros, ..now }),
        Some(t) => (t.micros != micros).then_some(SetTime { micros, ..t }),
        None if guest => Some(SetTime::guest(micros)),
        None => Some(SetTime { micros, ..now }),
    };
    if let Some(t) = time {
        set_value(&mut m, &at, SET_TIME, t.encode());
    }
    touch(&mut m, &at, who)?;
    finish(file, &before, m, &at, id, &seed)
}

/// Deletes account `id` (not the guest): its record, its index entries,
/// `07/<n>`, the count − 1; the header's `FC…` touched.
pub fn delete_account(file: &mut Vec<u8>, id: u32, who: Author<'_>) -> Result<(), AccountError> {
    if id == GUEST {
        return Err(AccountError::Guest);
    }
    let cat = base(&CATALOGUE);
    let before = items_under(file, &cat)?;
    let mut m = before.clone();
    if !accounts_in(&m).iter().any(|a| a.id == id) {
        return Err(AccountError::NotFound(id));
    }
    let at = entry(id)?;
    let idv = id_value(id).ok_or(AccountError::NotFound(id))?;
    let h = join(&cat, &[&[HEADER]]);
    for k in [NAME_INDEX, ORDER_INDEX] {
        let ix = join(&h, &[&[k]]);
        m.retain(|i, v| {
            !(i.kind == ItemKind::Value
                && i.full.len() == ix.len() + 1
                && i.full.starts_with(&ix)
                && *v == idv)
        });
    }
    remove_under(&mut m, &at);
    remove_under(&mut m, &join(&h, &[&[EMPTY_LIST][..], &at[3][..]]));
    let count = get(&m, join(&h, &[&[COUNT]]))
        .and_then(|v| Some(u32::from_be_bytes(v.as_slice().try_into().ok()?)))
        .unwrap_or(1);
    set_value(
        &mut m,
        &h,
        COUNT,
        count.saturating_sub(1).to_be_bytes().to_vec(),
    );
    touch(&mut m, &h, who)?;
    commit(file, &before, &m, Layout::default())?;
    Ok(())
}

// ---------------------------------------------------------------- NFD

/// Precomposed letters of U+00C0–U+017F by combining mark: the letters,
/// then their bases (UAX #15 canonical decompositions).
const DECOMPOSITIONS: &[(char, &str, &str)] = &[
    ('\u{300}', "ÀÈÌÒÙàèìòù", "AEIOUaeiou"),
    (
        '\u{301}',
        "ÁÉÍÓÚÝáéíóúýĆćĹĺŃńŔŕŚśŹź",
        "AEIOUYaeiouyCcLlNnRrSsZz",
    ),
    (
        '\u{302}',
        "ÂÊÎÔÛâêîôûĈĉĜĝĤĥĴĵŜŝŴŵŶŷ",
        "AEIOUaeiouCcGgHhJjSsWwYy",
    ),
    ('\u{303}', "ÃÑÕãñõĨĩŨũ", "ANOanoIiUu"),
    ('\u{304}', "ĀāĒēĪīŌōŪū", "AaEeIiOoUu"),
    ('\u{306}', "ĂăĔĕĞğĬĭŎŏŬŭ", "AaEeGgIiOoUu"),
    ('\u{307}', "ĊċĖėĠġİŻż", "CcEeGgIZz"),
    ('\u{308}', "ÄËÏÖÜäëïöüÿŸ", "AEIOUaeiouyY"),
    ('\u{30a}', "ÅåŮů", "AaUu"),
    ('\u{30b}', "ŐőŰű", "OoUu"),
    ('\u{30c}', "ČčĎďĚěĽľŇňŘřŠšŤťŽž", "CcDdEeLlNnRrSsTtZz"),
    ('\u{327}', "ÇçĢģĶķĻļŅņŖŗŞşŢţ", "CcGgKkLlNnRrSsTt"),
    ('\u{328}', "ĄąĘęĮįŲų", "AaEeIiUu"),
];

/// NFD of `s`, for U+00C0–U+017F only (see the module's limits).
/// ponytail: a 161-letter table; a full UAX #15 normaliser if non-Latin
/// passwords need it here (the app passes NFD text already).
pub fn nfd(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 4);
    for c in s.chars() {
        let d = DECOMPOSITIONS.iter().find_map(|(mark, letters, bases)| {
            let i = letters.chars().position(|l| l == c)?;
            Some((bases.chars().nth(i)?, *mark))
        });
        match d {
            Some((base, mark)) => out.extend([base, mark]),
            None => out.push(c),
        }
    }
    out
}

// ---------------------------------------------------------------- SHA-1, HMAC, PBKDF2

/// SHA-1 (FIPS 180-4), cal01's.
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut out = [0; 20];
    if let Some(d) = cal01::digest("sha1", data) {
        out.copy_from_slice(&d[..20]);
    }
    out
}

/// HMAC-SHA1 (RFC 2104), 64-byte blocks.
pub fn hmac_sha1(key: &[u8], data: &[u8]) -> [u8; 20] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..20].copy_from_slice(&sha1(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let pad = |x: u8| k.iter().map(|b| b ^ x).collect::<Vec<u8>>();
    let inner = sha1(&[pad(0x36), data.to_vec()].concat());
    sha1(&[pad(0x5C), inner.to_vec()].concat())
}

/// PBKDF2 with HMAC-SHA1 (RFC 8018 §5.2): `len` bytes.
pub fn pbkdf2_sha1(password: &[u8], salt: &[u8], iterations: u32, len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len + 20);
    let mut block = 1u32;
    while out.len() < len {
        let mut u = hmac_sha1(password, &[salt, &block.to_be_bytes()].concat());
        let mut t = u;
        for _ in 1..iterations {
            u = hmac_sha1(password, &u);
            t.iter_mut().zip(u).for_each(|(a, b)| *a ^= b);
        }
        out.extend(t);
        block += 1;
    }
    out.truncate(len);
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::tables::set_text;
    use crate::tree::ItemKey;

    /// §2.6: an account record as items (account 3, `k1`, T03, set 3).
    #[test]
    fn reads_a_record() {
        let at = |k: u8| vec![vec![0x17], vec![0x01], vec![ENTRIES], vec![3], vec![k]];
        let mut m = Items::new();
        set_text(&mut m, &at(NAME), "k1").unwrap();
        set_text(&mut m, &at(DESCRIPTION), "test").unwrap();
        let v = |k: u8, v: &[u8]| (ItemKey::value(at(k)), v.to_vec());
        m.extend([
            v(PRIVILEGE_SET, &[1, 3]),
            v(
                SET_TIME,
                &[
                    0x0B, 0x9F, 0xAB, 0x06, 0x80, 0x05, 0x95, 0x65, 0x93, 0x73, 0x25, 0x50,
                ],
            ),
            v(VERIFIER, &[1, 2, 3]),
        ]);
        let a = accounts_in(&m);
        assert_eq!(a.len(), 1);
        let a = &a[0];
        assert_eq!(
            (a.id, a.name.as_str(), a.description.as_str()),
            (3, "k1", "test")
        );
        assert_eq!(
            (a.privilege_set, a.verifier.as_slice()),
            (3, &[1u8, 2, 3][..])
        );
        assert!(a.active() && a.change_required() && !a.is_guest());
    }

    /// 255 integer digits with one stored: no value, not an overflow.
    #[test]
    fn damaged_set_time() {
        let v = [6, 0x9F, 0xAB, 0x06, 0x80, 0xFF, 0x20];
        assert_eq!(SetTime::decode(&v), None);
    }
}
