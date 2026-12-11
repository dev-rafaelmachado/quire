//! USR-04 on Windows (run by the Windows CI job): the state made private wherever it is, and
//! refused, with nothing written, where it cannot be (the rules are in `crates/quire-win-acl`).
//! Other accounts are stood for by well-known SIDs, so the tests do not depend on the system's
//! language: `Users` (`S-1-5-32-545`), the group every ordinary account is in, and `Everyone`
//! (`S-1-1-0`).

use std::fs;
use std::path::Path;
use std::process::Command;

use super::acl::{Access, access_of};
use super::navigation::{Navigation, NavigationStore};
use super::seen::{Limits, SeenStore};
use super::{Failure, UserStateError, create_private, ensure_dir, make_private};

const OWNER_ONLY: Access = Access {
    protected: true,
    entries: 1,
    owner_only: true,
    trusted_owner: true,
};

const USERS: &str = "*S-1-5-32-545";

fn grant(path: &Path, who: &str, rights: &str) {
    let out = Command::new("icacls")
        .arg(path)
        .args(["/grant", &format!("{who}:{rights}")])
        .output()
        .unwrap();
    assert!(out.status.success(), "icacls /grant {rights}: {out:?}");
}

/// Grants read to Everyone and to Users, inherited by what is made inside when `inherit`.
fn open_to_others(path: &Path, inherit: bool) {
    let rights = if inherit { "(OI)(CI)R" } else { "R" };
    grant(path, "*S-1-1-0", rights);
    grant(path, USERS, rights);
    let access = access_of(path).unwrap();
    assert!(!access.owner_only, "{}: {access:?}", path.display());
}

/// Makes Users the owner of `path`. That needs the restore privilege, which only an elevated
/// token (as on the CI) has: elsewhere the test is skipped, said on stderr.
fn owned_by_users(path: &Path) -> bool {
    let out = Command::new("icacls")
        .arg(path)
        .args(["/setowner", USERS])
        .output()
        .unwrap();
    if out.status.success() {
        return true;
    }
    let groups = Command::new("whoami").arg("/groups").output().unwrap();
    let elevated = String::from_utf8_lossy(&groups.stdout).contains("S-1-16-12288");
    assert!(!elevated, "icacls /setowner: {out:?}");
    // The CI never skips it: a pass there means the case ran.
    assert!(
        std::env::var_os("CI").is_none(),
        "the CI must run this case: {out:?}"
    );
    eprintln!("skipped: icacls /setowner needs an elevated token");
    false
}

fn listing(dir: &Path) -> Vec<std::ffi::OsString> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    names.sort();
    names
}

fn shared(err: &UserStateError) {
    assert_eq!(err.failure, Failure::Shared, "{err}");
    assert_eq!(err.code(), "user_state_denied");
    assert_eq!(
        err.to_string(),
        format!(
            "local state: cannot write {}: shared with other users",
            err.file
        )
    );
}

#[test]
fn the_folder_and_its_files_are_private_even_in_a_folder_open_to_others() {
    // The folder made in a folder readable by other users, a file that was already there with
    // its own wider list, a file made later and a temporary file.
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    fs::create_dir(&cache).unwrap();
    open_to_others(&cache, true);
    let dir = cache.join("user-state");
    fs::create_dir(&dir).unwrap();
    let existing = dir.join("navigation.json");
    fs::write(&existing, "{}").unwrap();
    open_to_others(&existing, false);

    ensure_dir(&dir).unwrap();
    assert_eq!(access_of(&dir).unwrap(), OWNER_ONLY);
    assert_eq!(access_of(&existing).unwrap(), OWNER_ONLY);

    let made = dir.join("made-later");
    drop(create_private(&made).unwrap());
    assert_eq!(access_of(&made).unwrap(), OWNER_ONLY);

    // Made by another writer (as SQLite makes its journal): inherited from the folder.
    let other = dir.join("seen.sqlite-journal");
    fs::write(&other, "journal").unwrap();
    let inherited = access_of(&other).unwrap();
    assert!(
        inherited.owner_only && inherited.entries == 1,
        "{inherited:?}"
    );

    // A file widened by hand is narrowed again.
    open_to_others(&made, false);
    make_private(&made).unwrap();
    assert_eq!(access_of(&made).unwrap(), OWNER_ONLY);

    // A save goes through a temporary file and a rename; the result is private.
    let (store, _, _) = NavigationStore::open(&dir);
    store.save(&Navigation::default()).unwrap();
    assert_eq!(access_of(&store.path()).unwrap(), OWNER_ONLY);

    // A file widened while the app was closed is narrowed at the next start.
    open_to_others(&store.path(), false);
    open_to_others(&dir, true);
    ensure_dir(&dir).unwrap();
    assert_eq!(access_of(&dir).unwrap(), OWNER_ONLY);
    assert_eq!(access_of(&store.path()).unwrap(), OWNER_ONLY);
}

