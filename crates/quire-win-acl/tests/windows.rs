//! The rules on real folders, files and access lists (Windows only; run by the Windows CI job).
//! Other accounts are stood for by well-known SIDs, so the tests do not depend on the system's
//! language: `Users` (`S-1-5-32-545`), the group every ordinary account is in, `Guests`
//! (`S-1-5-32-546`), one the account running them is not in, and `Everyone` (`S-1-1-0`).
#![cfg(windows)]
#![allow(clippy::unwrap_used)] // test-only crate

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use quire_win_acl::{Access, Exposure, NotPrivate, Route, Shared, access_of, create_file, protect};

const USERS: &str = "*S-1-5-32-545";
const GUESTS: &str = "*S-1-5-32-546";
const EVERYONE: &str = "*S-1-1-0";

/// What the app gives its folder and files.
const ONLY_ME: Access = Access {
    protected: true,
    entries: 1,
    owner_only: true,
    trusted_owner: true,
};

fn icacls(path: &Path, args: &[&str]) -> Output {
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

fn deny(path: &Path, who: &str, rights: &str) {
    let out = icacls(path, &["/deny", &format!("{who}:{rights}")]);
    assert!(out.status.success(), "icacls /deny {rights}: {out:?}");
}

/// The entries of the list of `path`, each `account:(flags)(rights)` as icacls writes it.
fn entries(path: &Path) -> Vec<String> {
    let out = icacls(path, &[]);
    assert!(out.status.success(), "icacls: {out:?}");
    parse_entries(
        &path.to_string_lossy(),
        &String::from_utf8_lossy(&out.stdout),
    )
}

/// icacls writes the path before the first entry and an empty line after the last one. The `(I)`
/// of an entry that came from above is left out: Windows puts it on the same accounts and rights
/// when it works out the inheritance again, as a change to the list of a parent makes it do.
fn parse_entries(path: &str, text: &str) -> Vec<String> {
    let text = text.strip_prefix(path).expect("the path comes first");
    let found: Vec<String> = text
        .lines()
        .map(str::trim)
        .take_while(|line| !line.is_empty())
        .map(|line| line.replacen(":(I)", ":", 1))
        .collect();
    assert!(found.iter().all(|e| e.contains(":(")), "{text}");
    assert!(!found.is_empty(), "{text}");
    found
}

/// The account of an entry of [`entries`].
fn account(entry: &str) -> &str {
    entry.split_once(":(").unwrap().0
}

/// The list of every folder from `path` up, to tell why a machine refuses it.
fn lists(path: &Path) -> String {
    path.ancestors()
        .map(|p| String::from_utf8_lossy(&icacls(p, &[]).stdout).into_owned())
        .collect()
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

#[track_caller]
fn refused(opened: io::Result<Route>, why: Exposure, what: &str) {
    let err = opened.map(drop).unwrap_err();
    assert_eq!(exposure(&err), Some(why), "{what}: {err:?}");
    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied, "{what}");
}

fn folder(parent: &Path, name: &str) -> PathBuf {
    let dir = parent.join(name);
    fs::create_dir(&dir).unwrap();
    dir
}

fn junction(link: &Path, target: &Path) {
    let out = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([link, target])
        .output()
        .unwrap();
    assert!(out.status.success(), "mklink: {out:?}");
}

/// A state folder with a database and its log, as an earlier version left them.
fn legacy(parent: &Path) -> PathBuf {
    let dir = folder(parent, "user-state");
    fs::write(dir.join("seen.sqlite"), "database").unwrap();
    fs::write(dir.join("seen.sqlite-wal"), "log").unwrap();
    dir
}

/// The files of [`legacy`] are as they were and nothing was made next to them.
#[track_caller]
fn intact(dir: &Path, what: &str) {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["seen.sqlite", "seen.sqlite-wal"], "{what}");
    assert_eq!(fs::read(dir.join("seen.sqlite")).unwrap(), b"database");
    assert_eq!(fs::read(dir.join("seen.sqlite-wal")).unwrap(), b"log");
}

