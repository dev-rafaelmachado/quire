//! Table tests of the rules in [`super`], run on every system.

use super::*;

/// What `icacls` calls R, RX, M and F.
const READ: u32 = FILE_GENERIC_READ;
const READ_EXECUTE: u32 = 0x0012_00A9;
const MODIFY: u32 = 0x0013_01BF;
const FULL: u32 = FILE_ALL_ACCESS;
/// `(OI)(CI)`.
const ALL_INSIDE: u8 = OBJECT_INHERIT | CONTAINER_INHERIT;

const PLACES: [Place; 3] = [Place::Ancestor, Place::Found, Place::Private];

/// `BUILTIN\Users` (`S-1-5-32-545`), as bytes.
fn users() -> Principal {
    Principal::Other(vec![1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 0x21, 2, 0, 0])
}

/// `Authenticated Users` (`S-1-5-11`), as bytes.
fn signed_in() -> Principal {
    Principal::Other(vec![1, 1, 0, 0, 0, 0, 0, 5, 11, 0, 0, 0])
}

fn entry(kind: u8, principal: Principal, flags: u8, mask: u32) -> Entry {
    Entry {
        kind,
        flags,
        mask,
        principal,
    }
}

fn allow(principal: Principal, flags: u8, mask: u32) -> Entry {
    entry(ACCESS_ALLOWED, principal, flags, mask)
}

fn deny(principal: Principal, mask: u32) -> Entry {
    entry(ACCESS_DENIED, principal, 0, mask)
}

fn accepted(place: Place, list: &[Entry]) -> bool {
    judge_list(place, Some(list)).is_ok()
}

#[test]
fn only_the_user_system_and_administrators_may_own_the_state() {
    for place in PLACES {
        for owner in [
            Principal::User,
            Principal::System,
            Principal::Administrators,
        ] {
            assert_eq!(judge_owner(place, Some(&owner)), Ok(()), "{owner:?}");
        }
        for owner in [
            users(),
            Principal::Everyone,
            Principal::Anonymous,
            Principal::CreatorOwner,
            Principal::OwnerRights,
        ] {
            assert_eq!(
                judge_owner(place, Some(&owner)),
                Err(Exposure::Owner),
                "{place:?} {owner:?}"
            );
        }
        assert_eq!(judge_owner(place, None), Err(Exposure::Owner));
    }
    // The servicing account owns the root of a system drive, never the state.
    let servicing = Some(&Principal::TrustedInstaller);
    assert_eq!(judge_owner(Place::Ancestor, servicing), Ok(()));
    assert_eq!(judge_owner(Place::Found, servicing), Err(Exposure::Owner));
    assert_eq!(judge_owner(Place::Private, servicing), Err(Exposure::Owner));
}

/// `icacls C:\` on a default installation of Windows 11 and Windows Server 2022, as the DISA
/// STIG lists it (V-253274 and V-254251), without the integrity label, which is not in this list.
fn default_system_drive() -> Vec<Entry> {
    vec![
        allow(Principal::System, ALL_INSIDE, FULL),
        allow(Principal::Administrators, ALL_INSIDE, FULL),
        allow(users(), ALL_INSIDE, READ_EXECUTE),
        allow(users(), CONTAINER_INHERIT, FILE_APPEND_DATA),
        allow(users(), CONTAINER_INHERIT | INHERIT_ONLY, FILE_WRITE_DATA),
        allow(signed_in(), ALL_INSIDE | INHERIT_ONLY, MODIFY),
        allow(signed_in(), 0, FILE_APPEND_DATA),
        allow(
            Principal::CreatorOwner,
            ALL_INSIDE | INHERIT_ONLY,
            GENERIC_ALL,
        ),
    ]
}

/// `icacls C:\Users`.
fn default_users_folder() -> Vec<Entry> {
    vec![
        allow(Principal::System, ALL_INSIDE, FULL),
        allow(Principal::Administrators, ALL_INSIDE, FULL),
        allow(users(), 0, READ_EXECUTE),
        allow(
            users(),
            ALL_INSIDE | INHERIT_ONLY,
            GENERIC_READ | GENERIC_EXECUTE,
        ),
        allow(Principal::Everyone, 0, READ_EXECUTE),
        allow(
            Principal::Everyone,
            ALL_INSIDE | INHERIT_ONLY,
            GENERIC_READ | GENERIC_EXECUTE,
        ),
    ]
}

