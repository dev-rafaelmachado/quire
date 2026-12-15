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
use super::seen::tests::{contents, has_both_marks, legacy_in_wal};
use super::seen::{self, Limits, SeenStore};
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

    let state = ensure_dir(&dir).unwrap();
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
    let (store, _, _) = NavigationStore::open(&state);
    store.save(&Navigation::default()).unwrap();
    assert_eq!(access_of(&store.path()).unwrap(), OWNER_ONLY);

    // A file widened while the app was closed is narrowed at the next start.
    let file = store.path();
    drop((store, state));
    open_to_others(&file, false);
    open_to_others(&dir, true);
    let _state = ensure_dir(&dir).unwrap();
    assert_eq!(access_of(&dir).unwrap(), OWNER_ONLY);
    assert_eq!(access_of(&file).unwrap(), OWNER_ONLY);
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
fn win_05_a_location_refused_for_where_it_is_says_so() {
    // What the status bar explains: not "other users" when the drive or a link is the reason.
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("target");
    fs::create_dir(&target).unwrap();
    let link = tmp.path().join("link");
    let out = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([&link, &target])
        .output()
        .unwrap();
    assert!(out.status.success(), "mklink: {out:?}");
    for (dir, failure, reason) in [
        (
            link.join("user-state"),
            Failure::Redirected,
            "reached through a link",
        ),
        (
            r"\\localhost\C$\Users\Public\quire-user-state".into(),
            Failure::NotLocal,
            "not on a local disk",
        ),
    ] {
        let err = ensure_dir(&dir).unwrap_err();
        assert_eq!(err.failure, failure, "{err}");
        assert_eq!(err.code(), "user_state_denied");
        assert_eq!(
            err.to_string(),
            format!("local state: cannot write user-state: {reason}")
        );
    }
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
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
    let dir = ensure_dir(&tmp.path().join("user-state")).unwrap();
    drop(SeenStore::open(&dir, Limits::default()).unwrap());
    let db = dir.join(seen::FILE);
    if !owned_by_users(&db) {
        return;
    }
    let before = contents(&dir);
    let err = SeenStore::open(&dir, Limits::default())
        .map(|_| ())
        .unwrap_err();
    shared(&err);
    assert_eq!(err.file, seen::FILE);
    assert_eq!(contents(&dir), before);
}

#[test]
fn win_03_an_old_database_and_its_wal_are_private_before_they_are_opened_and_upgraded() {
    // Left by an older version in a folder other accounts could read, with a committed
    // transaction that only the WAL holds.
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("user-state");
    fs::create_dir(&dir).unwrap();
    open_to_others(&dir, true);
    legacy_in_wal(&dir, 2);
    let before = contents(&dir);
    for (name, _) in &before {
        assert!(!access_of(&dir.join(name)).unwrap().owner_only, "{name}");
    }

    let state = ensure_dir(&dir).unwrap();
    assert_eq!(access_of(&dir).unwrap(), OWNER_ONLY);
    for (name, _) in &before {
        assert_eq!(access_of(&dir.join(name)).unwrap(), OWNER_ONLY, "{name}");
    }
    // Only their lists changed so far.
    assert_eq!(contents(&dir), before);

    has_both_marks(&state);
    assert_eq!(access_of(&dir.join(seen::FILE)).unwrap(), OWNER_ONLY);
    has_both_marks(&state);
}

#[test]
fn win_03_a_refused_location_leaves_an_old_database_as_it_was() {
    // Users may change the folder above, the attributes of the state folder (what makes it a
    // junction), or just the WAL.
    let wal = format!("{}-wal", seen::FILE);
    for (widened, rights) in [
        ("", "(OI)(CI)M"),
        ("", "(WA)"),
        ("user-state", "(WA)"),
        (&*format!("user-state\\{wal}"), "(W)"),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("cache");
        let dir = cache.join("user-state");
        fs::create_dir_all(&dir).unwrap();
        legacy_in_wal(&dir, 2);
        let path = if widened.is_empty() {
            cache.clone()
        } else {
            cache.join(widened)
        };
        grant(&path, USERS, rights);
        let before = contents(&dir);
        let lists =
            || [dir.clone(), dir.join(seen::FILE), dir.join(&wal)].map(|p| access_of(&p).unwrap());
        let given = lists();

        shared(&ensure_dir(&dir).unwrap_err());
        // The same bytes, no file made or removed, and the lists as they were given.
        assert_eq!(contents(&dir), before, "{widened} {rights}");
        assert_eq!(lists(), given, "{widened} {rights}");
    }
}

#[test]
fn win_03_the_files_sqlite_makes_for_an_upgrade_are_private() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = ensure_dir(&tmp.path().join("user-state")).unwrap();
    legacy_in_wal(&dir, 1);
    let mut journals = 0;
    SeenStore::open_watched(&dir, &mut |_| {
        for (name, _) in contents(&dir) {
            let access = access_of(&dir.join(&name)).unwrap();
            assert!(access.owner_only && access.trusted_owner, "{name}");
            journals += usize::from(name.ends_with("-journal"));
        }
        Ok(())
    })
    .unwrap();
    assert!(journals > 0, "the upgrade made a journal");
}