#[test]
fn win_02_a_folder_of_the_profile_is_accepted_with_the_lists_windows_gives() {
    // The temporary folder is under %LOCALAPPDATA%: the way goes through `C:\`, `C:\Users` and
    // the profile as the system installed them.
    let tmp = tempfile::tempdir().unwrap();
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    assert!(
        fs::canonicalize(tmp.path())
            .unwrap()
            .starts_with(fs::canonicalize(local).unwrap()),
        "the temporary folder is not in the profile: {}",
        tmp.path().display()
    );
    let app = tmp.path().join("Quire");
    let dir = app.join("user-state");
    let route = Route::open(&dir).unwrap_or_else(|e| panic!("{e:?}\n{}", lists(tmp.path())));
    // What was missing is private, and so is what is made in it, from the start.
    assert_eq!(access_of(&app).unwrap(), ONLY_ME);
    assert_eq!(access_of(&dir).unwrap(), ONLY_ME);
    let inside = dir.join("seen.sqlite-journal");
    fs::write(&inside, "x").unwrap();
    assert!(access_of(&inside).unwrap().owner_only);
    // Opened again, by another instance as well.
    route.verify().unwrap();
    Route::open(&dir).unwrap();
    assert_eq!(fs::read(&inside).unwrap(), b"x");

    // The default place of the app is under %APPDATA%.
    let roaming = tempfile::tempdir_in(std::env::var_os("APPDATA").unwrap()).unwrap();
    let dir = roaming.path().join("quire").join("user-state");
    let _route = Route::open(&dir).unwrap_or_else(|e| panic!("{e:?}\n{}", lists(roaming.path())));
    assert_eq!(access_of(&dir).unwrap(), ONLY_ME);
}

#[test]
fn win_01_the_right_to_make_a_sibling_on_the_way_is_accepted() {
    let tmp = tempfile::tempdir().unwrap();
    for (n, rights) in [
        "(AD)",
        "R",
        "(OI)(CI)RX",
        "(CI)(AD)",
        "(OI)(CI)(IO)M",
        "(CI)(IO)(WD)",
    ]
    .into_iter()
    .enumerate()
    {
        let above = folder(tmp.path(), &format!("open-{n}"));
        grant(&above, USERS, rights);
        grant(&above, EVERYONE, "RX");
        let dir = above.join("Quire").join("user-state");
        let route = Route::open(&dir).unwrap_or_else(|e| panic!("{rights}: {e:?}"));
        assert_eq!(access_of(&dir).unwrap(), ONLY_ME, "{rights}");
        drop(route);
    }
}

#[test]
fn win_01_each_right_to_change_a_folder_on_the_way_refuses_it() {
    let tmp = tempfile::tempdir().unwrap();
    for (n, rights) in [
        "(WA)",
        "(DC)",
        "(D)",
        "(WDAC)",
        "(WO)",
        "(WD)",
        "W",
        "M",
        "F",
        "(GW)",
        "(GA)",
        "(OI)(CI)M",
    ]
    .into_iter()
    .enumerate()
    {
        let above = folder(tmp.path(), &format!("shared-{n}"));
        let app = folder(&above, "Quire");
        let dir = legacy(&app);
        let before = access_of(&dir).unwrap();
        grant(&above, USERS, rights);
        refused(Route::open(&dir), Exposure::Entry, rights);
        refused(Route::open(&app.join("new")), Exposure::Entry, rights);
        intact(&dir, rights);
        assert!(!app.join("new").exists(), "{rights}");
        if !rights.contains("(CI)") {
            assert_eq!(access_of(&dir).unwrap(), before, "{rights}");
        }
    }
}

#[test]
fn only_the_mark_of_an_inherited_entry_is_left_out_of_a_comparison() {
    let text = |first: &str, second: &str| {
        format!(
            "C:\\a b\\c NT AUTHORITY\\SYSTEM:{first}\r\n          PC\\someone:{second}\r\n\r\n\
             Successfully processed 1 files; Failed processing 0 files\r\n"
        )
    };
    let read = |first, second| parse_entries(r"C:\a b\c", &text(first, second));
    let before = read("(OI)(CI)(F)", "(OI)(CI)(F)");
    assert_eq!(
        before,
        [
            r"NT AUTHORITY\SYSTEM:(OI)(CI)(F)",
            r"PC\someone:(OI)(CI)(F)"
        ]
    );
    assert_eq!(account(&before[0]), r"NT AUTHORITY\SYSTEM");
    assert_eq!(read("(I)(OI)(CI)(F)", "(I)(OI)(CI)(F)"), before);
    for other in ["(I)(OI)(CI)(M)", "(I)(CI)(F)", "(DENY)(OI)(CI)(F)"] {
        assert_ne!(read("(I)(OI)(CI)(F)", other), before, "{other}");
    }
}