/// `icacls` of a profile folder and of what is made in it.
fn default_profile() -> Vec<Entry> {
    vec![
        allow(Principal::System, ALL_INSIDE, FULL),
        allow(Principal::Administrators, ALL_INSIDE, FULL),
        allow(Principal::User, ALL_INSIDE, FULL),
    ]
}

#[test]
fn win_02_the_default_lists_from_the_drive_to_the_profile_are_accepted() {
    for (name, owner, list) in [
        ("C:\\", Principal::TrustedInstaller, default_system_drive()),
        ("C:\\Users", Principal::System, default_users_folder()),
        ("C:\\Users\\ana", Principal::System, default_profile()),
        ("AppData\\Local", Principal::User, default_profile()),
    ] {
        assert_eq!(judge_owner(Place::Ancestor, Some(&owner)), Ok(()), "{name}");
        assert_eq!(judge_list(Place::Ancestor, Some(&list)), Ok(()), "{name}");
    }
    // A state folder left with the list it inherits from the profile can be narrowed and used.
    assert_eq!(judge_list(Place::Found, Some(&default_profile())), Ok(()));
}

#[test]
fn win_02_the_default_lists_outside_the_profile_are_refused() {
    // The root of a data drive, and a folder made by hand at the root of the system drive:
    // everyone who signs in may change them.
    let data_drive = [
        allow(Principal::Administrators, ALL_INSIDE, FULL),
        allow(Principal::System, ALL_INSIDE, FULL),
        allow(signed_in(), ALL_INSIDE, MODIFY),
        allow(users(), ALL_INSIDE, READ_EXECUTE),
    ];
    let made_by_hand = [
        allow(Principal::Administrators, ALL_INSIDE, FULL),
        allow(Principal::System, ALL_INSIDE, FULL),
        allow(users(), ALL_INSIDE, READ_EXECUTE),
        allow(users(), CONTAINER_INHERIT, FILE_WRITE_DATA),
        allow(users(), CONTAINER_INHERIT, FILE_APPEND_DATA),
    ];
    assert!(!accepted(Place::Ancestor, &data_drive));
    assert!(!accepted(Place::Ancestor, &made_by_hand));
}

#[test]
fn each_right_alone_passes_or_refuses_by_place() {
    // (right, refuses an ancestor, refuses the state as found, refuses the state in use)
    let table = [
        (FILE_READ_DATA, false, false, true),
        (FILE_READ_EA, false, false, true),
        (READ, false, false, true),
        (GENERIC_READ, false, false, true),
        (READ_EXECUTE, false, false, true),
        (0x0000_0020, false, false, false), // FILE_TRAVERSE
        (0x0000_0080, false, false, false), // FILE_READ_ATTRIBUTES
        (0x0002_0000, false, false, false), // READ_CONTROL
        (0x0010_0000, false, false, false), // SYNCHRONIZE
        (GENERIC_EXECUTE, false, false, false),
        (FILE_APPEND_DATA, false, true, true),
        (FILE_WRITE_EA, false, true, true),
        (FILE_WRITE_DATA, true, true, true),
        (FILE_WRITE_ATTRIBUTES, true, true, true),
        (FILE_DELETE_CHILD, true, true, true),
        (DELETE, true, true, true),
        (WRITE_DAC, true, true, true),
        (WRITE_OWNER, true, true, true),
        (MODIFY, true, true, true),
        (FULL, true, true, true),
        (GENERIC_WRITE, true, true, true),
        (GENERIC_ALL, true, true, true),
        (0x0000_0200, true, true, true), // no meaning for a file: an unknown grant
    ];
    for (mask, ancestor, found, private) in table {
        for (place, refused) in [
            (Place::Ancestor, ancestor),
            (Place::Found, found),
            (Place::Private, private),
        ] {
            for who in [users(), Principal::Everyone, Principal::Anonymous] {
                // With a condition it may still allow: judged the same.
                for kind in [ACCESS_ALLOWED, ACCESS_ALLOWED_CALLBACK] {
                    let list = [entry(kind, who.clone(), 0, mask)];
                    assert_eq!(
                        !accepted(place, &list),
                        refused,
                        "{place:?} {who:?} {kind} {mask:#x}"
                    );
                }
            }
            // The policy's own accounts and the placeholders may hold anything.
            for who in [
                Principal::User,
                Principal::System,
                Principal::Administrators,
                Principal::CreatorOwner,
                Principal::OwnerRights,
            ] {
                assert!(
                    accepted(place, &[allow(who.clone(), 0, mask)]),
                    "{place:?} {who:?} {mask:#x}"
                );
            }
        }
    }
    let servicing = [allow(Principal::TrustedInstaller, 0, FULL)];
    assert!(accepted(Place::Ancestor, &servicing));
    assert!(!accepted(Place::Found, &servicing));
}

