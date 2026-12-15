//! Owner-only access to Quire's local state on Windows (USR-04), the counterpart of `0700` and
//! `0600` on Unix, and the refusal of a location that cannot be made private.
//!
//! **Protecting.** The `user-state` folder and each of its files have a protected access list
//! (nothing inherited from the folder above) with one entry: full control for the user running
//! the app. They are made with it, not narrowed afterwards, and the folder's entry is inherited
//! by what SQLite makes in it, so its journal is private from the start.
//!
//! **Refusing.** An access list alone does not make a location private: whoever may change,
//! rename or redirect a folder above it decides what its name leads to. So [`Route::open`] judges
//! every folder from the volume root down, by the open object and not by its name, and keeps
//! them open while the state is in use. The state is refused, not written, when any of them, or
//! the state as found, has one of these ([`Exposure`]):
//!
//! - an **owner** outside the policy: anyone but the user running the app (the `TokenUser` of
//!   the process token), `SYSTEM` (`S-1-5-18`), `BUILTIN\Administrators` (`S-1-5-32-544`) or,
//!   above the state only, `NT SERVICE\TrustedInstaller`, which owns the folders of Windows.
//!   Administrators is there because an elevated process of an administrator creates objects
//!   owned by that group, not by the user ("If members of the group create other objects, such
//!   as files, the default owner is the Administrators group",
//!   <https://learn.microsoft.com/en-us/windows-server/identity/ad-ds/manage/understand-security-groups>;
//!   a non-elevated one, under UAC, uses the user,
//!   <https://learn.microsoft.com/en-us/previous-versions/troubleshoot/windows-server/default-owner-objects-created-members-administrators-group-not-available>).
//!   SYSTEM and the Administrators group can take any file anyway (privileges), so owning it
//!   gives no one any access they lack;
//! - an **access list** that gives an account outside the policy a right that matters there
//!   ([`policy::ANCESTOR`], [`policy::FOUND`], [`policy::PRIVATE`]), that is missing (everyone
//!   has full access), or with an entry the rules cannot read;
//! - a **redirection** (junction, symbolic link, mounted folder) on the way;
//! - a **volume** that is not a disk of this computer under its own letter, or that does not
//!   keep access lists.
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
mod route;
#[cfg(windows)]
#[allow(unsafe_code)]
mod win;

#[cfg(windows)]
pub use route::{Access, Route, access_of, create_file, protect};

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

/// Why a location cannot hold the state (see the crate documentation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exposure {
    /// Owned by an account outside the policy.
    Owner,
    /// Its access list lets another account change it, or has an entry that cannot be evaluated.
    Entry,
    /// It has no access list at all: everyone has full access.
    NoList,
    /// A junction, a symbolic link or a mounted folder, or a name that leads to another object
    /// than the one judged.
    Redirected,
    /// Not on a disk of this computer that keeps access lists.
    Volume,
    /// Other accounts could read it, and something has it open.
    InUse,
}

/// A location refused for what it is: nothing is written there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shared(pub Exposure);

impl fmt::Display for Shared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            Exposure::Owner => "other users can change it: it is owned by another account",
            Exposure::Entry => "other users can change it: its access list lets another account",
            Exposure::NoList => "other users can change it: it has no access list",
            Exposure::Redirected => "its path leads somewhere else",
            Exposure::Volume => "it is not on a local disk that keeps access lists",
            Exposure::InUse => "other users could read it and it is open elsewhere",
        })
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