#[test]
fn win_02_delete_child_on_the_grandparent_alone_refuses_the_state() {
    // M3: whoever may delete the children of `grandparent` may replace `parent`, and with it
    // the state. Nothing in the lists of `parent` and of the state tells.
    let tmp = tempfile::tempdir().unwrap();
    let grandparent = folder(tmp.path(), "grandparent");
    let parent = folder(&grandparent, "parent");
    let dir = legacy(&parent);
    let below = || [&parent, &dir].map(|p| (access_of(p).unwrap(), entries(p)));
    let before = below();
    let above = entries(&grandparent);

    grant(&grandparent, USERS, "(DC)");
    assert_eq!(below(), before);
    // The name of `USERS` depends on the language: it is the account `grandparent` gained.
    let gained: Vec<String> = entries(&grandparent)
        .into_iter()
        .filter(|e| !above.contains(e))
        .collect();
    let [users] = &gained[..] else {
        panic!("one entry was granted: {above:?} {gained:?}");
    };
    for (_, entries) in below() {
        assert!(
            !entries.iter().any(|e| account(e) == account(users)),
            "{users} in {entries:?}"
        );
    }
    refused(Route::open(&dir), Exposure::Entry, "state found");
    refused(
        Route::open(&parent.join("new")),
        Exposure::Entry,
        "state to be made",
    );
    intact(&dir, "grandparent");
    assert!(!parent.join("new").exists());
    assert_eq!(below(), before);

    // It was that right and nothing else.
    let out = icacls(&grandparent, &["/remove:g", USERS]);
    assert!(out.status.success(), "icacls /remove: {out:?}");
    Route::open(&parent.join("new")).unwrap_or_else(|e| panic!("{e:?} {}", lists(&parent)));
}

#[test]
fn win_01_a_state_others_could_change_is_refused_and_left_as_it_was() {
    let tmp = tempfile::tempdir().unwrap();
    for (n, rights) in [
        "(AD)", "(WEA)", "(WD)", "(WA)", "(DC)", "(D)", "(WDAC)", "(WO)", "M",
    ]
    .into_iter()
    .enumerate()
    {
        for on in ["", "seen.sqlite", "seen.sqlite-wal"] {
            let above = folder(tmp.path(), &format!("{n}-{on}"));
            let dir = legacy(&above);
            // No `join("")`: it ends the name of the folder with a backslash.
            let path = if on.is_empty() {
                dir.clone()
            } else {
                dir.join(on)
            };
            grant(&path, USERS, rights);
            let what = format!("{rights} on {on:?}");
            refused(Route::open(&dir), Exposure::Entry, &what);
            intact(&dir, &what);
            assert!(!access_of(&dir).unwrap().protected, "{what}");
        }
    }
}

#[test]
fn win_03_a_state_others_could_only_read_is_narrowed_with_every_file_of_it() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = legacy(tmp.path());
    grant(&dir, USERS, "(OI)(CI)RX");
    grant(&dir.join("seen.sqlite"), EVERYONE, "R");
    let _route = Route::open(&dir).unwrap();
    intact(&dir, "narrowed");
    for path in [
        dir.clone(),
        dir.join("seen.sqlite"),
        dir.join("seen.sqlite-wal"),
    ] {
        assert_eq!(access_of(&path).unwrap(), ONLY_ME, "{}", path.display());
    }
}

#[test]
fn win_03_a_file_others_could_read_is_not_used_while_it_is_open_elsewhere() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = legacy(tmp.path());
    let database = dir.join("seen.sqlite");
    grant(&database, USERS, "R");
    let reader = File::open(&database).unwrap();
    refused(Route::open(&dir), Exposure::InUse, "open elsewhere");
    intact(&dir, "open elsewhere");
    drop(reader);
    let _route = Route::open(&dir).unwrap();
    assert_eq!(access_of(&database).unwrap(), ONLY_ME);
}

#[test]
fn win_01_an_earlier_denial_counts_and_a_later_one_does_not() {
    let tmp = tempfile::tempdir().unwrap();
    // Denied and allowed on the same folder: `icacls` puts the denial first.
    let above = folder(tmp.path(), "denied");
    grant(&above, GUESTS, "M");
    deny(&above, GUESTS, "M");
    Route::open(&above.join("user-state")).unwrap_or_else(|e| panic!("{e:?} {}", lists(&above)));

    // A denial of less than what is allowed.
    let above = folder(tmp.path(), "in-part");
    grant(&above, GUESTS, "M");
    deny(&above, GUESTS, "W");
    refused(
        Route::open(&above.join("user-state")),
        Exposure::Entry,
        "in part",
    );

    // Both inherited: the denial is still first.
    let top = folder(tmp.path(), "top");
    grant(&top, GUESTS, "(CI)(IO)M");
    deny(&top, GUESTS, "(CI)(IO)M");
    let above = folder(&top, "inherits");
    Route::open(&above.join("user-state")).unwrap_or_else(|e| panic!("{e:?} {}", lists(&above)));
    // Allowed on the folder itself, which goes before the denial it inherits.
    grant(&above, GUESTS, "M");
    refused(
        Route::open(&above.join("other")),
        Exposure::Entry,
        "inherited denial",
    );
}