#[test]
fn win_01_an_earlier_denial_of_the_same_right_takes_the_grant_away() {
    for place in PLACES {
        for who in [users(), Principal::Everyone] {
            // The same SID, or Everyone, denied first: the grant gives nothing.
            for denied in [who.clone(), Principal::Everyone] {
                let list = [
                    deny(denied.clone(), FULL),
                    allow(Principal::User, 0, FULL),
                    allow(who.clone(), 0, MODIFY),
                ];
                assert!(accepted(place, &list), "{place:?} {who:?} {denied:?}");
            }
        }
        // Denied through a generic right.
        let generic = [deny(users(), GENERIC_ALL), allow(users(), 0, MODIFY)];
        assert!(accepted(place, &generic), "{place:?}");
        // Several denials add up.
        let parts = [
            deny(users(), GENERIC_WRITE | GENERIC_READ),
            deny(Principal::Everyone, DELETE | FILE_DELETE_CHILD),
            allow(users(), 0, MODIFY),
        ];
        assert!(accepted(place, &parts), "{place:?}");
        // What the denial leaves still counts.
        let partial = [deny(users(), GENERIC_WRITE), allow(users(), 0, MODIFY)];
        assert!(!accepted(place, &partial), "{place:?}"); // DELETE is left
    }
}

#[test]
fn win_01_a_denial_that_may_not_reach_every_account_does_not_count() {
    let grant = || allow(users(), 0, MODIFY);
    let cases = [
        ("after the grant", vec![grant(), deny(users(), FULL)]),
        (
            "of another group: an account may be in one and not in the other",
            vec![deny(signed_in(), FULL), grant()],
        ),
        (
            "of the user alone",
            vec![deny(Principal::User, FULL), grant()],
        ),
        (
            "with a condition",
            vec![entry(ACCESS_DENIED_CALLBACK, users(), 0, FULL), grant()],
        ),
        (
            "only for what is made inside",
            vec![
                entry(ACCESS_DENIED, users(), ALL_INSIDE | INHERIT_ONLY, FULL),
                grant(),
            ],
        ),
        (
            "of everyone, for the anonymous account",
            vec![
                deny(Principal::Everyone, FULL),
                allow(Principal::Anonymous, 0, MODIFY),
            ],
        ),
    ];
    for place in PLACES {
        for (what, list) in &cases {
            assert_eq!(
                judge_list(place, Some(list)),
                Err(Exposure::Entry),
                "{place:?} {what}"
            );
        }
    }
}

#[test]
fn an_inherited_entry_counts_and_an_inherit_only_one_does_not() {
    const INHERITED: u8 = 0x10;
    for place in PLACES {
        assert!(!accepted(place, &[allow(users(), INHERITED, MODIFY)]));
        assert!(!accepted(
            place,
            &[allow(users(), INHERITED | ALL_INSIDE, MODIFY)]
        ));
        for inside in [OBJECT_INHERIT, CONTAINER_INHERIT, ALL_INSIDE] {
            let list = [allow(users(), inside | INHERIT_ONLY, MODIFY)];
            assert!(accepted(place, &list), "{place:?} {inside}");
        }
    }
}

