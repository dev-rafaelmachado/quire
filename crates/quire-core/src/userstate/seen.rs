//! `seen.sqlite`: the mark of each spec file the reader has seen (identity, fingerprint, when)
//! and the base of its diff, the text of the last version seen (A3a; read by A3b and A3c).
//!
//! SQLite with `secure_delete=ON` (deleted text is overwritten in the file) and
//! `journal_mode=DELETE` (no WAL copy outlives a transaction). Only Markdown up to
//! `Limits::max_file_bytes` keeps its text, and all texts together stay under
//! `Limits::budget_bytes`: the oldest bases go first and their marks stay (USR-03).
//! The journal (and the WAL of an older database) is always made next to the database, in the
//! private folder; SQLite's other temporary files, which it would make in the system's
//! temporary folder, are kept in memory (<https://www.sqlite.org/tempfiles.html>, WIN-03).
//! `meta` records that the first scan pinned what it found, so it runs once per store (USR-02).

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use rusqlite::{
    Connection, ErrorCode, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};

use super::{
    BUDGET_BYTES, Failure, MAX_FILE_BYTES, Op, Recreated, StateDir, UserStateError, create_private,
    make_private, remove_if_present, sync_dir,
};

pub const FILE: &str = "seen.sqlite";
/// Written before a forget starts and removed when it ends: a forget cut short is finished on
/// the next open, so no earlier version stays readable (USR-07).
const MARKER: &str = "seen.forget";
/// Files SQLite may keep next to the database.
const COMPANIONS: [&str; 3] = ["-journal", "-wal", "-shm"];
/// Version of the schema (`PRAGMA user_version`); another value starts over (USR-05), except
/// versions 1 and 2, which lack the `missing` column (1) and the `meta` table, and are brought
/// up to date in place.
const VERSION: i64 = 3;
/// Key of `meta` set once the first scan pinned what it found (USR-02).
const FIRST_SCAN_DONE: &str = "first_scan_done";
/// What a forget writes in its marker: the first scan was not done yet, so the store it creates
/// keeps waiting for it. Anything else (done, or a marker cut short) counts as done.
const MARKER_PENDING: &str = "pending";

const SCHEMA: &str = "
CREATE TABLE seen (
    identity TEXT PRIMARY KEY,
    hash     TEXT NOT NULL,
    seen_at  INTEGER NOT NULL,
    base     TEXT,
    base_len INTEGER NOT NULL DEFAULT 0,
    missing  TEXT
);
CREATE TABLE meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Largest text kept as a base; a larger file keeps only its mark (SEEN-05).
    pub max_file_bytes: u64,
    /// Most text kept as bases, over all files.
    pub budget_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_file_bytes: MAX_FILE_BYTES,
            budget_bytes: BUDGET_BYTES,
        }
    }
}

/// The mark of a file. `base` is `None` when only the fingerprint is kept ("diff indisponível").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeenEntry {
    pub hash: String,
    pub seen_at: i64,
    pub base: Option<String>,
    /// Why `base` is `None` (A3c, CHG-04); `None` while the text is kept. A mark written with
    /// no text and no reason counts as never shown.
    pub missing: Option<NoBase>,
}

/// Why a mark keeps only the fingerprint of the version seen: the "motivo" of "mudou, diff
/// indisponível" (CHG-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum NoBase {
    /// Marked without being shown: the first scan or "Marcar tudo como visto" ("nunca aberto").
    Unshown,
    /// The version seen was over the per-file limit (SEEN-05).
    TooLarge,
    /// The version seen was not UTF-8 text.
    NotText,
    /// Dropped, oldest first, to keep all texts under the budget ("base descartada").
    Evicted,
    /// A mark from before the reason was recorded.
    Unknown,
}

impl NoBase {
    fn code(self) -> &'static str {
        match self {
            Self::Unshown => "unshown",
            Self::TooLarge => "large",
            Self::NotText => "binary",
            Self::Evicted => "evicted",
            Self::Unknown => "unknown",
        }
    }

    fn from_code(code: Option<&str>) -> Self {
        match code {
            Some("unshown") => Self::Unshown,
            Some("large") => Self::TooLarge,
            Some("binary") => Self::NotText,
            Some("evicted") => Self::Evicted,
            _ => Self::Unknown,
        }
    }

    /// The reason stored next to a base that is (`Some`) or is not kept.
    fn of(base: Option<&str>, missing: Option<Self>) -> Option<Self> {
        match base {
            Some(_) => None,
            None => Some(missing.unwrap_or(Self::Unshown)),
        }
    }
}

/// A mark without its text: what the badges of A3c need (cheap to read for every file).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkInfo {
    pub hash: String,
    pub seen_at: i64,
    /// `None` when the text of the version seen is kept (a diff is possible).
    pub missing: Option<NoBase>,
}

/// What a mark did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    /// The text was kept as the base of the next diff.
    pub base_kept: bool,
    /// Bases of other files (or this one) dropped to stay in the budget.
    pub evicted: usize,
}

/// What the store holds, for the preferences (USR-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Usage {
    /// Files with a mark.
    pub marks: u64,
    /// Files whose base text is kept.
    pub bases: u64,
    /// Bytes of base text.
    pub base_bytes: u64,
    /// Size of `seen.sqlite` on disk.
    pub file_bytes: u64,
}

pub struct SeenStore {
    /// `None` after a forget that could not finish; the next open finishes it. Before `dir`:
    /// closed while the folder is still held.
    conn: Option<Connection>,
    dir: StateDir,
    limits: Limits,
}

/// How a store is opened; tests make each part fail.
struct Opening<'a> {
    /// Makes one file private (`make_private`).
    protect: &'a dyn Fn(&Path) -> io::Result<()>,
    /// Run after each step: `protected` (nothing opened yet), `opened` (a WAL is already back in
    /// the database), `validated`, `migrating` (written, not committed) and `migrated`. An error
    /// stops the opening there, as a failure or a crash would.
    step: &'a mut dyn FnMut(&str) -> io::Result<()>,
}

impl SeenStore {
    /// Opens or creates the store in `dir`. A forget cut short is finished first. A damaged
    /// database or one of an unknown version is removed and created empty, and reported
    /// (USR-05).
    ///
    /// Before any of it, the database and every file that may be next to it (journal, WAL, its
    /// index, the marker of a forget) are made private: `0600`, on Windows the owner-only list
    /// after judging what each had. If one cannot be, the error is returned and all of them keep
    /// their bytes: not opened, migrated or removed (USR-04, WIN-03).
    ///
    /// Any other failure to open, check or bring up to date an existing database (locked, no
    /// permission, disk full, an I/O error) is returned too and loses nothing: the upgrade is one
    /// transaction, tried again by the next open.
    pub fn open(
        dir: &StateDir,
        limits: Limits,
    ) -> Result<(Self, Option<Recreated>), UserStateError> {
        Self::open_with(
            dir,
            limits,
            Opening {
                protect: &make_private,
                step: &mut |_| Ok(()),
            },
        )
    }

