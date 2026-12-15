//! Owner-only access to Quire's local state on Windows (USR-04), the counterpart of `0700` and
//! `0600` on Unix, and the refusal of a location that cannot be made private.
//!
//! **Protecting.** [`restrict_dir`] and [`restrict_file`] give the `user-state` folder and each of
//! its files a protected access list (nothing inherited from the folder above) with one entry:
//! full control for the user running the app. The folder's entry is inherited by what is made in
//! it later, so SQLite's journal and the temporary file of a save are private from the start.
//!
//! **Refusing.** An access list alone does not make a location private: the owner of an object
//! may always change its list, and whoever may write in, or change the list of, the folder above
//! can delete, rename or replace the names in it. So the state is refused, not written, when
//! ([`check_location`], for the folder that holds `user-state` and `user-state` itself;
//! [`check_owner`], for every object inside):
//!
//! - its **owner** is not a trusted principal: the user running the app (the `TokenUser` of the
//!   process token), `SYSTEM` (`S-1-5-18`) or `BUILTIN\Administrators` (`S-1-5-32-544`).
//!   Administrators is there because an elevated process of an administrator creates objects
//!   owned by that group, not by the user ("If members of the group create other objects, such
//!   as files, the default owner is the Administrators group",
//!   <https://learn.microsoft.com/en-us/windows-server/identity/ad-ds/manage/understand-security-groups>;
//!   a non-elevated one, under UAC, uses the user,
//!   <https://learn.microsoft.com/en-us/previous-versions/troubleshoot/windows-server/default-owner-objects-created-members-administrators-group-not-available>).
//!   SYSTEM and the Administrators group can take any file anyway (privileges), so owning it
//!   gives no one any access they lack. Any other owner, an ordinary account or a group such as
//!   `Users`, is refused, and so is an object whose owner cannot be read;
//! - (location only) its access list is missing (everyone has full access), or holds an entry
//!   [`policy`] cannot read, or an allow entry that gives a right controlling names
//!   ([`policy::CONTROL`]: add a file or a folder, delete a child, delete, change the list, take
//!   ownership, after mapping `GENERIC_ALL` and `GENERIC_WRITE`) to any SID but the trusted
//!   principals and the placeholders `CREATOR OWNER` (`S-1-3-0`, replaced by the creator, the
//!   user, when inherited) and `OWNER RIGHTS` (`S-1-3-4`, the owner, already checked). Only entries
//!   that count for the object itself or are inherited by a folder made in it are read; deny
//!   entries only take rights away and are skipped (which can refuse a location they would
//!   have made safe: refusing is the safe side).
//!
//! **`unsafe`.** This crate is the one place of the workspace allowed to use `unsafe`, a
//! provisional exception recorded in TD-07 of `.specs/features/quire-v0-4/design.md` (subject
//! to the author's veto): `std` has no API for access lists, so the Win32 calls are made here
//! through `windows-sys`, each one checked. The workspace lints `forbid` it everywhere else, so
//! the compiler is the guarantee; this crate denies it and only its `win` and `folder`
//! modules, compiled on Windows only, allow it back. On other systems the crate holds only the
//! pure [`policy`] (whose tests run there too) and the error types. Each `unsafe` block holds one unsafe
//! operation and says, in a `SAFETY:` comment, why it holds.
//!
//! **Open folders.** The `folder` module (Windows only, the same rules for `unsafe`) lists a
//! folder and deletes a file through a handle that is already open, which `std` cannot do: the
//! scope check of `quire-core` needs it so a folder swapped for a junction is never followed.

#![deny(
    clippy::undocumented_unsafe_blocks,
    clippy::multiple_unsafe_ops_per_block
)]

use std::fmt;
use std::io;

pub mod policy;

#[cfg(windows)]
#[allow(unsafe_code)]
mod win;

#[cfg(windows)]
pub use win::{Access, access_of, check_location, check_owner, restrict_dir, restrict_file};

/// SKI-51: folders listed and files deleted through an open handle.
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod folder;

/// An access list that could not be set, or read to be checked. The state is then not written
/// at all rather than left readable by others (fail closed).
#[derive(Debug)]
pub struct NotPrivate(pub io::Error);

impl fmt::Display for NotPrivate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot make it private to your user: {}", self.0)
    }
}

impl std::error::Error for NotPrivate {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

/// What lets another account control a location (see the crate documentation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exposure {
    /// Owned by someone other than the user, SYSTEM or Administrators.
    Owner,
    /// An entry of its access list lets another account change its names or its list.
    Entry,
    /// It has no access list at all: everyone has full access.
    NoList,
}

/// A location refused because another account controls it: nothing is written there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shared(pub Exposure);

impl fmt::Display for Shared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let why = match self.0 {
            Exposure::Owner => "it is owned by another account",
            Exposure::Entry => "its access list lets another account change it",
            Exposure::NoList => "it has no access list",
        };
        write!(f, "other users can change it: {why}")
    }
}

impl std::error::Error for Shared {}

/// `e` as a [`NotPrivate`] error, keeping its kind.
pub fn not_private(e: io::Error) -> io::Error {
    io::Error::new(e.kind(), NotPrivate(e))
}

/// A [`Shared`] refusal as an I/O error ("permission denied").
pub fn shared(exposure: Exposure) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, Shared(exposure))
}