#[test]
fn win_05_what_cannot_be_evaluated_is_refused() {
    for place in PLACES {
        // No list at all: everyone has full access. An empty one gives nothing.
        assert_eq!(judge_list(place, None), Err(Exposure::NoList));
        assert_eq!(judge_list(place, Some(&[])), Ok(()));
        for kind in [5, 6, 11, 12, 17, UNREADABLE] {
            // Wherever it stands, and even next to a denial of everything.
            let unknown = entry(kind, Principal::User, 0, 0);
            let list = [
                deny(Principal::Everyone, FULL),
                allow(Principal::User, 0, FULL),
                unknown,
            ];
            assert_eq!(
                judge_list(place, Some(&list)),
                Err(Exposure::Entry),
                "{kind}"
            );
            assert!(!names_principal(kind));
        }
    }
}

#[test]
fn generic_rights_are_mapped_before_they_are_judged() {
    assert_eq!(file_rights(GENERIC_ALL), FILE_ALL_ACCESS);
    assert_eq!(file_rights(GENERIC_READ), FILE_GENERIC_READ);
    assert_eq!(file_rights(GENERIC_WRITE), FILE_GENERIC_WRITE);
    assert_eq!(file_rights(GENERIC_EXECUTE), FILE_GENERIC_EXECUTE);
    assert_eq!(
        file_rights(GENERIC_READ | DELETE),
        FILE_GENERIC_READ | DELETE
    );
}

#[test]
fn the_list_the_app_gives_is_one_full_entry_for_the_user() {
    // (how a folder or a file passes it on, the flags of its entry)
    for (inherit, flags) in [(ALL_INSIDE, ALL_INSIDE), (0, 0), (0, 0x10)] {
        assert!(is_owner_only(
            &[allow(Principal::User, flags, FULL)],
            inherit
        ));
    }
    for (inherit, list) in [
        (0, vec![]),
        (0, vec![allow(Principal::User, 0, READ)]),
        (0, vec![allow(Principal::User, INHERIT_ONLY, FULL)]),
        (0, vec![allow(users(), 0, FULL)]),
        (0, vec![deny(Principal::User, FULL)]),
        (ALL_INSIDE, default_profile()),
        // What is made in the folder would not be private from the start.
        (ALL_INSIDE, vec![allow(Principal::User, 0, FULL)]),
        (
            ALL_INSIDE,
            vec![allow(Principal::User, CONTAINER_INHERIT, FULL)],
        ),
    ] {
        assert!(!is_owner_only(&list, inherit), "{list:?}");
    }
}

/// The bytes of a SID written as `S-1-5-32-545`.
fn sid(text: &str) -> Vec<u8> {
    let mut parts = text.split('-').skip(2);
    let authority: u64 = parts.next().unwrap().parse().unwrap();
    let parts: Vec<u32> = parts.map(|p| p.parse().unwrap()).collect();
    let mut bytes = vec![1, u8::try_from(parts.len()).unwrap()];
    bytes.extend(&authority.to_be_bytes()[2..]);
    bytes.extend(parts.iter().flat_map(|p| p.to_le_bytes()));
    bytes
}

#[test]
fn a_sid_is_the_account_it_names_and_any_other_is_outside_the_policy() {
    let me = sid("S-1-5-21-1111111111-2222222222-3333333333-1001");
    for (text, who) in [
        ("S-1-5-18", Principal::System),
        ("S-1-5-32-544", Principal::Administrators),
        (
            "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464",
            Principal::TrustedInstaller,
        ),
        ("S-1-3-0", Principal::CreatorOwner),
        ("S-1-3-4", Principal::OwnerRights),
        ("S-1-1-0", Principal::Everyone),
        ("S-1-5-7", Principal::Anonymous),
        (
            "S-1-5-21-1111111111-2222222222-3333333333-1001",
            Principal::User,
        ),
    ] {
        assert_eq!(Principal::of(&sid(text), &me), who, "{text}");
    }
    assert_eq!(Principal::of(&sid("S-1-5-32-545"), &me), users());
    assert_eq!(Principal::of(&sid("S-1-5-11"), &me), signed_in());
    for other in [
        // Another account of the same machine or domain, its administrators group, a group
        // whose SID starts like a known one, another service.
        "S-1-5-21-1111111111-2222222222-3333333333-1002",
        "S-1-5-21-1111111111-2222222222-3333333333-512",
        "S-1-5-32",
        "S-1-5-18-1",
        "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478465",
    ] {
        let other = sid(other);
        assert_eq!(Principal::of(&other, &me), Principal::Other(other.clone()));
    }
    // Run by SYSTEM, the app's user is SYSTEM.
    let system = sid("S-1-5-18");
    assert_eq!(Principal::of(&system, &system), Principal::User);
}