#[test]
fn a_list_that_cannot_be_set_stops_the_creation() {
    // Fail closed: a path that is not there cannot be made private, and says so.
    let tmp = tempfile::tempdir().unwrap();
    let err = make_private(&tmp.path().join("missing")).unwrap_err();
    assert!(
        err.get_ref()
            .is_some_and(|e| e.is::<super::acl::NotPrivate>()),
        "{err:?}"
    );
    let state = UserStateError::from_io("user-state", &err);
    assert_eq!(state.failure, Failure::NotPrivate);
    assert_eq!(
        state.to_string(),
        "local state: cannot write user-state: not private"
    );
}

#[test]
fn a_state_in_a_folder_others_may_change_is_refused_and_not_created() {
    // A3a: Users may modify the folder that would hold `user-state` (rename or replace it).
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    fs::create_dir(&cache).unwrap();
    grant(&cache, USERS, "(OI)(CI)M");
    let dir = cache.join("user-state");
    shared(&ensure_dir(&dir).unwrap_err());
    assert!(!dir.exists());
}

#[test]
fn an_existing_state_folder_others_may_change_is_refused_and_left_as_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("user-state");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("navigation.json"), "{}").unwrap();
    grant(&dir, USERS, "(DC)");
    shared(&ensure_dir(&dir).unwrap_err());
    // Not narrowed: the list is still the one found.
    assert!(!access_of(&dir).unwrap().owner_only);
}

#[test]
fn a_state_folder_or_file_owned_by_another_account_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("user-state");
    ensure_dir(&dir).unwrap();
    let file = dir.join("navigation.json");
    fs::write(&file, "{\"version\":2}").unwrap();
    if !owned_by_users(&file) {
        return;
    }
    shared(&ensure_dir(&dir).unwrap_err());
    shared(&UserStateError::from_io(
        "navigation.json",
        &make_private(&file).unwrap_err(),
    ));
    assert_eq!(fs::read(&file).unwrap(), b"{\"version\":2}");

    let other = tmp.path().join("other").join("user-state");
    fs::create_dir_all(&other).unwrap();
    if !owned_by_users(&other) {
        return;
    }
    shared(&ensure_dir(&other).unwrap_err());
}

#[test]
fn an_existing_database_owned_by_another_account_is_not_opened_and_keeps_its_bytes() {
    // The real path of `SeenStore::open`: the protection of the database fails, so no
    // connection is handed out, and it is not migrated, removed or started over.
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("user-state");
    ensure_dir(&dir).unwrap();
    drop(SeenStore::open(&dir, Limits::default()).unwrap());
    let db = dir.join("seen.sqlite");
    if !owned_by_users(&db) {
        return;
    }
    let before = fs::read(&db).unwrap();
    let files = listing(&dir);
    let err = SeenStore::open(&dir, Limits::default())
        .map(|_| ())
        .unwrap_err();
    shared(&err);
    assert_eq!(err.file, "seen.sqlite");
    assert_eq!(fs::read(&db).unwrap(), before);
    assert_eq!(listing(&dir), files);
}