#[test]
fn an_owner_outside_the_policy_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let above = folder(tmp.path(), "owned");
    let dir = legacy(&above);
    for path in [above.clone(), dir.clone(), dir.join("seen.sqlite-wal")] {
        if !set_owner(&path, USERS) {
            return;
        }
        let what = path.display().to_string();
        assert!(!access_of(&path).unwrap().trusted_owner, "{what}");
        refused(Route::open(&dir), Exposure::Owner, &what);
        intact(&dir, &what);
        // SYSTEM and Administrators may own it: they can take any file anyway.
        for owner in ["*S-1-5-18", "*S-1-5-32-544"] {
            assert!(set_owner(&path, owner));
            assert!(access_of(&path).unwrap().trusted_owner, "{what} {owner}");
        }
    }
    let _route = Route::open(&dir).unwrap();
}

#[test]
fn win_02_a_junction_on_the_way_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let target = folder(tmp.path(), "target");
    let link = tmp.path().join("link");
    junction(&link, &target);
    for dir in [link.join("Quire").join("user-state"), link.clone()] {
        refused(Route::open(&dir), Exposure::Redirected, "junction");
    }
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    assert!(!access_of(&target).unwrap().protected);
}

/// `%APPDATA%` of a synthetic profile in `tmp`, and the state the app would keep there.
fn profile(tmp: &Path) -> (PathBuf, PathBuf) {
    let roaming = folder(&folder(&folder(tmp, "ana"), "AppData"), "Roaming");
    let state = roaming.join("quire").join("user-state");
    (roaming, state)
}

/// A drive letter nothing uses. Tests take theirs from different ends of `letters`, as they run
/// at the same time.
fn free_drive(mut letters: impl Iterator<Item = char>) -> String {
    letters
        .find(|letter| !Path::new(&format!("{letter}:\\")).exists())
        .map(|letter| format!("{letter}:"))
        .unwrap()
}

#[test]
fn win_02_a_profile_redirected_by_a_junction_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let (roaming, state) = profile(tmp.path());
    let elsewhere = folder(tmp.path(), "elsewhere");
    fs::remove_dir(&roaming).unwrap();
    junction(&roaming, &elsewhere);
    refused(Route::open(&state), Exposure::Redirected, "junction");
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);

    // The folder it leads to, by its own name, is fine: it was the redirection.
    Route::open(&elsewhere.join("quire").join("user-state")).unwrap();
}

#[test]
fn win_02_a_profile_redirected_to_a_share_is_refused_by_its_name_and_by_a_mapped_drive() {
    // This computer's own administrative share stands for the file server.
    let tmp = tempfile::tempdir().unwrap();
    let (roaming, state) = profile(tmp.path());
    let real = fs::canonicalize(&roaming).unwrap();
    let below = real
        .to_str()
        .unwrap()
        .strip_prefix(r"\\?\C:\")
        .expect("the temporary folder is on C:");
    let share = PathBuf::from(format!(r"\\localhost\C$\{below}"));
    refused(
        Route::open(&share.join("quire").join("user-state")),
        Exposure::Volume,
        "share",
    );
    assert_eq!(fs::read_dir(&roaming).unwrap().count(), 0);

    if map_share(|drive| {
        let mapped = Path::new(&format!("{drive}\\")).join(below);
        // It is the same folder, reached and writable: only the drive is another.
        assert!(mapped.is_dir(), "{}", mapped.display());
        refused(
            Route::open(&mapped.join("quire").join("user-state")),
            Exposure::Volume,
            "mapped drive",
        );
    }) {
        assert_eq!(fs::read_dir(&roaming).unwrap().count(), 0);
    }

    // By its name on the local disk it is fine: it was the way there.
    Route::open(&state).unwrap_or_else(|e| panic!("{e:?} {}", lists(&roaming)));
}

/// Runs `test` with a drive mapped to this computer's `C$`, which only an administrator may
/// reach: elsewhere it is skipped (said on stderr), never on the CI.
fn map_share(test: impl FnOnce(&str)) -> bool {
    let drive = free_drive('H'..='P');
    let out = Command::new("net")
        .args(["use", &drive, r"\\localhost\C$", "/persistent:no"])
        .output()
        .unwrap();
    if !out.status.success() {
        assert!(
            std::env::var_os("CI").is_none(),
            "the CI must run this case: {out:?}"
        );
        eprintln!("skipped: net use could not map the share of this computer");
        return false;
    }
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| test(&drive)));
    let undone = Command::new("net")
        .args(["use", &drive, "/delete", "/y"])
        .output()
        .unwrap();
    if let Err(panic) = run {
        std::panic::resume_unwind(panic);
    }
    assert!(undone.status.success(), "net use /delete: {undone:?}");
    true
}

