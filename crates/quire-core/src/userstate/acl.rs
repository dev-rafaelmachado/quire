//! Owner-only access to the local state on Windows (USR-04), the counterpart of `0700` and
//! `0600` on Unix. The `user-state` folder and each of its files get a protected access list
//! (nothing inherited from the folder above) with one entry: full control for the user running
//! the app. The folder's entry is inherited by what is made in it later, so SQLite's journal and
//! the temporary file of a save are private from the start.
//!
//! This is the one place of the workspace allowed to use `unsafe` (the workspace lint is `deny`,
//! not `forbid`, for this module): `std` has no API for access lists, so the Win32 calls are
//! made here through `windows-sys`, each one checked, and nothing else.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::fmt;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    GetNamedSecurityInfoW, SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows_sys::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_FLAGS, ACL, ACL_REVISION, ACL_SIZE_INFORMATION, AclSizeInformation,
    AddAccessAllowedAceEx, CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION, EqualSid, GetAce,
    GetAclInformation, GetLengthSid, GetSecurityDescriptorControl, GetTokenInformation,
    InitializeAcl, OBJECT_INHERIT_ACE, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
    PSID, SE_DACL_PROTECTED, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::FILE_ALL_ACCESS;
use windows_sys::Win32::System::SystemServices::ACCESS_ALLOWED_ACE_TYPE;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// An access list that could not be set. The state is then not written at all rather than
/// left readable by others (fail closed); `UserStateError::from_io` reports it as such.
#[derive(Debug)]
pub(crate) struct NotPrivate(io::Error);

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

fn not_private(e: io::Error) -> io::Error {
    io::Error::new(e.kind(), NotPrivate(e))
}

/// Gives `dir` the owner-only list, inherited by the files and folders made in it later.
pub(crate) fn restrict_dir(dir: &Path) -> io::Result<()> {
    set_owner_only(dir, OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE).map_err(not_private)
}

/// Gives `file` the owner-only list, replacing whatever it had (a file copied in, or left by
/// an older version, keeps no wider access).
pub(crate) fn restrict_file(file: &Path) -> io::Result<()> {
    set_owner_only(file, 0).map_err(not_private)
}

/// What the access list of a path allows, as read back from the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Access {
    /// The list does not take entries from the folder above.
    pub protected: bool,
    /// Number of entries in the list.
    pub entries: u32,
    /// Every entry allows, and only the user running the app (and there is at least one).
    pub owner_only: bool,
}

/// The access list of `path` (USR-04 checks).
pub fn access_of(path: &Path) -> io::Result<Access> {
    let user = User::current()?;
    let name = wide(path)?;
    let mut dacl: *mut ACL = null_mut();
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: `name` is NUL-terminated; on success `dacl` points into `descriptor`, which the
    // system allocated and is freed below with `LocalFree`.
    let rc = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &mut dacl,
            null_mut(),
            &mut descriptor,
        )
    };
    if rc != ERROR_SUCCESS {
        return Err(win32(rc));
    }
    let access = read_access(descriptor, dacl, user.sid());
    // SAFETY: `descriptor` was allocated by `GetNamedSecurityInfoW` and is freed once.
    unsafe { LocalFree(descriptor) };
    access
}