    fn open_with(
        dir: &StateDir,
        limits: Limits,
        opening: Opening<'_>,
    ) -> Result<(Self, Option<Recreated>), UserStateError> {
        let mut store = Self::closed(dir, limits, opening.protect)?;
        (opening.step)("protected").map_err(io_err)?;
        if store.marker().exists() {
            store.finish_forget(&mut |_| Ok(()))?;
        }
        let mut recreated = None;
        if store.conn.is_none() && store.path().exists() {
            store.conn = connect_existing(&store.path(), opening.step)?;
            if store.conn.is_none() {
                store.remove_files(&mut |_| Ok(())).map_err(io_err)?;
                recreated = Some(Recreated { file: FILE });
            }
        }
        if store.conn.is_none() {
            store.conn = Some(store.create()?);
        }
        Ok((store, recreated))
    }

    /// "Esquecer o que vi" for a store that [`Self::open`] could not open: what is on disk is
    /// removed without being read and an empty store takes its place (USR-06). Refused, with
    /// every file as it was, when one of them cannot be made private.
    pub fn open_forgotten(dir: &StateDir, limits: Limits) -> Result<Self, UserStateError> {
        let mut store = Self::closed(dir, limits, &make_private)?;
        store.forget()?;
        Ok(store)
    }

    /// [`Self::open`], running `step` after each step of it.
    #[cfg(all(test, windows))]
    pub(super) fn open_watched(
        dir: &StateDir,
        step: &mut dyn FnMut(&str) -> io::Result<()>,
    ) -> Result<(Self, Option<Recreated>), UserStateError> {
        let protect = &make_private;
        Self::open_with(dir, Limits::default(), Opening { protect, step })
    }

    /// The store with its files made private and none of them opened.
    fn closed(
        dir: &StateDir,
        limits: Limits,
        protect: &dyn Fn(&Path) -> io::Result<()>,
    ) -> Result<Self, UserStateError> {
        dir.verify()?;
        let store = Self {
            conn: None,
            dir: dir.clone(),
            limits,
        };
        let companions = COMPANIONS.map(|suffix| store.companion(suffix));
        for path in [store.path(), store.marker()].iter().chain(&companions) {
            match protect(path) {
                // Most are not there most of the time.
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                done => done.map_err(io_err)?,
            }
        }
        Ok(store)
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join(FILE)
    }

    pub fn limits(&self) -> Limits {
        self.limits
    }

    fn marker(&self) -> PathBuf {
        self.dir.join(MARKER)
    }

    /// The forget under way started before the first scan ran.
    fn marker_pending(&self) -> bool {
        fs::read(self.marker()).is_ok_and(|m| m == MARKER_PENDING.as_bytes())
    }

    fn companion(&self, suffix: &str) -> PathBuf {
        self.dir.join(format!("{FILE}{suffix}"))
    }

    fn conn(&self) -> Result<&Connection, UserStateError> {
        self.conn.as_ref().ok_or(UserStateError {
            file: FILE,
            failure: Failure::Other,
            identity: None,
            op: Op::Write,
        })
    }

    fn create(&self) -> Result<Connection, UserStateError> {
        let path = self.path();
        // A journal left without its database would be played back into the new one.
        for suffix in COMPANIONS {
            remove_if_present(&self.companion(suffix)).map_err(io_err)?;
        }
        create_private(&path).map_err(io_err)?;
        let sql = |e: rusqlite::Error| UserStateError::from_sql(FILE, &e);
        let conn = Connection::open(&path).map_err(sql)?;
        configure(&conn).map_err(sql)?;
        conn.execute_batch(&format!(
            "BEGIN; {SCHEMA} PRAGMA user_version = {VERSION}; COMMIT;"
        ))
        .map_err(sql)?;
        Ok(conn)
    }

    /// The mark of `identity`, if any.
    pub fn get(&self, identity: &str) -> Result<Option<SeenEntry>, UserStateError> {
        self.conn()
            .map_err(UserStateError::reading)?
            .query_row(
                "SELECT hash, seen_at, base, missing FROM seen WHERE identity = ?1",
                [identity],
                |r| {
                    let base: Option<String> = r.get(2)?;
                    let missing: Option<String> = r.get(3)?;
                    Ok(SeenEntry {
                        missing: base
                            .is_none()
                            .then(|| NoBase::from_code(missing.as_deref())),
                        hash: r.get(0)?,
                        seen_at: r.get(1)?,
                        base,
                    })
                },
            )
            .optional()
            .map_err(|e| UserStateError::from_sql(FILE, &e).about(identity).reading())
    }

    /// The marks of `identities` without their texts, in the same order (`None` where there
    /// is none). One prepared statement for all: the cost of the A3c badges (TEC-10).
    pub fn marks(&self, identities: &[String]) -> Result<Vec<Option<MarkInfo>>, UserStateError> {
        let conn = self.conn().map_err(UserStateError::reading)?;
        let fail = |e: rusqlite::Error| UserStateError::from_sql(FILE, &e).reading();
        let mut stmt = conn
            .prepare_cached(
                "SELECT hash, seen_at, base IS NOT NULL, missing FROM seen WHERE identity = ?1",
            )
            .map_err(fail)?;
        identities
            .iter()
            .map(|identity| {
                stmt.query_row([identity], |r| {
                    let kept: bool = r.get(2)?;
                    let missing: Option<String> = r.get(3)?;
                    Ok(MarkInfo {
                        hash: r.get(0)?,
                        seen_at: r.get(1)?,
                        missing: (!kept).then(|| NoBase::from_code(missing.as_deref())),
                    })
                })
                .optional()
                .map_err(|e| UserStateError::from_sql(FILE, &e).about(identity).reading())
            })
            .collect()
    }

    /// Marks `identity` as seen at `hash`, keeping `base` as the text of the next diff when it
    /// fits the limits, then drops the oldest bases over the budget. All in one transaction:
    /// a failure (disk full, no permission) leaves the store as it was (USR-08). `base` is
    /// `None` when the version shown is not text.
    pub fn mark(
        &mut self,
        identity: &str,
        hash: &str,
        base: Option<&str>,
        seen_at: i64,
    ) -> Result<Mark, UserStateError> {
        let limits = self.limits;
        let fail = |e: rusqlite::Error| UserStateError::from_sql(FILE, &e).about(identity);
        let conn = self.conn.as_mut().ok_or(UserStateError {
            file: FILE,
            failure: Failure::Other,
            identity: Some(identity.to_owned()),
            op: Op::Write,
        })?;
        let kept = base.filter(|b| b.len() as u64 <= limits.max_file_bytes);
        let missing = match (base, kept) {
            (_, Some(_)) => None,
            (Some(_), None) => Some(NoBase::TooLarge),
            (None, _) => Some(NoBase::NotText),
        };
        let tx = conn.transaction().map_err(fail)?;
        tx.execute(
            "INSERT INTO seen (identity, hash, seen_at, base, base_len, missing)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (identity) DO UPDATE SET hash = excluded.hash,
                 seen_at = excluded.seen_at, base = excluded.base, base_len = excluded.base_len,
                 missing = excluded.missing",
            params![
                identity,
                hash,
                seen_at,
                kept,
                kept.map_or(0, |b| b.len() as i64),
                missing.map(NoBase::code)
            ],
        )
        .map_err(fail)?;
        let evicted = evict(&tx, limits.budget_bytes).map_err(fail)?;
        tx.commit().map_err(fail)?;
        Ok(Mark {
            base_kept: kept.is_some() && !evicted.iter().any(|e| e == identity),
            evicted: evicted.len(),
        })
    }

