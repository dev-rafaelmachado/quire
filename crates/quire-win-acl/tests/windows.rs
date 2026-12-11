//! The refusal rules on real folders and files (Windows only; run by the Windows CI job).
//! Other accounts are stood for by well-known SIDs, so the tests do not depend on the system's
//! language: `Users` (`S-1-5-32-545`), the group every ordinary account is in, and `Everyone`
//! (`S-1-1-0`).
#![cfg(windows)]
#![allow(clippy::unwrap_used)] // test-only crate

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use quire_win_acl::{
    Access, Exposure, NotPrivate, Shared, access_of, check_location, check_owner, restrict_dir,
    restrict_file,
};

const USERS: &str = "*S-1-5-32-545";
const EVERYONE: &str = "*S-1-1-0";

fn icacls(path: &Path, args: &[&str]) -> std::process::Output {
    Command::new("icacls")
        .arg(path)
        .args(args)
        .output()
        .unwrap()
}

fn grant(path: &Path, who: &str, rights: &str) {
    let out = icacls(path, &["/grant", &format!("{who}:{rights}")]);
    assert!(out.status.success(), "icacls /grant {rights}: {out:?}");
}

/// Runs with an elevated (high integrity) token, as the CI does.
fn elevated() -> bool {
    let out = Command::new("whoami").arg("/groups").output().unwrap();
    String::from_utf8_lossy(&out.stdout).contains("S-1-16-12288")
}

/// Makes `who` the owner of `path`. Naming a group the token cannot own needs the restore
/// privilege, which only an elevated token has: elsewhere the test is skipped (said on stderr);
/// elevated, a failure fails the test.
fn set_owner(path: &Path, who: &str) -> bool {
    let out = icacls(path, &["/setowner", who]);
    if out.status.success() {
        return true;
    }
    assert!(!elevated(), "icacls /setowner {who}: {out:?}");
    // The CI never skips it: a pass there means the case ran.
    assert!(
        std::env::var_os("CI").is_none(),
        "the CI must run this case: {out:?}"
    );
    eprintln!("skipped: icacls /setowner needs an elevated token");
    false
}

fn exposure(e: &io::Error) -> Option<Exposure> {
    e.get_ref()?.downcast_ref::<Shared>().map(|s| s.0)
}

fn folder(tmp: &tempfile::TempDir, name: &str) -> PathBuf {
    let dir = tmp.path().join(name);
    fs::create_dir(&dir).unwrap();
    dir
}

#[test]
fn a_folder_of_the_profile_is_accepted() {
    // The default place: under %LOCALAPPDATA% (the temporary folder is there too), owned by
    // the user (or by Administrators for an elevated process), shared with no one.
    let tmp = tempfile::tempdir().unwrap();
    let dir = folder(&tmp, "cache");
    check_location(tmp.path()).unwrap();
    check_location(&dir).unwrap();
    check_owner(&dir).unwrap();
    assert!(access_of(&dir).unwrap().trusted_owner);
}

#[test]
fn a_folder_others_may_change_is_refused() {
    // Each right that lets another account make, delete or rename names in the folder, or
    // change its list or owner; given to Users on the folder itself, or inherited by the
    // folders made in it.
    let tmp = tempfile::tempdir().unwrap();
    for (n, rights) in [
        "(OI)(CI)M",
        "F",
        "W",
        "(WD)",
        "(AD)",
        "(DC)",
        "(D)",
        "(WDAC)",
        "(WO)",
        "(GA)",
        "(GW)",
        "(CI)(IO)M",
    ]
    .into_iter()
    .enumerate()
    {
        let dir = folder(&tmp, &format!("shared-{n}"));
        grant(&dir, USERS, rights);
        let err = check_location(&dir).unwrap_err();
        assert_eq!(exposure(&err), Some(Exposure::Entry), "{rights}: {err:?}");
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        // Only the location is judged on its list; its owner is still the user.
        check_owner(&dir).unwrap();
    }
}

#[test]
fn reading_or_rights_only_files_inherit_or_a_denial_are_accepted() {
    let tmp = tempfile::tempdir().unwrap();
    for (n, rights) in ["R", "(OI)(CI)RX", "(OI)(IO)M"].into_iter().enumerate() {
        let dir = folder(&tmp, &format!("open-{n}"));
        grant(&dir, USERS, rights);
        grant(&dir, EVERYONE, "R");
        check_location(&dir).unwrap_or_else(|e| panic!("{rights}: {e:?}"));
    }
    let dir = folder(&tmp, "denied");
    let out = icacls(&dir, &["/deny", &format!("{USERS}:(OI)(CI)F")]);
    assert!(out.status.success(), "icacls /deny: {out:?}");
    check_location(&dir).unwrap();
}

#[test]
fn an_owner_other_than_the_user_system_or_administrators_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = folder(&tmp, "owned");
    let file = dir.join("seen.sqlite");
    fs::write(&file, "x").unwrap();
    if !set_owner(&dir, USERS) || !set_owner(&file, USERS) {
        return;
    }
    for path in [&dir, &file] {
        let err = check_owner(path).unwrap_err();
        assert_eq!(exposure(&err), Some(Exposure::Owner), "{}", path.display());
        assert!(!access_of(path).unwrap().trusted_owner);
    }
    let err = check_location(&dir).unwrap_err();
    assert_eq!(exposure(&err), Some(Exposure::Owner));
    // SYSTEM and Administrators may own it: they can take any file anyway.
    for owner in ["*S-1-5-18", "*S-1-5-32-544"] {
        if !set_owner(&file, owner) {
            return;
        }
        check_owner(&file).unwrap_or_else(|e| panic!("{owner}: {e:?}"));
    }
}

#[test]
fn restricting_leaves_one_protected_entry_for_the_user() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = folder(&tmp, "user-state");
    grant(&dir, USERS, "(OI)(CI)R");
    let file = dir.join("navigation.json");
    fs::write(&file, "{}").unwrap();
    grant(&file, EVERYONE, "R");
    restrict_dir(&dir).unwrap();
    restrict_file(&file).unwrap();
    let only_me = Access {
        protected: true,
        entries: 1,
        owner_only: true,
        trusted_owner: true,
    };
    assert_eq!(access_of(&dir).unwrap(), only_me);
    assert_eq!(access_of(&file).unwrap(), only_me);
    check_location(&dir).unwrap();
}

#[test]
fn a_path_that_cannot_be_read_or_set_is_not_private() {
    // Fail closed: nothing there to read or narrow, and it says so.
    let tmp = tempfile::tempdir().unwrap();
    let missing = tmp.path().join("missing");
    for err in [
        restrict_file(&missing).unwrap_err(),
        restrict_dir(&missing).unwrap_err(),
        check_owner(&missing).unwrap_err(),
        check_location(&missing).unwrap_err(),
    ] {
        assert!(
            err.get_ref().is_some_and(|e| e.is::<NotPrivate>()),
            "{err:?}"
        );
    }
}
