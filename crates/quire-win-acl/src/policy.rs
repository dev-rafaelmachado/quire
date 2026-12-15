//! Which owners and which access-list entries leave a place private (see the crate
//! documentation), as pure functions over values read by the Win32 layer, so the rules are
//! tested on every system.
//!
//! **Effective access.** Windows walks a list in order and stops at the first entry that
//! settles each right; without a list everyone has full access
//! (<https://learn.microsoft.com/en-us/windows/win32/secauthz/how-dacls-control-access-to-an-object>).
//! The question here is not what the current account may do, but whether *any* account outside
//! the policy may do something harmful, and the groups of those accounts are not known. So an
//! allow entry counts unless an earlier denial certainly reaches every account it names: one
//! for the same SID, or for `Everyone`. Any other denial may or may not apply to them, which is
//! undecided, so the grant counts (refusing is the safe side).
//!
//! The constants are the Win32 values (Microsoft Learn: "File Access Rights Constants",
//! "Generic Access Rights", "ACE_HEADER"), written here so the rules compile everywhere; a test
//! on Windows checks each one against `windows-sys`.

use crate::Exposure;

/// `FILE_READ_DATA`, on a folder `FILE_LIST_DIRECTORY`: read the file, list the folder.
pub const FILE_READ_DATA: u32 = 0x0000_0001;
/// `FILE_WRITE_DATA`, on a folder `FILE_ADD_FILE`: make a file in it.
pub const FILE_WRITE_DATA: u32 = 0x0000_0002;
/// `FILE_APPEND_DATA`, on a folder `FILE_ADD_SUBDIRECTORY`: make a folder in it.
pub const FILE_APPEND_DATA: u32 = 0x0000_0004;
/// `FILE_READ_EA`: read the extended attributes.
pub const FILE_READ_EA: u32 = 0x0000_0008;
/// `FILE_WRITE_EA`: change the extended attributes.
pub const FILE_WRITE_EA: u32 = 0x0000_0010;
/// `FILE_DELETE_CHILD`: delete or rename anything in the folder, whatever its own list says.
pub const FILE_DELETE_CHILD: u32 = 0x0000_0040;
/// `FILE_WRITE_ATTRIBUTES`: change the attributes, or turn the object into a redirection.
pub const FILE_WRITE_ATTRIBUTES: u32 = 0x0000_0100;
/// `DELETE`: delete or rename the object itself.
pub const DELETE: u32 = 0x0001_0000;
/// `WRITE_DAC`: change the access list.
pub const WRITE_DAC: u32 = 0x0004_0000;
/// `WRITE_OWNER`: take ownership.
pub const WRITE_OWNER: u32 = 0x0008_0000;
/// `FILE_ALL_ACCESS`, what `GENERIC_ALL` means for a file or a folder.
pub const FILE_ALL_ACCESS: u32 = 0x001F_01FF;
/// `FILE_GENERIC_READ`, what `GENERIC_READ` means for a file or a folder.
pub const FILE_GENERIC_READ: u32 = 0x0012_0089;
/// `FILE_GENERIC_WRITE`, what `GENERIC_WRITE` means for a file or a folder.
pub const FILE_GENERIC_WRITE: u32 = 0x0012_0116;
/// `FILE_GENERIC_EXECUTE`, what `GENERIC_EXECUTE` means for a file or a folder.
pub const FILE_GENERIC_EXECUTE: u32 = 0x0012_00A0;
/// `ACCESS_SYSTEM_SECURITY`: the audit list, behind a privilege only administrators hold.
pub const ACCESS_SYSTEM_SECURITY: u32 = 0x0100_0000;
/// `GENERIC_ALL`.
pub const GENERIC_ALL: u32 = 0x1000_0000;
/// `GENERIC_EXECUTE`.
pub const GENERIC_EXECUTE: u32 = 0x2000_0000;
/// `GENERIC_WRITE`.
pub const GENERIC_WRITE: u32 = 0x4000_0000;
/// `GENERIC_READ`.
pub const GENERIC_READ: u32 = 0x8000_0000;

/// Every bit of a mask these rules know the meaning of.
const KNOWN: u32 = FILE_ALL_ACCESS
    | ACCESS_SYSTEM_SECURITY
    | GENERIC_ALL
    | GENERIC_EXECUTE
    | GENERIC_WRITE
    | GENERIC_READ;

/// What no account outside the policy may do to the volume root or to a folder on the way to
/// the state: delete, rename, redirect or take over that folder, or the one below it
/// (`FILE_DELETE_CHILD`; a root has no folder above to check, and every one of them has one
/// below).
///
/// Redirecting a folder takes `FILE_WRITE_ATTRIBUTES` or `FILE_WRITE_DATA`
/// (<https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-fsa/4aeefef8-92c3-4abc-af7a-a610caf8a165>),
/// so either refuses. `FILE_APPEND_DATA` alone (make a sibling folder, which the root of a
/// system drive allows to everyone who signs in) touches nothing that exists, and passes;
/// reading and traversing pass too.
pub const ANCESTOR: u32 =
    DELETE | WRITE_DAC | WRITE_OWNER | FILE_WRITE_ATTRIBUTES | FILE_WRITE_DATA | FILE_DELETE_CHILD;

