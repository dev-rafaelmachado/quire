//! Which owners and which access-list entries leave a location private (see the crate
//! documentation), as pure functions over values read by the Win32 layer, so the rules are
//! tested on every system.
//!
//! The constants are the Win32 values (Microsoft Learn: "File Access Rights Constants",
//! "Generic Access Rights", "ACE_HEADER"), written here so the rules compile everywhere; a test
//! on Windows checks each one against `windows-sys`.

use crate::Exposure;

/// `FILE_WRITE_DATA`, on a folder `FILE_ADD_FILE`: make a file in it.
pub const FILE_WRITE_DATA: u32 = 0x0000_0002;
/// `FILE_APPEND_DATA`, on a folder `FILE_ADD_SUBDIRECTORY`: make a folder in it.
pub const FILE_APPEND_DATA: u32 = 0x0000_0004;
/// `FILE_DELETE_CHILD`: delete or rename anything in the folder, whatever its own list says.
pub const FILE_DELETE_CHILD: u32 = 0x0000_0040;
/// `DELETE`: delete or rename the object itself.
pub const DELETE: u32 = 0x0001_0000;
/// `WRITE_DAC`: change the access list.
pub const WRITE_DAC: u32 = 0x0004_0000;
/// `WRITE_OWNER`: take ownership.
pub const WRITE_OWNER: u32 = 0x0008_0000;
/// `FILE_ALL_ACCESS`, what `GENERIC_ALL` means for a file or a folder.
pub const FILE_ALL_ACCESS: u32 = 0x001F_01FF;
/// `FILE_GENERIC_WRITE`, what `GENERIC_WRITE` means for a file or a folder.
pub const FILE_GENERIC_WRITE: u32 = 0x0012_0116;
/// `GENERIC_ALL`.
pub const GENERIC_ALL: u32 = 0x1000_0000;
/// `GENERIC_WRITE`.
pub const GENERIC_WRITE: u32 = 0x4000_0000;

/// The rights that let an account change what a location holds or who may: an entry giving
/// any of them to another account refuses the location. Reading (`GENERIC_READ`,
/// `GENERIC_EXECUTE` and the file read rights) is not among them: it does not let anyone
/// replace the state, and the state's own folder and files are made owner-only anyway.
pub const CONTROL: u32 =
    FILE_WRITE_DATA | FILE_APPEND_DATA | FILE_DELETE_CHILD | DELETE | WRITE_DAC | WRITE_OWNER;

/// `ACCESS_ALLOWED_ACE_TYPE`.
pub const ACCESS_ALLOWED: u8 = 0;
/// `ACCESS_DENIED_ACE_TYPE`.
pub const ACCESS_DENIED: u8 = 1;
/// `ACCESS_ALLOWED_CALLBACK_ACE_TYPE`: allows when a condition holds, so counted as allowing.
pub const ACCESS_ALLOWED_CALLBACK: u8 = 9;
/// `ACCESS_DENIED_CALLBACK_ACE_TYPE`.
pub const ACCESS_DENIED_CALLBACK: u8 = 10;

/// `OBJECT_INHERIT_ACE`.
pub const OBJECT_INHERIT: u8 = 0x1;
/// `CONTAINER_INHERIT_ACE`: inherited by the folders made inside.
pub const CONTAINER_INHERIT: u8 = 0x2;
/// `INHERIT_ONLY_ACE`: does not count for the object itself, only for what inherits it.
pub const INHERIT_ONLY: u8 = 0x8;

/// Who a SID is, as far as the rules care.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Principal {
    /// The user running the app (the `TokenUser` of the process token).
    User,
    /// `SYSTEM` (`S-1-5-18`).
    System,
    /// `BUILTIN\Administrators` (`S-1-5-32-544`).
    Administrators,
    /// `CREATOR OWNER` (`S-1-3-0`): replaced by the creator of an object that inherits it.
    CreatorOwner,
    /// `OWNER RIGHTS` (`S-1-3-4`): whoever owns the object.
    OwnerRights,
    /// Anyone else: another account, a group such as `Users` or `Everyone`.
    Other,
}

impl Principal {
    /// May own and control the state: the user, SYSTEM or Administrators.
    pub fn trusted(self) -> bool {
        matches!(self, Self::User | Self::System | Self::Administrators)
    }

    /// May hold rights in a list: the trusted ones and the placeholders that stand for the
    /// creator or the owner (the user, or an owner already checked to be trusted).
    pub fn allowed_in_list(self) -> bool {
        self.trusted() || matches!(self, Self::CreatorOwner | Self::OwnerRights)
    }
}

/// One entry of an access list, as read from the system. `principal` and `mask` are only
/// meaningful for the types [`names_principal`] accepts; for other types they are not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// `AceType` of its header.
    pub kind: u8,
    /// `AceFlags` of its header.
    pub flags: u8,
    /// Its access mask.
    pub mask: u32,
    /// Its SID.
    pub principal: Principal,
}