    /// Fixes the fingerprint of each file not marked yet, with no text (it was never shown).
    /// Returns how many marks were added.
    pub fn mark_first_seen(
        &mut self,
        files: &[(&str, &str)],
        seen_at: i64,
    ) -> Result<usize, UserStateError> {
        let fail = |e: rusqlite::Error| UserStateError::from_sql(FILE, &e);
        let tx = self.write_conn()?.transaction().map_err(fail)?;
        let added = insert_unshown(&tx, files, seen_at).map_err(fail)?;
        tx.commit().map_err(fail)?;
        Ok(added)
    }

    /// Whether the first scan already pinned what it found (USR-02). A store created empty (new
    /// or started over) has not; one from before the flag existed has.
    pub fn first_scan_done(&self) -> Result<bool, UserStateError> {
        is_done(self.conn().map_err(UserStateError::reading)?)
            .map_err(|e| UserStateError::from_sql(FILE, &e).reading())
    }

    /// The first scan (USR-02): `mark_first_seen` and the record that it ran, in one
    /// transaction. `None`, writing nothing, when it already ran.
    pub fn first_scan(
        &mut self,
        files: &[(&str, &str)],
        seen_at: i64,
    ) -> Result<Option<usize>, UserStateError> {
        let fail = |e: rusqlite::Error| UserStateError::from_sql(FILE, &e);
        let tx = self.write_conn()?.transaction().map_err(fail)?;
        if is_done(&tx).map_err(fail)? {
            return Ok(None);
        }
        let added = insert_unshown(&tx, files, seen_at).map_err(fail)?;
        set_done(&tx).map_err(fail)?;
        tx.commit().map_err(fail)?;
        Ok(Some(added))
    }

    fn write_conn(&mut self) -> Result<&mut Connection, UserStateError> {
        self.conn.as_mut().ok_or(UserStateError {
            file: FILE,
            failure: Failure::Other,
            identity: None,
            op: Op::Write,
        })
    }

    /// Removes the mark of `identity` ("Marcar como não visto"). Whether there was one.
    pub fn unmark(&mut self, identity: &str) -> Result<bool, UserStateError> {
        let removed = self
            .conn()?
            .execute("DELETE FROM seen WHERE identity = ?1", [identity])
            .map_err(|e| UserStateError::from_sql(FILE, &e).about(identity))?;
        Ok(removed > 0)
    }

    /// The marks of `identities`, in the same order (`None` where there is none).
    pub fn entries(&self, identities: &[String]) -> Result<Vec<Option<SeenEntry>>, UserStateError> {
        identities.iter().map(|i| self.get(i)).collect()
    }

    /// Sets (`Some`) or removes (`None`) the mark of each identity, all in one transaction:
    /// a failure leaves every mark as it was (SEEN-07, SEEN-08). A base over the per-file limit
    /// is dropped and the budget is applied as in `mark`.
    pub fn apply(&mut self, changes: &[(String, Option<SeenEntry>)]) -> Result<(), UserStateError> {
        let limits = self.limits;
        let fail = |e: rusqlite::Error| UserStateError::from_sql(FILE, &e);
        let conn = self.conn.as_mut().ok_or(UserStateError {
            file: FILE,
            failure: Failure::Other,
            identity: None,
            op: Op::Write,
        })?;
        let tx = conn.transaction().map_err(fail)?;
        for (identity, entry) in changes {
            let about = |e: rusqlite::Error| UserStateError::from_sql(FILE, &e).about(identity);
            match entry {
                None => {
                    tx.execute("DELETE FROM seen WHERE identity = ?1", [identity])
                        .map_err(about)?;
                }
                Some(entry) => {
                    let kept = entry
                        .base
                        .as_deref()
                        .filter(|b| b.len() as u64 <= limits.max_file_bytes);
                    let missing = if entry.base.is_some() && kept.is_none() {
                        Some(NoBase::TooLarge)
                    } else {
                        NoBase::of(kept, entry.missing)
                    };
                    tx.execute(
                        "INSERT INTO seen (identity, hash, seen_at, base, base_len, missing)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                         ON CONFLICT (identity) DO UPDATE SET hash = excluded.hash,
                             seen_at = excluded.seen_at, base = excluded.base,
                             base_len = excluded.base_len, missing = excluded.missing",
                        params![
                            identity,
                            entry.hash,
                            entry.seen_at,
                            kept,
                            kept.map_or(0, |b| b.len() as i64),
                            missing.map(NoBase::code)
                        ],
                    )
                    .map_err(about)?;
                }
            }
        }
        evict(&tx, limits.budget_bytes).map_err(fail)?;
        tx.commit().map_err(fail)
    }

    pub fn usage(&self) -> Result<Usage, UserStateError> {
        let (marks, bases, base_bytes) = self
            .conn()
            .map_err(UserStateError::reading)?
            .query_row(
                "SELECT COUNT(*), COUNT(base), COALESCE(SUM(base_len), 0) FROM seen",
                [],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                    ))
                },
            )
            .map_err(|e| UserStateError::from_sql(FILE, &e).reading())?;
        Ok(Usage {
            marks: marks as u64,
            bases: bases as u64,
            base_bytes: base_bytes as u64,
            file_bytes: fs::metadata(self.path()).map_or(0, |m| m.len()),
        })
    }

    /// Makes the next write that grows the database fail as a full disk would (tests).
    #[cfg(test)]
    pub(crate) fn fill_disk(&self) {
        let conn = self.conn().unwrap();
        let pages: i64 = conn
            .pragma_query_value(None, "page_count", |r| r.get(0))
            .unwrap();
        conn.pragma_update(None, "max_page_count", pages).unwrap();
    }

    /// "Esquecer o que vi" (USR-06, USR-07): closes the database, removes it with its journal
    /// and creates it empty. A marker written first makes the next open finish a forget that
    /// was cut short, so no earlier version stays readable.
    pub fn forget(&mut self) -> Result<(), UserStateError> {
        self.forget_with(&mut |_| Ok(()))
    }

    /// `forget` with a hook run at each step (`closed`, `journal`, `database`); an error from
    /// the hook stops the forget there, as a crash would.
    pub(crate) fn forget_with(
        &mut self,
        hook: &mut dyn FnMut(&str) -> io::Result<()>,
    ) -> Result<(), UserStateError> {
        // A forget keeps whether the first scan ran (USR-02): it forgets marks, not the install.
        let marker = self.marker();
        let done = match &self.conn {
            Some(c) => is_done(c).unwrap_or(true),
            // Closed by a forget cut short: its marker says.
            None => !self.marker_pending(),
        };
        let mut file = match create_private(&marker) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                OpenOptions::new().write(true).truncate(true).open(&marker)
            }
            other => other,
        }
        .map_err(io_err)?;
        if !done {
            file.write_all(MARKER_PENDING.as_bytes()).map_err(io_err)?;
        }
        file.sync_all().map_err(io_err)?;
        drop(file);
        sync_dir(&self.dir).map_err(io_err)?;
        self.finish_forget(hook)
    }

    fn finish_forget(
        &mut self,
        hook: &mut dyn FnMut(&str) -> io::Result<()>,
    ) -> Result<(), UserStateError> {
        let pending = self.marker_pending();
        self.conn = None; // closes the database
        hook("closed").map_err(io_err)?;
        self.remove_files(hook).map_err(io_err)?;
        sync_dir(&self.dir).map_err(io_err)?;
        let conn = self.create()?;
        if !pending {
            set_done(&conn).map_err(|e| UserStateError::from_sql(FILE, &e))?;
        }
        self.conn = Some(conn);
        remove_if_present(&self.marker()).map_err(io_err)?;
        sync_dir(&self.dir).map_err(io_err)
    }

    /// The journal (and any WAL) first, then the database.
    fn remove_files(&self, hook: &mut dyn FnMut(&str) -> io::Result<()>) -> io::Result<()> {
        for suffix in COMPANIONS {
            remove_if_present(&self.companion(suffix))?;
        }
        hook("journal")?;
        remove_if_present(&self.path())?;
        hook("database")
    }
}

