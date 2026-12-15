//! Tests of what only the inside of [`super`] can set up (Windows only): an object that is
//! replaced between being judged and being used. The rest is in `tests/windows.rs`.

use super::*;

fn exposure(e: &io::Error) -> Option<Exposure> {
    e.get_ref()?.downcast_ref::<crate::Shared>().map(|s| s.0)
}

#[test]
fn win_02_a_name_that_leads_to_another_folder_than_the_one_held_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let route = Route::open(&tmp.path().join("user-state")).unwrap();
    route.verify().unwrap();
    let other = tmp.path().join("other");
    fs::create_dir(&other).unwrap();
    let swapped = Route {
        dir: other,
        id: route.id,
        _held: vec![],
    };
    let err = swapped.verify().unwrap_err();
    assert_eq!(exposure(&err), Some(Exposure::Redirected), "{err:?}");
}

#[test]
fn win_02_a_file_replaced_after_it_was_judged_is_not_narrowed() {
    let tmp = tempfile::tempdir().unwrap();
    let user = User::current().unwrap();
    let path = tmp.path().join("seen.sqlite");
    fs::write(&path, "judged").unwrap();
    let found = Found::at(&path, &user, None).unwrap();
    fs::rename(&path, tmp.path().join("aside")).unwrap();
    fs::write(&path, "another").unwrap();
    let err = found.narrow(&user).unwrap_err();
    assert_eq!(exposure(&err), Some(Exposure::Redirected), "{err:?}");
    assert!(!access_of(&path).unwrap().protected);
    assert_eq!(fs::read(&path).unwrap(), b"another");
}

#[test]
fn only_a_path_on_a_lettered_drive_is_split() {
    let names = |names: &[&str]| names.iter().map(OsString::from).collect::<Vec<_>>();
    for path in [r"c:\Users\ana", r"\\?\C:\Users\ana", r"C:/Users//ana/"] {
        assert_eq!(
            split(Path::new(path)),
            Some((PathBuf::from(r"C:\"), names(&["Users", "ana"]))),
            "{path}"
        );
    }
    assert_eq!(
        verbatim(Path::new(r"C:\")).as_os_str(),
        OsString::from(r"\\?\C:\")
    );
    for path in [
        r"\\server\share\ana",
        r"\\?\UNC\server\share\ana",
        r"\\.\C:\Users",
        r"\\?\Volume{0}\Users",
        r"C:Users",
        r"\Users",
        r"Users",
        r"C:\Users\..\ana",
    ] {
        assert_eq!(split(Path::new(path)), None, "{path}");
    }
}