/// Entry types laid out as `ACCESS_ALLOWED_ACE` (header, mask, SID): the allow and deny ones,
/// plain or with a condition. Their SID and mask are read; any other type is refused unread.
pub fn names_principal(kind: u8) -> bool {
    matches!(
        kind,
        ACCESS_ALLOWED | ACCESS_ALLOWED_CALLBACK | ACCESS_DENIED | ACCESS_DENIED_CALLBACK
    )
}

/// `mask` with the generic rights replaced by what they mean for a file or a folder.
pub fn file_rights(mask: u32) -> u32 {
    let mut rights = mask;
    if mask & GENERIC_ALL != 0 {
        rights |= FILE_ALL_ACCESS;
    }
    if mask & GENERIC_WRITE != 0 {
        rights |= FILE_GENERIC_WRITE;
    }
    rights
}

/// The owner of an object in the state or of the location: trusted, or refused. `None` is an
/// object without an owner, refused too.
pub fn judge_owner(owner: Option<Principal>) -> Result<(), Exposure> {
    match owner {
        Some(owner) if owner.trusted() => Ok(()),
        _ => Err(Exposure::Owner),
    }
}

/// The access list of the location (the folder holding `user-state`, or `user-state` itself):
/// `None` is no list at all.
pub fn judge_list(entries: Option<&[Entry]>) -> Result<(), Exposure> {
    let entries = entries.ok_or(Exposure::NoList)?;
    for entry in entries {
        // Counts for the object itself, or for a folder made in it (`user-state`, between its
        // creation and its own list).
        let applies = entry.flags & INHERIT_ONLY == 0 || entry.flags & CONTAINER_INHERIT != 0;
        let refused = match entry.kind {
            // Denying only takes rights away.
            ACCESS_DENIED | ACCESS_DENIED_CALLBACK => false,
            ACCESS_ALLOWED | ACCESS_ALLOWED_CALLBACK => {
                applies
                    && file_rights(entry.mask) & CONTROL != 0
                    && !entry.principal.allowed_in_list()
            }
            // An entry these rules do not read (object entries belong to directory objects,
            // not files): refused rather than guessed.
            _ => true,
        };
        if refused {
            return Err(Exposure::Entry);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allow(principal: Principal, flags: u8, mask: u32) -> Entry {
        Entry {
            kind: ACCESS_ALLOWED,
            flags,
            mask,
            principal,
        }
    }

    /// What `icacls` calls R, RX and M, the rights of a typical shared folder.
    const READ: u32 = 0x0012_0089;
    const READ_EXECUTE: u32 = 0x0012_00A9;
    const MODIFY: u32 = 0x0013_01BF;
    const CONTAINER: u8 = OBJECT_INHERIT | CONTAINER_INHERIT;

    #[test]
    fn only_the_user_system_and_administrators_may_own_the_state() {
        for owner in [
            Principal::User,
            Principal::System,
            Principal::Administrators,
        ] {
            assert_eq!(judge_owner(Some(owner)), Ok(()), "{owner:?}");
        }
        for owner in [
            Principal::Other,
            Principal::CreatorOwner,
            Principal::OwnerRights,
        ] {
            assert_eq!(judge_owner(Some(owner)), Err(Exposure::Owner), "{owner:?}");
        }
        assert_eq!(judge_owner(None), Err(Exposure::Owner));
    }

    #[test]
    fn a_profile_folder_is_accepted() {
        // The list of a folder under %LOCALAPPDATA%.
        let list = [
            allow(Principal::System, CONTAINER, FILE_ALL_ACCESS),
            allow(Principal::Administrators, CONTAINER, FILE_ALL_ACCESS),
            allow(Principal::User, CONTAINER, FILE_ALL_ACCESS),
        ];
        assert_eq!(judge_list(Some(&list)), Ok(()));
    }

    #[test]
    fn others_may_read_but_not_change_the_location() {
        let read = [
            allow(Principal::Other, CONTAINER, READ),
            allow(Principal::Other, 0, READ_EXECUTE),
            allow(Principal::Other, 0, 0xA000_0000), // GENERIC_READ | GENERIC_EXECUTE
        ];
        assert_eq!(judge_list(Some(&read)), Ok(()));
        for mask in [
            MODIFY,
            FILE_ALL_ACCESS,
            FILE_WRITE_DATA,
            FILE_APPEND_DATA,
            FILE_DELETE_CHILD,
            DELETE,
            WRITE_DAC,
            WRITE_OWNER,
            GENERIC_ALL,
            GENERIC_WRITE,
        ] {
            let list = [allow(Principal::Other, 0, mask)];
            assert_eq!(judge_list(Some(&list)), Err(Exposure::Entry), "{mask:#x}");
            // With a condition it may still allow: refused the same.
            let callback = [Entry {
                kind: ACCESS_ALLOWED_CALLBACK,
                ..list[0]
            }];
            assert_eq!(
                judge_list(Some(&callback)),
                Err(Exposure::Entry),
                "{mask:#x}"
            );
        }
    }

    #[test]
    fn placeholders_stand_for_the_owner_and_may_hold_any_right() {
        let list = [
            allow(
                Principal::CreatorOwner,
                CONTAINER | INHERIT_ONLY,
                GENERIC_ALL,
            ),
            allow(Principal::OwnerRights, 0, FILE_ALL_ACCESS),
        ];
        assert_eq!(judge_list(Some(&list)), Ok(()));
    }

    #[test]
    fn what_folders_made_inside_would_inherit_counts_and_what_only_files_inherit_does_not() {
        // The default list of a data drive's root: users may make folders in it, and own
        // whatever is made below; the root itself is refused.
        let inherited_by_folders = [allow(Principal::Other, CONTAINER | INHERIT_ONLY, MODIFY)];
        assert_eq!(
            judge_list(Some(&inherited_by_folders)),
            Err(Exposure::Entry)
        );
        let files_only = [allow(
            Principal::Other,
            OBJECT_INHERIT | INHERIT_ONLY,
            MODIFY,
        )];
        assert_eq!(judge_list(Some(&files_only)), Ok(()));
    }

    #[test]
    fn denying_entries_are_skipped_and_unknown_ones_refused() {
        let deny = [Entry {
            kind: ACCESS_DENIED,
            flags: 0,
            mask: FILE_ALL_ACCESS,
            principal: Principal::Other,
        }];
        assert_eq!(judge_list(Some(&deny)), Ok(()));
        for kind in [5, 6, 11, 12, 17] {
            let unknown = [Entry {
                kind,
                flags: 0,
                mask: 0,
                principal: Principal::Other,
            }];
            assert_eq!(judge_list(Some(&unknown)), Err(Exposure::Entry), "{kind}");
            assert!(!names_principal(kind));
        }
    }

    #[test]
    fn no_list_at_all_is_refused() {
        assert_eq!(judge_list(None), Err(Exposure::NoList));
        assert_eq!(judge_list(Some(&[])), Ok(()));
    }

    #[test]
    fn generic_rights_are_mapped() {
        assert_eq!(file_rights(GENERIC_ALL) & CONTROL, CONTROL);
        assert_eq!(
            file_rights(GENERIC_WRITE) & CONTROL,
            FILE_WRITE_DATA | FILE_APPEND_DATA
        );
        assert_eq!(file_rights(0x8000_0000) & CONTROL, 0); // GENERIC_READ
        assert_eq!(file_rights(0x2000_0000) & CONTROL, 0); // GENERIC_EXECUTE
    }

    #[cfg(windows)]
    #[test]
    fn the_constants_are_the_win32_ones() {
        use windows_sys::Win32::Foundation as f;
        use windows_sys::Win32::Security as s;
        use windows_sys::Win32::Storage::FileSystem as fs;
        use windows_sys::Win32::System::SystemServices as ss;

        assert_eq!(FILE_WRITE_DATA, fs::FILE_WRITE_DATA);
        assert_eq!(FILE_WRITE_DATA, fs::FILE_ADD_FILE);
        assert_eq!(FILE_APPEND_DATA, fs::FILE_APPEND_DATA);
        assert_eq!(FILE_APPEND_DATA, fs::FILE_ADD_SUBDIRECTORY);
        assert_eq!(FILE_DELETE_CHILD, fs::FILE_DELETE_CHILD);
        assert_eq!(DELETE, fs::DELETE);
        assert_eq!(WRITE_DAC, fs::WRITE_DAC);
        assert_eq!(WRITE_OWNER, fs::WRITE_OWNER);
        assert_eq!(FILE_ALL_ACCESS, fs::FILE_ALL_ACCESS);
        assert_eq!(FILE_GENERIC_WRITE, fs::FILE_GENERIC_WRITE);
        assert_eq!(GENERIC_ALL, f::GENERIC_ALL);
        assert_eq!(GENERIC_WRITE, f::GENERIC_WRITE);
        assert_eq!(u32::from(ACCESS_ALLOWED), ss::ACCESS_ALLOWED_ACE_TYPE);
        assert_eq!(u32::from(ACCESS_DENIED), ss::ACCESS_DENIED_ACE_TYPE);
        assert_eq!(
            u32::from(ACCESS_ALLOWED_CALLBACK),
            ss::ACCESS_ALLOWED_CALLBACK_ACE_TYPE
        );
        assert_eq!(
            u32::from(ACCESS_DENIED_CALLBACK),
            ss::ACCESS_DENIED_CALLBACK_ACE_TYPE
        );
        assert_eq!(u32::from(OBJECT_INHERIT), s::OBJECT_INHERIT_ACE);
        assert_eq!(u32::from(CONTAINER_INHERIT), s::CONTAINER_INHERIT_ACE);
        assert_eq!(u32::from(INHERIT_ONLY), s::INHERIT_ONLY_ACE);
    }
}