fn read_access(descriptor: PSECURITY_DESCRIPTOR, dacl: *mut ACL, user: PSID) -> io::Result<Access> {
    let mut control = 0u16;
    let mut revision = 0u32;
    // SAFETY: `descriptor` is a valid security descriptor (see `access_of`).
    if unsafe { GetSecurityDescriptorControl(descriptor, &mut control, &mut revision) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let protected = control & SE_DACL_PROTECTED != 0;
    if dacl.is_null() {
        // No list at all: everyone has full access.
        return Ok(Access {
            protected,
            entries: 0,
            owner_only: false,
        });
    }
    let mut info = ACL_SIZE_INFORMATION::default();
    // SAFETY: `dacl` is a valid list and `info` has the size given.
    let ok = unsafe {
        GetAclInformation(
            dacl,
            (&raw mut info).cast::<c_void>(),
            size_of::<ACL_SIZE_INFORMATION>() as u32,
            AclSizeInformation,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut owner_only = info.AceCount > 0;
    for index in 0..info.AceCount {
        let mut ace: *mut c_void = null_mut();
        // SAFETY: `index` is below the count the list reported.
        if unsafe { GetAce(dacl, index, &mut ace) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let ace = ace.cast::<ACCESS_ALLOWED_ACE>();
        // SAFETY: every entry starts with its header; only an "allowed" entry is read further,
        // and its SID starts at `SidStart`.
        let mine = unsafe {
            u32::from((*ace).Header.AceType) == ACCESS_ALLOWED_ACE_TYPE
                && EqualSid((&raw mut (*ace).SidStart).cast::<c_void>(), user) != 0
        };
        owner_only &= mine;
    }
    Ok(Access {
        protected,
        entries: info.AceCount,
        owner_only,
    })
}

/// Replaces the access list of `path` with one protected entry for the current user.
fn set_owner_only(path: &Path, flags: ACE_FLAGS) -> io::Result<()> {
    let user = User::current()?;
    let acl = owner_only_acl(user.sid(), flags)?;
    let name = wide(path)?;
    // SAFETY: `name` is NUL-terminated and `acl` is a list built by `owner_only_acl`; only the
    // list is set (no owner, group or audit list).
    let rc = unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            acl.as_ptr().cast::<ACL>(),
            null(),
        )
    };
    if rc != ERROR_SUCCESS {
        return Err(win32(rc));
    }
    Ok(())
}

/// A list with one entry allowing everything to `sid`, in a buffer aligned for `ACL`.
fn owner_only_acl(sid: PSID, flags: ACE_FLAGS) -> io::Result<Vec<u64>> {
    // SAFETY: `sid` comes from the process token (see `User`).
    let sid_len = unsafe { GetLengthSid(sid) } as usize;
    // The header of the list, then the entry, whose last field (`SidStart`) is where the SID
    // begins; the size of a list is a multiple of 4.
    let size = (size_of::<ACL>() + size_of::<ACCESS_ALLOWED_ACE>() - size_of::<u32>() + sid_len)
        .next_multiple_of(4);
    let mut buf = vec![0u64; size.div_ceil(8)];
    let acl = buf.as_mut_ptr().cast::<ACL>();
    let size = u32::try_from(size).map_err(io::Error::other)?;
    // SAFETY: `buf` holds at least `size` bytes, aligned for `ACL`.
    let ok = unsafe {
        InitializeAcl(acl, size, ACL_REVISION) != 0
            && AddAccessAllowedAceEx(acl, ACL_REVISION, flags, FILE_ALL_ACCESS, sid) != 0
    };
    if !ok {
        return Err(io::Error::last_os_error());
    }
    Ok(buf)
}

/// The user running the app: the `TOKEN_USER` of the process token, with the SID it points to,
/// in one buffer aligned for it.
struct User {
    buf: Vec<u64>,
}

impl User {
    fn current() -> io::Result<Self> {
        let mut token: HANDLE = null_mut();
        // SAFETY: `GetCurrentProcess` returns a pseudo handle that needs no closing; `token` is
        // written on success and closed below.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let user = Self::of(token);
        // SAFETY: `token` was opened above and is closed once.
        unsafe { CloseHandle(token) };
        user
    }

    fn of(token: HANDLE) -> io::Result<Self> {
        let mut len = 0u32;
        // SAFETY: a call with no buffer only reports the size needed (and fails by design).
        unsafe { GetTokenInformation(token, TokenUser, null_mut(), 0, &mut len) };
        if (len as usize) < size_of::<TOKEN_USER>() {
            return Err(io::Error::last_os_error());
        }
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        // SAFETY: `buf` holds at least `len` bytes, aligned for `TOKEN_USER`.
        let ok = unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                buf.as_mut_ptr().cast::<c_void>(),
                len,
                &mut len,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { buf })
    }

    fn sid(&self) -> PSID {
        // SAFETY: `buf` holds the `TOKEN_USER` written by `GetTokenInformation`; its SID points
        // into the same buffer, which lives as long as `self`.
        unsafe { (*self.buf.as_ptr().cast::<TOKEN_USER>()).User.Sid }
    }
}

/// `path` as a NUL-terminated UTF-16 string.
fn wide(path: &Path) -> io::Result<Vec<u16>> {
    let mut name: Vec<u16> = path.as_os_str().encode_wide().collect();
    if name.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a path with a NUL character",
        ));
    }
    name.push(0);
    Ok(name)
}

fn win32(code: u32) -> io::Error {
    io::Error::from_raw_os_error(code as i32)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::process::Command;

    use super::{Access, access_of};
    use crate::userstate::navigation::{Navigation, NavigationStore};
    use crate::userstate::{create_private, ensure_dir, make_private};

    const OWNER_ONLY: Access = Access {
        protected: true,
        entries: 1,
        owner_only: true,
    };

    /// Grants read to Everyone (`S-1-1-0`) and to Users (`S-1-5-32-545`), inherited by what is
    /// made inside when `inherit`; SIDs, so the test does not depend on the system's language.
    pub(crate) fn open_to_others(path: &Path, inherit: bool) {
        let rights = if inherit { ":(OI)(CI)R" } else { ":R" };
        let out = Command::new("icacls")
            .arg(path)
            .arg("/grant")
            .arg(format!("*S-1-1-0{rights}"))
            .arg("/grant")
            .arg(format!("*S-1-5-32-545{rights}"))
            .output()
            .unwrap();
        assert!(out.status.success(), "icacls failed: {out:?}");
        let access = access_of(path).unwrap();
        assert!(!access.owner_only, "{}: {access:?}", path.display());
    }

    #[test]
    fn the_folder_and_its_files_are_private_even_in_a_folder_open_to_others() {
        // USR-04 on Windows: the folder made in a folder readable by other users, a file that
        // was already there with its own wider list, a file made later and a temporary file.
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
        let err = super::restrict_file(&tmp.path().join("missing")).unwrap_err();
        assert!(
            err.get_ref().is_some_and(|e| e.is::<super::NotPrivate>()),
            "{err:?}"
        );
        let state = crate::userstate::UserStateError::from_io("user-state", &err);
        assert_eq!(state.failure, crate::userstate::Failure::NotPrivate);
        assert_eq!(
            state.to_string(),
            "local state: cannot write user-state: not private"
        );
    }
}