/// What no account outside the policy may have been able to do to the folder or a file of the
/// state as found, before it is narrowed: what [`ANCESTOR`] lists, and adding or writing
/// anything in it. Such a place is refused, not repaired: what it holds cannot be trusted.
pub const FOUND: u32 = ANCESTOR | FILE_APPEND_DATA | FILE_WRITE_EA;

/// What no account outside the policy may do to the state once it is in use: the above, and
/// listing or reading it.
pub const PRIVATE: u32 = FOUND | FILE_READ_DATA | FILE_READ_EA;

/// `DRIVE_FIXED`, the one answer of `GetDriveTypeW` that names a disk of this computer
/// (<https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getdrivetypew>).
pub const DRIVE_FIXED: u32 = 3;

/// Whether a drive of this type, as `GetDriveTypeW` tells it, may hold the state: only a fixed
/// disk. A remote one, one the system cannot tell the type of, one that is not there, one that
/// can be taken to another computer (removable, CD-ROM) or that forgets what it holds (RAM
/// disk), and any type added later, are refused.
pub fn judge_drive(kind: u32) -> Result<(), Exposure> {
    if kind == DRIVE_FIXED {
        Ok(())
    } else {
        Err(Exposure::Volume)
    }
}

/// Where an object stands, which decides what it may allow others and who may own it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The volume root or a folder on the way to the state.
    Ancestor,
    /// The folder of the state or a file in it, as found.
    Found,
    /// The folder of the state or a file in it, in use.
    Private,
}

impl Place {
    /// The rights that refuse the object when an account outside the policy has any of them.
    pub fn forbidden(self) -> u32 {
        match self {
            Self::Ancestor => ANCESTOR,
            Self::Found => FOUND,
            Self::Private => PRIVATE,
        }
    }
}

/// `ACCESS_ALLOWED_ACE_TYPE`.
pub const ACCESS_ALLOWED: u8 = 0;
/// `ACCESS_DENIED_ACE_TYPE`.
pub const ACCESS_DENIED: u8 = 1;
/// `ACCESS_ALLOWED_CALLBACK_ACE_TYPE`: allows when a condition holds, so counted as allowing.
pub const ACCESS_ALLOWED_CALLBACK: u8 = 9;
/// `ACCESS_DENIED_CALLBACK_ACE_TYPE`: denies when a condition holds, so never counted on.
pub const ACCESS_DENIED_CALLBACK: u8 = 10;

/// No type of Windows: stands for an entry whose bytes do not hold what its type says. Like any
/// type these rules do not read, it refuses the object.
pub const UNREADABLE: u8 = 0xFF;

/// `OBJECT_INHERIT_ACE`: inherited by the files made inside.
pub const OBJECT_INHERIT: u8 = 0x1;
/// `CONTAINER_INHERIT_ACE`: inherited by the folders made inside.
pub const CONTAINER_INHERIT: u8 = 0x2;
/// `INHERIT_ONLY_ACE`: does not count for the object itself, only for what inherits it.
pub const INHERIT_ONLY: u8 = 0x8;

/// The sub-authorities of `NT SERVICE\TrustedInstaller` (`S-1-5-80-…`).
const TRUSTED_INSTALLER: [u32; 6] = [
    80,
    956_008_885,
    3_418_522_649,
    1_831_038_044,
    1_853_292_631,
    2_271_478_464,
];

/// Who a SID is, as far as the rules care.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Principal {
    /// The user running the app (the `TokenUser` of the process token).
    User,
    /// `SYSTEM` (`S-1-5-18`).
    System,
    /// `BUILTIN\Administrators` (`S-1-5-32-544`).
    Administrators,
    /// `NT SERVICE\TrustedInstaller`, the Windows servicing account, which owns the root of a
    /// system drive and the folders Windows installs.
    TrustedInstaller,
    /// `CREATOR OWNER` (`S-1-3-0`): replaced by the creator of an object that inherits it.
    CreatorOwner,
    /// `OWNER RIGHTS` (`S-1-3-4`): whoever owns the object.
    OwnerRights,
    /// `Everyone` (`S-1-1-0`): every account but the anonymous one.
    Everyone,
    /// `ANONYMOUS LOGON` (`S-1-5-7`).
    Anonymous,
    /// Anyone else, by the bytes of the SID: another account, or a group such as `Users`.
    Other(Vec<u8>),
}