#[test]
fn win_02_no_folder_on_the_way_can_be_replaced_while_the_state_is_in_use() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path().join("Quire");
    let dir = app.join("user-state");
    let route = Route::open(&dir).unwrap();
    let aside = tmp.path().join("aside");
    for path in [&dir, &app] {
        assert!(fs::rename(path, &aside).is_err(), "{}", path.display());
        assert!(fs::remove_dir(path).is_err(), "{}", path.display());
    }
    route.verify().unwrap();
    drop(route);
    fs::rename(&app, &aside).unwrap();
}

#[test]
fn win_02_a_place_that_is_not_a_disk_of_this_computer_is_refused() {
    for path in [
        r"\\localhost\C$\Users\Public\quire-user-state",
        r"\\?\UNC\localhost\C$\Users\Public\quire-user-state",
        r"C:\",
    ] {
        refused(Route::open(Path::new(path)), Exposure::Volume, path);
    }
    // A letter with no drive: the system cannot tell what it would be.
    let absent = format!(r"{}\Quire\user-state", free_drive('Q'..='T'));
    refused(
        Route::open(Path::new(&absent)),
        Exposure::Volume,
        "no drive",
    );
}

#[test]
fn win_02_a_substituted_drive_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let drive = free_drive(('U'..='Z').rev());
    let out = Command::new("subst")
        .arg(&drive)
        .arg(tmp.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "subst: {out:?}");
    // Reached, or the refusal would be the one of a letter with no drive.
    let reached = Path::new(&format!("{drive}\\")).exists();
    let opened = Route::open(Path::new(&format!("{drive}\\user-state")));
    let undone = Command::new("subst").arg(&drive).arg("/D").output();
    assert!(reached, "subst made no drive {drive}");
    refused(opened, Exposure::Volume, &drive);
    assert!(undone.unwrap().status.success());
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
}

#[test]
fn a_file_is_private_from_the_start_or_narrowed_or_refused() {
    let tmp = tempfile::tempdir().unwrap();
    // Made in a folder whose files others can read.
    grant(tmp.path(), USERS, "(OI)(CI)RX");
    let path = tmp.path().join("navigation.json");
    drop(create_file(&path).unwrap());
    assert_eq!(access_of(&path).unwrap(), ONLY_ME);
    let again = create_file(&path).unwrap_err();
    assert_eq!(again.kind(), io::ErrorKind::AlreadyExists);

    let read = tmp.path().join("read");
    fs::write(&read, "{}").unwrap();
    assert!(!access_of(&read).unwrap().owner_only);
    protect(&read).unwrap();
    assert_eq!(access_of(&read).unwrap(), ONLY_ME);
    assert_eq!(fs::read(&read).unwrap(), b"{}");
    protect(&read).unwrap();

    let written = tmp.path().join("written");
    fs::write(&written, "{}").unwrap();
    grant(&written, USERS, "(WD)");
    let err = protect(&written).unwrap_err();
    assert_eq!(exposure(&err), Some(Exposure::Entry), "{err:?}");
    assert!(!access_of(&written).unwrap().protected);
}

#[test]
fn win_05_what_cannot_be_read_is_not_private() {
    // Fail closed: nothing there to read or narrow, and it says so.
    let tmp = tempfile::tempdir().unwrap();
    let err = protect(&tmp.path().join("missing")).unwrap_err();
    assert!(
        err.get_ref().is_some_and(|e| e.is::<NotPrivate>()),
        "{err:?}"
    );
    // A file where a folder of the way, or the state, should be.
    let file = tmp.path().join("file");
    fs::write(&file, "x").unwrap();
    for dir in [file.join("user-state"), file.clone()] {
        assert_eq!(
            Route::open(&dir).map(drop).unwrap_err().kind(),
            io::ErrorKind::NotADirectory
        );
    }
    assert_eq!(fs::read(&file).unwrap(), b"x");
}
