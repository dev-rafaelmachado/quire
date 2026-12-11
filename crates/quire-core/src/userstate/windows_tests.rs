//! USR-04 on Windows (run by the Windows CI job): the state made private wherever it is, and
//! nothing written where it cannot be. Other accounts are stood for by well-known SIDs, so the
//! tests do not depend on the system's language: `Users` (`S-1-5-32-545`), the group every
//! ordinary account is in, and `Everyone` (`S-1-1-0`).

use std::fs;
use std::path::Path;
use std::process::Command;

use super::acl::{Access, access_of};
use super::navigation::{Navigation, NavigationStore};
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