impl Principal {
    /// Who the binary SID `sid` is, for an app run by the account `user` (also a SID). The
    /// known ones are in Microsoft Learn, "Well-known SIDs"
    /// (<https://learn.microsoft.com/en-us/windows/win32/secauthz/well-known-sids>); the
    /// servicing account's follows from its name, the same on every system.
    pub fn of(sid: &[u8], user: &[u8]) -> Self {
        // A revision 1 SID: its count of sub-authorities, its authority (6 bytes, big endian)
        // and the sub-authorities (little endian).
        let known = |authority: u8, parts: &[u32]| {
            let mut bytes = vec![1, parts.len() as u8, 0, 0, 0, 0, 0, authority];
            bytes.extend(parts.iter().flat_map(|part| part.to_le_bytes()));
            sid == bytes
        };
        if sid == user {
            Self::User
        } else if known(5, &[18]) {
            Self::System
        } else if known(5, &[32, 544]) {
            Self::Administrators
        } else if known(5, &TRUSTED_INSTALLER) {
            Self::TrustedInstaller
        } else if known(3, &[0]) {
            Self::CreatorOwner
        } else if known(3, &[4]) {
            Self::OwnerRights
        } else if known(1, &[0]) {
            Self::Everyone
        } else if known(5, &[7]) {
            Self::Anonymous
        } else {
            Self::Other(sid.to_vec())
        }
    }

    /// May own an object in `place`. SYSTEM and Administrators can take any file anyway
    /// (privileges), so owning it gives them nothing; the servicing account owns folders of
    /// Windows itself, never the state.
    pub fn may_own(&self, place: Place) -> bool {
        match self {
            Self::User | Self::System | Self::Administrators => true,
            Self::TrustedInstaller => place == Place::Ancestor,
            _ => false,
        }
    }

    /// May hold rights in the list of an object in `place`: who may own it, and the
    /// placeholders that stand for the creator or the owner (already checked).
    pub fn allowed_in_list(&self, place: Place) -> bool {
        self.may_own(place) || matches!(self, Self::CreatorOwner | Self::OwnerRights)
    }

    /// An entry for `self` certainly applies to every account `who` names.
    fn covers(&self, who: &Self) -> bool {
        self == who || (*self == Self::Everyone && *who != Self::Anonymous)
    }
}

/// One entry of an access list, as read from the system. `principal` and `mask` are only
/// meaningful for the types [`names_principal`] accepts; for other types they are not read.
#[derive(Debug, Clone, PartialEq, Eq)]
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
    [
        (GENERIC_ALL, FILE_ALL_ACCESS),
        (GENERIC_READ, FILE_GENERIC_READ),
        (GENERIC_WRITE, FILE_GENERIC_WRITE),
        (GENERIC_EXECUTE, FILE_GENERIC_EXECUTE),
    ]
    .into_iter()
    .filter(|(generic, _)| mask & generic != 0)
    .fold(mask, |rights, (generic, means)| (rights & !generic) | means)
}

/// The owner of an object in `place`: one that may own it, or refused (an owner may always
/// change the access list). `None` is an object without an owner, refused too.
pub fn judge_owner(place: Place, owner: Option<&Principal>) -> Result<(), Exposure> {
    match owner {
        Some(owner) if owner.may_own(place) => Ok(()),
        _ => Err(Exposure::Owner),
    }
}

/// The access list of an object in `place`: refused when an account outside the policy may
/// have a right [`Place::forbidden`] lists. `None` is no list at all.
pub fn judge_list(place: Place, entries: Option<&[Entry]>) -> Result<(), Exposure> {
    let entries = entries.ok_or(Exposure::NoList)?;
    // What each principal was denied so far, in the order of the list.
    let mut denied: Vec<(&Principal, u32)> = vec![];
    for entry in entries {
        // Only for what is made inside: the app gives what it makes a list of its own.
        if entry.flags & INHERIT_ONLY != 0 {
            continue;
        }
        match entry.kind {
            ACCESS_DENIED => denied.push((&entry.principal, file_rights(entry.mask))),
            // Its condition may not hold: nothing can be counted on.
            ACCESS_DENIED_CALLBACK => {}
            ACCESS_ALLOWED | ACCESS_ALLOWED_CALLBACK => {
                if entry.principal.allowed_in_list(place) {
                    continue;
                }
                let taken = denied
                    .iter()
                    .filter(|(who, _)| who.covers(&entry.principal))
                    .fold(0, |all, (_, mask)| all | mask);
                let left = file_rights(entry.mask) & !taken;
                if left & (place.forbidden() | !KNOWN) != 0 {
                    return Err(Exposure::Entry);
                }
            }
            // An entry these rules do not read (object entries belong to directory objects,
            // not files): refused rather than guessed.
            _ => return Err(Exposure::Entry),
        }
    }
    Ok(())
}

/// Whether a list is the one the app gives: one entry, allowing everything to the user alone,
/// inherited by what is made inside exactly as `inherit` says ([`OBJECT_INHERIT`] and
/// [`CONTAINER_INHERIT`] for a folder, 0 for a file).
pub fn is_owner_only(entries: &[Entry], inherit: u8) -> bool {
    let flags = OBJECT_INHERIT | CONTAINER_INHERIT | INHERIT_ONLY;
    matches!(entries, [only] if only.kind == ACCESS_ALLOWED
        && only.flags & flags == inherit
        && only.principal == Principal::User
        && file_rights(only.mask) & FILE_ALL_ACCESS == FILE_ALL_ACCESS)
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod tests;