#[test]
fn win_02_only_a_fixed_drive_may_hold_the_state() {
    // Every answer `GetDriveTypeW` documents, and one it does not.
    for (kind, name, accepted) in [
        (0, "DRIVE_UNKNOWN", false),
        (1, "DRIVE_NO_ROOT_DIR", false),
        (2, "DRIVE_REMOVABLE", false),
        (3, "DRIVE_FIXED", true),
        (4, "DRIVE_REMOTE", false),
        (5, "DRIVE_CDROM", false),
        (6, "DRIVE_RAMDISK", false),
        (7, "undocumented", false),
    ] {
        let expected = if accepted {
            Ok(())
        } else {
            Err(Exposure::Volume)
        };
        assert_eq!(judge_drive(kind), expected, "{name}");
    }
}

#[cfg(windows)]
#[test]
fn the_constants_are_the_win32_ones() {
    use windows_sys::Win32::Foundation as f;
    use windows_sys::Win32::Security as s;
    use windows_sys::Win32::Storage::FileSystem as fs;
    use windows_sys::Win32::System::SystemServices as ss;

    for (ours, theirs) in [
        (FILE_READ_DATA, fs::FILE_READ_DATA),
        (FILE_READ_DATA, fs::FILE_LIST_DIRECTORY),
        (FILE_WRITE_DATA, fs::FILE_WRITE_DATA),
        (FILE_WRITE_DATA, fs::FILE_ADD_FILE),
        (FILE_APPEND_DATA, fs::FILE_APPEND_DATA),
        (FILE_APPEND_DATA, fs::FILE_ADD_SUBDIRECTORY),
        (FILE_READ_EA, fs::FILE_READ_EA),
        (FILE_WRITE_EA, fs::FILE_WRITE_EA),
        (FILE_DELETE_CHILD, fs::FILE_DELETE_CHILD),
        (FILE_WRITE_ATTRIBUTES, fs::FILE_WRITE_ATTRIBUTES),
        (DELETE, fs::DELETE),
        (WRITE_DAC, fs::WRITE_DAC),
        (WRITE_OWNER, fs::WRITE_OWNER),
        (FILE_ALL_ACCESS, fs::FILE_ALL_ACCESS),
        (FILE_GENERIC_READ, fs::FILE_GENERIC_READ),
        (FILE_GENERIC_WRITE, fs::FILE_GENERIC_WRITE),
        (FILE_GENERIC_EXECUTE, fs::FILE_GENERIC_EXECUTE),
        (ACCESS_SYSTEM_SECURITY, ss::ACCESS_SYSTEM_SECURITY),
        (GENERIC_ALL, f::GENERIC_ALL),
        (GENERIC_EXECUTE, f::GENERIC_EXECUTE),
        (GENERIC_WRITE, f::GENERIC_WRITE),
        (GENERIC_READ, f::GENERIC_READ),
        (u32::from(ACCESS_ALLOWED), ss::ACCESS_ALLOWED_ACE_TYPE),
        (u32::from(ACCESS_DENIED), ss::ACCESS_DENIED_ACE_TYPE),
        (
            u32::from(ACCESS_ALLOWED_CALLBACK),
            ss::ACCESS_ALLOWED_CALLBACK_ACE_TYPE,
        ),
        (
            u32::from(ACCESS_DENIED_CALLBACK),
            ss::ACCESS_DENIED_CALLBACK_ACE_TYPE,
        ),
        (u32::from(OBJECT_INHERIT), s::OBJECT_INHERIT_ACE),
        (u32::from(CONTAINER_INHERIT), s::CONTAINER_INHERIT_ACE),
        (u32::from(INHERIT_ONLY), s::INHERIT_ONLY_ACE),
    ] {
        assert_eq!(ours, theirs);
    }
}