fn io_err(e: io::Error) -> UserStateError {
    UserStateError::from_io(FILE, &e)
}

fn configure(conn: &Connection) -> rusqlite::Result<()> {
    conn.pragma_update(None, "secure_delete", "ON")?;
    conn.pragma_update(None, "temp_store", "MEMORY")?;
    let mode: String =
        conn.pragma_update_and_check(None, "journal_mode", "DELETE", |r| r.get(0))?;
    if !mode.eq_ignore_ascii_case("delete") {
        return Err(rusqlite::Error::InvalidQuery);
    }
    conn.pragma_update(None, "synchronous", "FULL")
}

/// An existing database, brought up to date, or `None` when it is damaged, of another version or
/// not a database at all. Any other failure is an error: the database may be good, so it is
/// kept. The caller has made it private already (`SeenStore::closed`).
fn connect_existing(
    path: &Path,
    step: &mut dyn FnMut(&str) -> io::Result<()>,
) -> Result<Option<Connection>, UserStateError> {
    let Some((mut conn, version)) = undamaged(connect(path))? else {
        return Ok(None);
    };
    step("opened").map_err(io_err)?;
    if undamaged(is_sound(&conn, version))? != Some(true) {
        return Ok(None);
    }
    step("validated").map_err(io_err)?;
    if version < VERSION {
        migrate(&mut conn, step)?;
        step("migrated").map_err(io_err)?;
    }
    Ok(Some(conn))
}

/// `None` for what SQLite says is damaged or not a database; its other failures (locked, no
/// permission, an I/O error) say nothing about what the file holds.
fn undamaged<T>(result: rusqlite::Result<T>) -> Result<Option<T>, UserStateError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(e) => match e.sqlite_error_code() {
            Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) => Ok(None),
            _ => Err(UserStateError::from_sql(FILE, &e)),
        },
    }
}

/// Opens the database and reads its version. Leaving the WAL mode of an older one puts what
/// only the WAL held in the database and removes the WAL.
fn connect(path: &Path) -> rusqlite::Result<(Connection, i64)> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    configure(&conn)?;
    let version = version_of(&conn)?;
    Ok((conn, version))
}

fn version_of(conn: &Connection) -> rusqlite::Result<i64> {
    conn.pragma_query_value(None, "user_version", |r| r.get(0))
}

/// Whether the database is whole and has the tables of `version`, one this app knows.
fn is_sound(conn: &Connection, version: i64) -> rusqlite::Result<bool> {
    if !(1..=VERSION).contains(&version) {
        return Ok(false);
    }
    let check: String = conn.pragma_query_value(None, "integrity_check", |r| r.get(0))?;
    if check != "ok" {
        return Ok(false);
    }
    let mut columns = vec![
        ("seen", "identity"),
        ("seen", "hash"),
        ("seen", "seen_at"),
        ("seen", "base"),
        ("seen", "base_len"),
    ];
    if version >= 2 {
        columns.push(("seen", "missing"));
    }
    if version >= 3 {
        columns.extend([("meta", "key"), ("meta", "value")]);
    }
    let mut find = conn.prepare("SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2")?;
    for (table, column) in columns {
        if !find.exists([table, column])? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Brings a store of version 1 or 2 up to date in one transaction: cut short anywhere, the
/// database is still of its version, with every mark, and the next open does it again.
///
/// The marks stay; the bases dropped so far get the reason `Unknown` (from 1). A store from
/// before the first scan was recorded had its first scan: an upgrade never counts every file as
/// seen (USR-02).
fn migrate(
    conn: &mut Connection,
    step: &mut dyn FnMut(&str) -> io::Result<()>,
) -> Result<(), UserStateError> {
    let fail = |e: rusqlite::Error| UserStateError::from_sql(FILE, &e);
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(fail)?;
    // Read again, now that no one else can write: another instance may have just done it.
    let version = version_of(&tx).map_err(fail)?;
    if version == 1 {
        tx.execute_batch("ALTER TABLE seen ADD COLUMN missing TEXT;")
            .map_err(fail)?;
    }
    if version < VERSION {
        tx.execute_batch(&format!(
            "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO meta (key, value) VALUES ('{FIRST_SCAN_DONE}', '1');
             PRAGMA user_version = {VERSION};"
        ))
        .map_err(fail)?;
    }
    step("migrating").map_err(io_err)?;
    tx.commit().map_err(fail)
}

/// Marks each file not marked yet at its fingerprint, with no text ("never shown").
fn insert_unshown(
    conn: &Connection,
    files: &[(&str, &str)],
    seen_at: i64,
) -> rusqlite::Result<usize> {
    let mut insert = conn.prepare(
        "INSERT OR IGNORE INTO seen (identity, hash, seen_at, base, base_len, missing)
         VALUES (?1, ?2, ?3, NULL, 0, 'unshown')",
    )?;
    let mut added = 0;
    for (identity, hash) in files {
        added += insert.execute(params![identity, hash, seen_at])?;
    }
    Ok(added)
}

fn is_done(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT 1 FROM meta WHERE key = ?1",
        [FIRST_SCAN_DONE],
        |_| Ok(()),
    )
    .optional()
    .map(|r| r.is_some())
}

fn set_done(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO meta (key, value) VALUES (?1, '1')",
        [FIRST_SCAN_DONE],
    )
    .map(|_| ())
}

/// Drops the bases with the oldest `seen_at` until the texts fit `budget`; their marks stay.
fn evict(tx: &Transaction<'_>, budget: u64) -> rusqlite::Result<Vec<String>> {
    let total: i64 = tx.query_row("SELECT COALESCE(SUM(base_len), 0) FROM seen", [], |r| {
        r.get(0)
    })?;
    let mut over = total - i64::try_from(budget).unwrap_or(i64::MAX);
    if over <= 0 {
        return Ok(vec![]);
    }
    let oldest: Vec<(String, i64)> = tx
        .prepare(
            "SELECT identity, base_len FROM seen WHERE base IS NOT NULL
             ORDER BY seen_at ASC, identity ASC",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut dropped = vec![];
    for (identity, len) in oldest {
        if over <= 0 {
            break;
        }
        over -= len;
        dropped.push(identity);
    }
    for identity in &dropped {
        tx.execute(
            "UPDATE seen SET base = NULL, base_len = 0, missing = 'evicted' WHERE identity = ?1",
            [identity],
        )?;
    }
    Ok(dropped)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::userstate::ensure_dir;

    /// Text no file of the store, log or error may show once forgotten or failed.
    const SECRET: &str = "BASE-SECRETA-7f3a";

    fn fresh() -> (tempfile::TempDir, StateDir) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = ensure_dir(&tmp.path().join("user-state")).unwrap();
        (tmp, dir)
    }

    fn open(dir: &StateDir) -> (SeenStore, Option<Recreated>) {
        SeenStore::open(dir, Limits::default()).unwrap()
    }

    /// Every file of the folder, read as bytes, holds no `needle`.
    fn nothing_holds(dir: &Path, needle: &str) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let bytes = fs::read(&path).unwrap();
            assert!(
                !bytes.windows(needle.len()).any(|w| w == needle.as_bytes()),
                "{} still holds the text",
                path.display()
            );
        }
    }

    #[test]
    fn marks_keep_the_fingerprint_and_the_text_of_the_version_seen() {
        let (_tmp, dir) = fresh();
        let (mut s, recreated) = open(&dir);
        assert_eq!(recreated, None);
        let m = s.mark("acme/a/spec.md", "h1", Some("v1"), 10).unwrap();
        assert_eq!(
            m,
            Mark {
                base_kept: true,
                evicted: 0
            }
        );
        s.mark("acme/a/spec.md", "h2", Some("v2"), 20).unwrap();
        drop(s);
        let (s, _) = open(&dir);
        assert_eq!(
            s.get("acme/a/spec.md").unwrap(),
            Some(SeenEntry {
                hash: "h2".into(),
                seen_at: 20,
                base: Some("v2".into()),
                missing: None
            })
        );
        assert_eq!(s.get("acme/a/tasks.md").unwrap(), None);
    }

    #[test]
    fn the_store_runs_with_secure_delete_and_a_delete_journal() {
        let (_tmp, dir) = fresh();
        let (s, _) = open(&dir);
        let conn = s.conn().unwrap();
        let secure: i64 = conn
            .pragma_query_value(None, "secure_delete", |r| r.get(0))
            .unwrap();
        let mode: String = conn
            .pragma_query_value(None, "journal_mode", |r| r.get(0))
            .unwrap();
        // 2 is MEMORY: no temporary file outside the private folder (WIN-03).
        let temp: i64 = conn
            .pragma_query_value(None, "temp_store", |r| r.get(0))
            .unwrap();
        assert_eq!((secure, mode.as_str(), temp), (1, "delete", 2));
    }

    #[test]
    fn a_file_over_the_limit_keeps_only_its_fingerprint() {
        let (_tmp, dir) = fresh();
        let limits = Limits {
            max_file_bytes: 10,
            budget_bytes: 100,
        };
        let (mut s, _) = SeenStore::open(&dir, limits).unwrap();
        let m = s.mark("big.md", "h", Some("0123456789A"), 1).unwrap();
        assert!(!m.base_kept);
        assert_eq!(s.get("big.md").unwrap().unwrap().base, None);
        assert!(
            s.mark("fits.md", "h", Some("0123456789"), 1)
                .unwrap()
                .base_kept
        );
    }

    #[test]
    fn over_the_budget_the_oldest_bases_go_and_their_marks_stay() {
        let (_tmp, dir) = fresh();
        let limits = Limits {
            max_file_bytes: 10,
            budget_bytes: 25,
        };
        let (mut s, _) = SeenStore::open(&dir, limits).unwrap();
        s.mark("a.md", "ha", Some("aaaaaaaaaa"), 1).unwrap();
        s.mark("b.md", "hb", Some("bbbbbbbbbb"), 2).unwrap();
        let m = s.mark("c.md", "hc", Some("cccccccccc"), 3).unwrap();
        assert_eq!(
            m,
            Mark {
                base_kept: true,
                evicted: 1
            }
        );
        let a = s.get("a.md").unwrap().unwrap();
        assert_eq!((a.hash.as_str(), a.base), ("ha", None));
        assert!(s.get("b.md").unwrap().unwrap().base.is_some());
        let u = s.usage().unwrap();
        assert_eq!((u.marks, u.bases, u.base_bytes), (3, 2, 20));
        // Seeing a again makes b the oldest.
        s.mark("a.md", "ha", Some("aaaaaaaaaa"), 4).unwrap();
        assert_eq!(s.get("b.md").unwrap().unwrap().base, None);
    }

    #[test]
    fn chg_04_a_mark_without_text_keeps_why() {
        let (_tmp, dir) = fresh();
        let limits = Limits {
            max_file_bytes: 10,
            budget_bytes: 15,
        };
        let (mut s, _) = SeenStore::open(&dir, limits).unwrap();
        let why = |s: &SeenStore, id: &str| s.get(id).unwrap().unwrap().missing;
        s.mark("large.md", "h", Some("0123456789A"), 1).unwrap();
        s.mark("binary.md", "h", None, 1).unwrap();
        s.mark_first_seen(&[("unshown.md", "h")], 1).unwrap();
        s.mark("old.md", "h", Some("aaaaaaaaaa"), 2).unwrap();
        s.mark("new.md", "h", Some("bbbbbbbbbb"), 3).unwrap();
        assert_eq!(why(&s, "large.md"), Some(NoBase::TooLarge));
        assert_eq!(why(&s, "binary.md"), Some(NoBase::NotText));
        assert_eq!(why(&s, "unshown.md"), Some(NoBase::Unshown));
        assert_eq!(why(&s, "old.md"), Some(NoBase::Evicted));
        assert_eq!(why(&s, "new.md"), None);
        // "Marcar tudo como visto" writes no text: never shown. Its undo puts the reason back.
        let fixed = SeenEntry {
            hash: "h2".into(),
            seen_at: 4,
            base: None,
            missing: None,
        };
        s.apply(&[("new.md".into(), Some(fixed))]).unwrap();
        assert_eq!(why(&s, "new.md"), Some(NoBase::Unshown));
        let evicted = s.get("old.md").unwrap();
        s.apply(&[("old.md".into(), None)]).unwrap();
        s.apply(&[("old.md".into(), evicted)]).unwrap();
        assert_eq!(why(&s, "old.md"), Some(NoBase::Evicted));
        // The light read says the same, without the texts.
        let ids = [
            "new.md".to_owned(),
            "none.md".to_owned(),
            "large.md".to_owned(),
        ];
        let marks = s.marks(&ids).unwrap();
        assert_eq!(marks[0].as_ref().unwrap().hash, "h2");
        assert_eq!(marks[1], None);
        assert_eq!(marks[2].as_ref().unwrap().missing, Some(NoBase::TooLarge));
    }

    #[test]
    fn a_version_1_store_is_brought_up_to_date_and_keeps_its_marks() {
        let (_tmp, dir) = fresh();
        {
            let conn = Connection::open(dir.join(FILE)).unwrap();
            conn.execute_batch(
                "CREATE TABLE seen (identity TEXT PRIMARY KEY, hash TEXT NOT NULL,
                     seen_at INTEGER NOT NULL, base TEXT, base_len INTEGER NOT NULL DEFAULT 0);
                 INSERT INTO seen VALUES ('a.md', 'ha', 1, 'texto', 5), ('b.md', 'hb', 2, NULL, 0);
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        }
        let (s, recreated) = open(&dir);
        assert_eq!(recreated, None);
        let a = s.get("a.md").unwrap().unwrap();
        assert_eq!((a.base.as_deref(), a.missing), (Some("texto"), None));
        assert_eq!(
            s.get("b.md").unwrap().unwrap().missing,
            Some(NoBase::Unknown)
        );
        drop(s);
        let (s, recreated) = open(&dir);
        assert_eq!(recreated, None);
        assert_eq!(s.usage().unwrap().marks, 2);
        // It had its first scan: the upgrade marks nothing (USR-02).
        assert!(s.first_scan_done().unwrap());
    }

    #[test]
    fn a_database_that_cannot_be_made_private_is_left_untouched_and_not_opened() {
        // USR-04: the error of the protection is returned before any connection, and the
        // database (here of version 1, which an open would migrate) keeps every byte; nothing
        // is removed or made next to it.
        let (_tmp, dir) = fresh();
        {
            let conn = Connection::open(dir.join(FILE)).unwrap();
            conn.execute_batch(
                "CREATE TABLE seen (identity TEXT PRIMARY KEY, hash TEXT NOT NULL,
                     seen_at INTEGER NOT NULL, base TEXT, base_len INTEGER NOT NULL DEFAULT 0);
                 INSERT INTO seen VALUES ('a.md', 'ha', 1, 'texto', 5);
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        }
        let before = contents(&dir);
        let refuse = |_: &Path| -> io::Result<()> {
            Err(io::Error::new(io::ErrorKind::PermissionDenied, "refused"))
        };
        let err = open_stopped(&dir, &refuse, &mut |_| Ok(()));
        assert_eq!(err.failure, Failure::Denied);
        assert_eq!(err.code(), "user_state_denied");
        assert_eq!(contents(&dir), before);
        // Once it can be made private, it opens as before, with its marks.
        let (s, recreated) = open(&dir);
        assert_eq!(recreated, None);
        assert_eq!(s.usage().unwrap().marks, 1);
    }

    /// Every file of the folder with its bytes.
    pub(in crate::userstate) fn contents(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let mut files: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                let name = entry.file_name().to_string_lossy().into_owned();
                (name, fs::read(entry.path()).unwrap())
            })
            .collect();
        files.sort();
        files
    }

    /// Opens with parts of the opening replaced, and expects the error they cause.
    fn open_stopped(
        dir: &StateDir,
        protect: &dyn Fn(&Path) -> io::Result<()>,
        step: &mut dyn FnMut(&str) -> io::Result<()>,
    ) -> UserStateError {
        SeenStore::open_with(dir, Limits::default(), Opening { protect, step })
            .map(|_| ())
            .unwrap_err()
    }

    /// Puts in `dir` the `seen.sqlite` of an older version left in WAL mode by an app that did
    /// not close it: the mark of `a.md` is in the database, and that of `b.md`, whose base is
    /// [`SECRET`], is in a committed transaction that only the WAL holds.
    pub(in crate::userstate) fn legacy_in_wal(dir: &Path, version: i64) {
        let source = tempfile::tempdir().unwrap();
        let path = source.path().join(FILE);
        let conn = Connection::open(&path).unwrap();
        let mode: String = conn
            .pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
        let (column, none) = if version == 1 {
            ("", "")
        } else {
            (", missing TEXT", ", NULL")
        };
        conn.execute_batch(&format!(
            "PRAGMA wal_autocheckpoint = 0;
             CREATE TABLE seen (identity TEXT PRIMARY KEY, hash TEXT NOT NULL,
                 seen_at INTEGER NOT NULL, base TEXT, base_len INTEGER NOT NULL DEFAULT 0{column});
             INSERT INTO seen VALUES ('a.md', 'ha', 1, 'texto', 5{none});
             PRAGMA user_version = {version};
             PRAGMA wal_checkpoint(TRUNCATE);
             INSERT INTO seen VALUES ('b.md', 'hb', 2, '{SECRET}', {}{none});",
            SECRET.len()
        ))
        .unwrap();
        // Copied while it is open: closing it would put the WAL back in the database.
        let wal = format!("{FILE}-wal");
        fs::copy(&path, dir.join(FILE)).unwrap();
        fs::copy(source.path().join(&wal), dir.join(&wal)).unwrap();
        let holds = |name: &str| {
            let bytes = fs::read(dir.join(name)).unwrap();
            bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes())
        };
        assert!(!holds(FILE) && holds(&wal), "only the WAL has the mark");
    }

    /// The store of [`legacy_in_wal`] opens up to date with both marks and their texts.
    pub(in crate::userstate) fn has_both_marks(dir: &StateDir) {
        let (s, recreated) = open(dir);
        assert_eq!(recreated, None);
        let base = |id: &str| s.get(id).unwrap().unwrap().base;
        assert_eq!(base("a.md").as_deref(), Some("texto"));
        assert_eq!(base("b.md").as_deref(), Some(SECRET));
        assert_eq!(s.usage().unwrap().marks, 2);
        assert!(s.first_scan_done().unwrap());
        assert_eq!(version_of(s.conn().unwrap()).unwrap(), VERSION);
    }

    #[test]
    fn win_03_a_transaction_only_the_wal_held_survives_the_upgrade_and_a_restart() {
        for version in [1, 2] {
            let (_tmp, dir) = fresh();
            legacy_in_wal(&dir, version);
            has_both_marks(&dir);
            // In the database by now: nothing is left next to it.
            let names: Vec<_> = contents(&dir).into_iter().map(|(name, _)| name).collect();
            assert_eq!(names, [FILE], "from {version}");
            has_both_marks(&dir);
        }
    }

    #[test]
    fn win_03_every_file_is_made_private_before_any_is_opened_or_removed() {
        // Also before a forget cut short is finished, which removes them.
        for forgetting in [false, true] {
            let (_tmp, dir) = fresh();
            legacy_in_wal(&dir, 2);
            for suffix in ["-shm", "-journal"] {
                fs::write(dir.join(format!("{FILE}{suffix}")), "left behind").unwrap();
            }
            if forgetting {
                fs::write(dir.join(MARKER), "").unwrap();
            }
            let before = contents(&dir);
            #[cfg(unix)]
            for (name, _) in &before {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(dir.join(name), fs::Permissions::from_mode(0o644)).unwrap();
            }
            let protected = std::cell::RefCell::new(vec![]);
            let protect = |path: &Path| {
                make_private(path)?;
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                protected.borrow_mut().push(name);
                Ok(())
            };
            let mut stop = |step: &str| {
                assert_eq!(step, "protected");
                Err(io::Error::other("stop"))
            };
            open_stopped(&dir, &protect, &mut stop);
            let mut protected = protected.into_inner();
            protected.sort();
            let names: Vec<_> = before.iter().map(|(name, _)| name.clone()).collect();
            assert_eq!(protected, names);
            assert_eq!(names.len(), 4 + usize::from(forgetting));
            assert_eq!(contents(&dir), before);
            #[cfg(unix)]
            for name in &names {
                use std::os::unix::fs::PermissionsExt;
                let mode = fs::metadata(dir.join(name)).unwrap().permissions().mode();
                assert_eq!(mode & 0o777, 0o600, "{name}");
            }
        }
    }

    #[test]
    fn win_03_one_file_that_cannot_be_made_private_leaves_all_of_them_as_they_were() {
        let refused = [
            FILE,
            MARKER,
            "seen.sqlite-wal",
            "seen.sqlite-shm",
            "seen.sqlite-journal",
        ];
        for name in refused {
            let (_tmp, dir) = fresh();
            legacy_in_wal(&dir, 2);
            if !dir.join(name).exists() {
                fs::write(dir.join(name), "left behind").unwrap();
            }
            let before = contents(&dir);
            let protect = |path: &Path| {
                if path.file_name().is_some_and(|f| f == name) {
                    return Err(io::Error::from(io::ErrorKind::PermissionDenied));
                }
                make_private(path)
            };
            let err = open_stopped(&dir, &protect, &mut |step| {
                panic!("{name}: went on to {step}");
            });
            assert_eq!(err.failure, Failure::Denied, "{name}");
            // The same files with the same bytes: none opened, removed or made.
            assert_eq!(contents(&dir), before, "{name}");
        }
    }

    #[test]
    fn win_03_an_upgrade_that_fails_or_is_cut_short_is_done_by_the_next_open() {
        for version in [1, 2] {
            for stop in ["protected", "opened", "validated", "migrating", "migrated"] {
                let (_tmp, dir) = fresh();
                legacy_in_wal(&dir, version);
                // What a crash there would leave: the files as they are on disk at that moment.
                let (_crash, crashed) = fresh();
                let mut reached = false;
                let mut step = |now: &str| {
                    if now != stop {
                        return Ok(());
                    }
                    reached = true;
                    for (name, bytes) in contents(&dir) {
                        fs::write(crashed.join(name), bytes)?;
                    }
                    Err(io::Error::from(io::ErrorKind::StorageFull))
                };
                let err = open_stopped(&dir, &make_private, &mut step);
                assert!(reached, "from {version}: {stop}");
                // Reported, not started over.
                assert_eq!(err.failure, Failure::Full);
                has_both_marks(&dir);
                has_both_marks(&dir);
                has_both_marks(&crashed);
            }
        }
    }

    #[test]
    fn win_03_an_upgrade_another_instance_finished_meanwhile_is_not_done_twice() {
        let (_tmp, dir) = fresh();
        legacy_in_wal(&dir, 1);
        let mut step = |now: &str| {
            if now == "validated" {
                has_both_marks(&dir);
            }
            Ok(())
        };
        let opening = Opening {
            protect: &make_private,
            step: &mut step,
        };
        let (s, recreated) = SeenStore::open_with(&dir, Limits::default(), opening).unwrap();
        assert_eq!(recreated, None);
        assert_eq!(s.usage().unwrap().marks, 2);
    }

    #[test]
    fn a_store_that_does_not_open_can_still_be_forgotten() {
        // Neither read nor brought up to date: removed, with the WAL, and created empty.
        let (_tmp, dir) = fresh();
        legacy_in_wal(&dir, 2);
        let s = SeenStore::open_forgotten(&dir, Limits::default()).unwrap();
        assert_eq!(s.usage().unwrap().marks, 0);
        drop(s);
        nothing_holds(&dir, SECRET);
        let (s, recreated) = open(&dir);
        assert_eq!((recreated, s.usage().unwrap().marks), (None, 0));
    }

    #[test]
    fn a_database_with_other_tables_starts_over_empty() {
        for (version, tables) in [
            (1, "CREATE TABLE other (x);"),
            (
                2,
                "CREATE TABLE seen (identity, hash, seen_at, base, base_len);",
            ),
            (
                3,
                "CREATE TABLE seen (identity, hash, seen_at, base, base_len, missing);",
            ),
        ] {
            let (_tmp, dir) = fresh();
            Connection::open(dir.join(FILE))
                .unwrap()
                .execute_batch(&format!("{tables} PRAGMA user_version = {version};"))
                .unwrap();
            let (s, recreated) = open(&dir);
            assert_eq!(recreated, Some(Recreated { file: FILE }), "{version}");
            assert_eq!(s.usage().unwrap().marks, 0);
        }
    }

    #[test]
    fn usr_02_a_version_2_store_is_upgraded_as_already_scanned() {
        for marks in [
            "",
            "INSERT INTO seen VALUES ('a.md', 'ha', 1, NULL, 0, 'unshown');",
        ] {
            let (_tmp, dir) = fresh();
            {
                let conn = Connection::open(dir.join(FILE)).unwrap();
                conn.execute_batch(&format!(
                    "CREATE TABLE seen (identity TEXT PRIMARY KEY, hash TEXT NOT NULL,
                         seen_at INTEGER NOT NULL, base TEXT, base_len INTEGER NOT NULL DEFAULT 0,
                         missing TEXT);
                     {marks} PRAGMA user_version = 2;"
                ))
                .unwrap();
            }
            let (mut s, recreated) = open(&dir);
            assert_eq!(recreated, None, "{marks}");
            assert!(s.first_scan_done().unwrap(), "{marks}");
            assert_eq!(s.first_scan(&[("b.md", "hb")], 2).unwrap(), None);
            assert_eq!(s.get("b.md").unwrap(), None);
            drop(s);
            let (s, recreated) = open(&dir);
            assert_eq!(recreated, None);
            assert!(s.first_scan_done().unwrap());
        }
    }

    #[test]
    fn usr_02_the_first_scan_runs_once_per_new_store_and_survives_a_restart() {
        let (_tmp, dir) = fresh();
        let (s, _) = open(&dir);
        assert!(!s.first_scan_done().unwrap());
        // The app closes before any scan found a file: still waiting at the next start.
        drop(s);
        let (mut s, _) = open(&dir);
        assert!(!s.first_scan_done().unwrap());
        assert_eq!(s.first_scan(&[("a.md", "ha")], 1).unwrap(), Some(1));
        assert_eq!(s.get("a.md").unwrap().unwrap().base, None);
        assert_eq!(s.first_scan(&[("b.md", "hb")], 2).unwrap(), None);
        assert_eq!(s.get("b.md").unwrap(), None);
        drop(s);
        let (s, _) = open(&dir);
        assert!(s.first_scan_done().unwrap());
    }

    #[test]
    fn usr_02_a_forget_keeps_whether_the_first_scan_ran() {
        for done in [false, true] {
            let (_tmp, dir) = fresh();
            let (mut s, _) = open(&dir);
            if done {
                s.first_scan(&[("a.md", "ha")], 1).unwrap();
            }
            s.forget().unwrap();
            assert_eq!(s.first_scan_done().unwrap(), done);
            assert_eq!(s.usage().unwrap().marks, 0);
            // Cut short at each step and finished on the next open.
            for stop in ["closed", "journal", "database"] {
                let mut hook = |step: &str| {
                    if step == stop {
                        return Err(io::Error::other("power cut"));
                    }
                    Ok(())
                };
                assert!(s.forget_with(&mut hook).is_err(), "{stop}");
                // Tried again before a restart.
                if stop == "journal" {
                    assert!(s.forget_with(&mut hook).is_err(), "{stop}");
                }
                drop(s);
                let (again, _) = open(&dir);
                assert_eq!(again.first_scan_done().unwrap(), done, "{done} {stop}");
                s = again;
            }
        }
    }

    #[test]
    fn the_first_scan_fixes_fingerprints_without_text() {
        let (_tmp, dir) = fresh();
        let (mut s, _) = open(&dir);
        s.mark("seen.md", "old", Some("texto visto"), 1).unwrap();
        let added = s
            .mark_first_seen(&[("seen.md", "new"), ("other.md", "h")], 2)
            .unwrap();
        assert_eq!(added, 1);
        // An existing mark is not moved; the new one has no text.
        assert_eq!(s.get("seen.md").unwrap().unwrap().hash, "old");
        assert_eq!(s.get("other.md").unwrap().unwrap().base, None);
        assert!(s.unmark("other.md").unwrap());
        assert_eq!(s.get("other.md").unwrap(), None);
    }

    #[test]
    fn a_damaged_database_or_an_unknown_version_starts_over_empty() {
        // Not a database at all.
        let (_tmp, dir) = fresh();
        fs::write(dir.join(FILE), "isto não é um banco").unwrap();
        let (s, recreated) = open(&dir);
        assert_eq!(recreated, Some(Recreated { file: FILE }));
        assert_eq!(s.usage().unwrap().marks, 0);
        // Started over: the next scan is a first scan again (USR-02).
        assert!(!s.first_scan_done().unwrap());
        assert_eq!(
            recreated.unwrap().to_string(),
            "local state recreated (seen.sqlite)"
        );

        // Another version of the schema.
        let (_tmp, dir) = fresh();
        let (mut s, _) = open(&dir);
        s.mark("a.md", "h", Some(SECRET), 1).unwrap();
        s.conn()
            .unwrap()
            .pragma_update(None, "user_version", 99)
            .unwrap();
        drop(s);
        let (s, recreated) = open(&dir);
        assert!(recreated.is_some());
        assert_eq!(s.get("a.md").unwrap(), None);

        // Cut in half.
        let (_tmp, dir) = fresh();
        let (mut s, _) = open(&dir);
        let filler = "x".repeat(4000);
        for i in 0..40 {
            s.mark(&format!("f{i}.md"), "h", Some(&filler), i).unwrap();
        }
        drop(s);
        let len = fs::metadata(dir.join(FILE)).unwrap().len();
        OpenOptions::new()
            .write(true)
            .open(dir.join(FILE))
            .unwrap()
            .set_len(len / 2)
            .unwrap();
        let (s, recreated) = open(&dir);
        assert!(recreated.is_some());
        assert_eq!(s.usage().unwrap().marks, 0);
    }

    #[test]
    fn forget_leaves_no_earlier_version_readable() {
        let (_tmp, dir) = fresh();
        let (mut s, _) = open(&dir);
        s.mark("a.md", "h", Some(SECRET), 1).unwrap();
        s.forget().unwrap();
        assert_eq!(s.get("a.md").unwrap(), None);
        nothing_holds(&dir, SECRET);
        let names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, [FILE]);
    }

    #[test]
    fn a_forget_cut_short_is_finished_on_the_next_open() {
        for stop in ["closed", "journal", "database"] {
            let (_tmp, dir) = fresh();
            let (mut s, _) = open(&dir);
            s.mark("a.md", "h", Some(SECRET), 1).unwrap();
            let journal = dir.join(format!("{FILE}-journal"));
            let mut hook = |step: &str| {
                if step == "closed" {
                    // A write was under way: its journal holds the earlier pages.
                    fs::write(&journal, format!("journal {SECRET}"))?;
                }
                if step == stop {
                    return Err(io::Error::other("power cut"));
                }
                Ok(())
            };
            assert!(s.forget_with(&mut hook).is_err(), "{stop}");
            drop(s);
            // Restart.
            let (s, recreated) = open(&dir);
            assert_eq!(recreated, None, "{stop}");
            assert_eq!(s.get("a.md").unwrap(), None, "{stop}");
            assert!(!dir.join(MARKER).exists(), "{stop}");
            nothing_holds(&dir, SECRET);
        }
    }

    #[test]
    fn a_failed_read_says_it_could_not_read() {
        let (_tmp, dir) = fresh();
        let (s, _) = open(&dir);
        s.conn().unwrap().execute_batch("DROP TABLE seen").unwrap();
        let err = s.get("a.md").unwrap_err();
        assert_eq!(err.op, Op::Read);
        assert_eq!(err.code(), "user_state_failed");
        assert_eq!(
            err.to_string(),
            "local state: cannot read seen.sqlite for a.md: read failed"
        );
        let err = s.marks(&["a.md".into()]).unwrap_err();
        assert!(
            err.to_string().starts_with("local state: cannot read "),
            "{err}"
        );
        assert!(
            s.usage()
                .unwrap_err()
                .to_string()
                .starts_with("local state: cannot read ")
        );
    }

    #[test]
    fn a_full_disk_keeps_the_last_good_version_and_the_error_carries_no_text() {
        let (_tmp, dir) = fresh();
        let (mut s, _) = open(&dir);
        s.mark("a.md", "h1", Some("primeira"), 1).unwrap();
        let conn = s.conn().unwrap();
        let pages: i64 = conn
            .pragma_query_value(None, "page_count", |r| r.get(0))
            .unwrap();
        conn.pragma_update(None, "max_page_count", pages).unwrap();
        let big = format!("{SECRET}{}", "y".repeat(64 * 1024));
        let err = s.mark("a.md", "h2", Some(&big), 2).unwrap_err();
        assert_eq!(err.failure, Failure::Full);
        assert_eq!(err.code(), "user_state_full");
        assert_eq!(err.identity.as_deref(), Some("a.md"));
        assert_eq!(
            err.to_string(),
            "local state: cannot write seen.sqlite for a.md: disk full"
        );
        for shown in [err.to_string(), format!("{err:?}")] {
            assert!(!shown.contains(SECRET), "{shown}");
        }
        assert_eq!(
            s.get("a.md").unwrap(),
            Some(SeenEntry {
                hash: "h1".into(),
                seen_at: 1,
                base: Some("primeira".into()),
                missing: None
            })
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_database_and_its_journal_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let (_tmp, dir) = fresh();
        let (mut s, _) = open(&dir);
        assert_eq!(mode(&dir.join(FILE)), 0o600);
        // The journal exists while a write is open.
        let conn = s.conn.as_mut().unwrap();
        let tx = conn.transaction().unwrap();
        tx.execute(
            "INSERT INTO seen (identity, hash, seen_at) VALUES ('a.md', 'h', 1)",
            [],
        )
        .unwrap();
        assert_eq!(mode(&dir.join(format!("{FILE}-journal"))), 0o600);
        tx.commit().unwrap();
        // A database made wider by hand is narrowed on open.
        drop(s);
        fs::set_permissions(dir.join(FILE), fs::Permissions::from_mode(0o644)).unwrap();
        let _ = open(&dir);
        assert_eq!(mode(&dir.join(FILE)), 0o600);
    }

    #[cfg(windows)]
    #[test]
    fn the_database_and_its_journal_are_private() {
        // USR-04 on Windows: only the user running the app is in the access list of the
        // database and of the journal SQLite makes next to it.
        use crate::userstate::acl::access_of;
        let only_me = |p: &Path| {
            let access = access_of(p).unwrap();
            assert!(
                access.owner_only && access.entries == 1,
                "{}: {access:?}",
                p.display()
            );
            access
        };
        let (_tmp, dir) = fresh();
        let (mut s, _) = open(&dir);
        assert!(only_me(&dir.join(FILE)).protected);
        let conn = s.conn.as_mut().unwrap();
        let tx = conn.transaction().unwrap();
        tx.execute(
            "INSERT INTO seen (identity, hash, seen_at) VALUES ('a.md', 'h', 1)",
            [],
        )
        .unwrap();
        only_me(&dir.join(format!("{FILE}-journal")));
        tx.commit().unwrap();
    }
}
