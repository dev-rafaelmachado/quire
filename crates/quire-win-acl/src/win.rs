//! The Win32 calls, compiled on Windows only: the one module of the workspace that allows
//! `unsafe` (TD-07). Each `unsafe` block holds one unsafe operation and says, in a `SAFETY:`
//! comment, why it holds; everything outside this module only sees the safe functions below.

use std::ffi::c_void;
use std::io;
use std::marker::PhantomData;
use std::mem::offset_of;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    GetNamedSecurityInfoW, SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows_sys::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_FLAGS, ACE_HEADER, ACL, ACL_REVISION, ACL_SIZE_INFORMATION,
    AclSizeInformation, AddAccessAllowedAceEx, CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION,
    EqualSid, GetAce, GetAclInformation, GetLengthSid, GetSecurityDescriptorControl,
    GetTokenInformation, InitializeAcl, IsWellKnownSid, OBJECT_INHERIT_ACE,
    OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SE_DACL_PROTECTED, TOKEN_QUERY, TOKEN_USER, TokenUser, WELL_KNOWN_SID_TYPE,
    WinBuiltinAdministratorsSid, WinCreatorOwnerRightsSid, WinCreatorOwnerSid, WinLocalSystemSid,
};
use windows_sys::Win32::Storage::FileSystem::FILE_ALL_ACCESS;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use crate::policy::{self, Entry, Principal};
use crate::{not_private, shared};

/// Gives `dir` the owner-only list, inherited by the files and folders made in it later.
/// It does not check who owns `dir`: call [`check_location`] first.
pub fn restrict_dir(dir: &Path) -> io::Result<()> {
    set_owner_only(dir, OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE).map_err(not_private)
}

/// Gives `file` the owner-only list, replacing whatever it had (a file copied in, or left by
/// an older version, keeps no wider access). It does not check who owns `file`: call
/// [`check_owner`] first.
pub fn restrict_file(file: &Path) -> io::Result<()> {
    set_owner_only(file, 0).map_err(not_private)
}

/// Refuses an object of the state (a file or a folder inside `user-state`) owned by anyone but
/// the user, SYSTEM or Administrators: its owner could change its list back at any time.
/// An owner that cannot be read is refused too ([`crate::NotPrivate`]).
pub fn check_owner(path: &Path) -> io::Result<()> {
    let user = User::current().map_err(not_private)?;
    let descriptor = Descriptor::of(path).map_err(not_private)?;
    let owner = descriptor.owner().map(|sid| sid.principal(&user));
    policy::judge_owner(owner).map_err(shared)
}

/// Refuses a location that other accounts control: [`check_owner`], and an access list that
/// lets anyone but the user, SYSTEM or Administrators make, delete or rename names in it or
/// change its list or owner ([`policy::judge_list`]). For the folder that holds `user-state`
/// and for `user-state` itself before it is narrowed.
pub fn check_location(path: &Path) -> io::Result<()> {
    let user = User::current().map_err(not_private)?;
    let descriptor = Descriptor::of(path).map_err(not_private)?;
    let owner = descriptor.owner().map(|sid| sid.principal(&user));
    policy::judge_owner(owner).map_err(shared)?;
    let entries = descriptor.entries(&user).map_err(not_private)?;
    policy::judge_list(entries.as_deref()).map_err(shared)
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
    /// The owner is the user, SYSTEM or Administrators ([`check_owner`] accepts it).
    pub trusted_owner: bool,
}

/// The owner and access list of `path` (USR-04 checks).
pub fn access_of(path: &Path) -> io::Result<Access> {
    let user = User::current()?;
    let descriptor = Descriptor::of(path)?;
    let protected = descriptor.protected()?;
    let trusted_owner = descriptor
        .owner()
        .is_some_and(|sid| sid.principal(&user).trusted());
    let Some(entries) = descriptor.entries(&user)? else {
        // No list at all: everyone has full access.
        return Ok(Access {
            protected,
            entries: 0,
            owner_only: false,
            trusted_owner,
        });
    };
    let owner_only = !entries.is_empty()
        && entries
            .iter()
            .all(|e| e.kind == policy::ACCESS_ALLOWED && e.principal == Principal::User);
    Ok(Access {
        protected,
        entries: u32::try_from(entries.len()).map_err(io::Error::other)?,
        owner_only,
        trusted_owner,
    })
}

/// A block the system allocated with `LocalAlloc` and handed to us, freed exactly once when
/// dropped, after every pointer into it (held by the [`Descriptor`] that owns it, and by the
/// [`Sid`]s that borrow that descriptor) is gone.
struct LocalBox(PSECURITY_DESCRIPTOR);

impl Drop for LocalBox {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was returned by `GetNamedSecurityInfoW`, which allocates it for
            // the caller to free with `LocalFree`; `LocalBox` is built only there, is not `Clone`
            // and frees it only here, once. Every pointer into the block lives in the owning
            // `Descriptor` or in values borrowing it, so none outlives this drop.
            unsafe { LocalFree(self.0) };
        }
    }
}

/// The owner and access list of a file or a folder, read with `GetNamedSecurityInfoW`. The
/// pointers point into `block` and are only used while `self` is alive.
struct Descriptor {
    owner: PSID,
    dacl: *const ACL,
    /// Declared last so it is dropped after the pointers into it (which need no drop anyway).
    block: LocalBox,
}

impl Descriptor {
    fn of(path: &Path) -> io::Result<Self> {
        let name = wide(path)?;
        let mut owner: PSID = null_mut();
        let mut dacl: *mut ACL = null_mut();
        let mut block: PSECURITY_DESCRIPTOR = null_mut();
        // SAFETY: `name` is a NUL-terminated UTF-16 string that outlives the call. `owner`,
        // `dacl` and `block` are locals valid for writes of a pointer; the group and the audit
        // list are not asked for, so their out pointers may be null. On success the system
        // allocates `block` (moved at once into a `LocalBox`, which frees it) and `owner` and
        // `dacl` point into it or are null.
        let rc = unsafe {
            GetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                &mut owner,
                null_mut(),
                &mut dacl,
                null_mut(),
                &mut block,
            )
        };
        if rc != ERROR_SUCCESS {
            // Nothing to free: the block is only ours on success.
            return Err(win32(rc));
        }
        Ok(Self {
            owner,
            dacl,
            block: LocalBox(block),
        })
    }

    /// The list does not take entries from the folder above.
    fn protected(&self) -> io::Result<bool> {
        let mut control = 0u16;
        let mut revision = 0u32;
        // SAFETY: `self.block.0` is the live descriptor returned by `GetNamedSecurityInfoW`;
        // `control` and `revision` are locals of the types the call writes.
        let ok = unsafe { GetSecurityDescriptorControl(self.block.0, &mut control, &mut revision) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(control & SE_DACL_PROTECTED != 0)
    }

    /// The owner, if the descriptor has one.
    fn owner(&self) -> Option<Sid<'_>> {
        (!self.owner.is_null()).then_some(Sid {
            ptr: self.owner,
            _descriptor: PhantomData,
        })
    }

    /// The entries of the access list, or `None` when there is no list (everyone has full
    /// access). The SID and mask of an entry are read only for the types laid out as
    /// `ACCESS_ALLOWED_ACE` ([`policy::names_principal`]); an entry of such a type too short
    /// for its SID is reported as another account with every right, so it is refused.
    fn entries(&self, user: &User) -> io::Result<Option<Vec<Entry>>> {
        if self.dacl.is_null() {
            return Ok(None);
        }
        let mut info = ACL_SIZE_INFORMATION::default();
        // SAFETY: `self.dacl` is not null and points to the list inside the live `block`;
        // `info` is a local `ACL_SIZE_INFORMATION`, valid for writes of exactly the size passed,
        // the size `AclSizeInformation` asks for.
        let ok = unsafe {
            GetAclInformation(
                self.dacl,
                (&raw mut info).cast::<c_void>(),
                size_of::<ACL_SIZE_INFORMATION>() as u32,
                AclSizeInformation,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut entries = Vec::with_capacity(info.AceCount as usize);
        for index in 0..info.AceCount {
            let mut ace: *mut c_void = null_mut();
            // SAFETY: `self.dacl` is the live list (see above), `index` is below the entry count
            // it reported, and `ace` is a local valid for writes of a pointer. On success `ace`
            // points to an entry inside the list, alive as long as `block`.
            if unsafe { GetAce(self.dacl, index, &mut ace) } == 0 {
                return Err(io::Error::last_os_error());
            }
            entries.push(self.entry(ace.cast::<u8>(), user));
        }
        Ok(Some(entries))
    }

    /// The entry at `ace`, a pointer returned by `GetAce` on this descriptor's list.
    fn entry(&self, ace: *const u8, user: &User) -> Entry {
        // SAFETY: `ace` points to an entry of the live list, and every entry, whatever its
        // type, starts with an `ACE_HEADER` the system wrote, so the bytes are initialised and
        // inside the list. Read unaligned, so nothing is assumed about the entry's alignment.
        let header = unsafe { ace.cast::<ACE_HEADER>().read_unaligned() };
        let refused = Entry {
            kind: header.AceType,
            flags: header.AceFlags,
            mask: policy::GENERIC_ALL,
            principal: Principal::Other,
        };
        if !policy::names_principal(header.AceType) {
            return refused;
        }
        // The entry is laid out as `ACCESS_ALLOWED_ACE`: header, mask, then the SID from
        // `SidStart` to the end of the entry (`AceSize` bytes from `ace`). Offsets and lengths are
        // checked against `AceSize` before anything past the header is read.
        let size = usize::from(header.AceSize);
        let sid_at = offset_of!(ACCESS_ALLOWED_ACE, SidStart);
        // The fixed part of a SID: revision, count of sub-authorities, 6-byte authority.
        const SID_FIXED: usize = 8;
        if size < sid_at + SID_FIXED {
            return refused;
        }
        let mask_at = ace.wrapping_add(offset_of!(ACCESS_ALLOWED_ACE, Mask));
        // SAFETY: the entry is `size` bytes from `ace`, inside the live list, and the mask lies
        // in it (`size` covers the header, the mask and more, checked above); read unaligned.
        let mask = unsafe { mask_at.cast::<u32>().read_unaligned() };
        let sid = ace.wrapping_add(sid_at);
        // SAFETY: byte 1 of the SID (its count of sub-authorities) lies inside the entry, as the
        // fixed 8 bytes of the SID do (checked above).
        let count = usize::from(unsafe { sid.wrapping_add(1).read() });
        if size < sid_at + SID_FIXED + 4 * count {
            return refused;
        }
        let sid = Sid {
            ptr: sid.cast_mut().cast::<c_void>(),
            _descriptor: PhantomData,
        };
        Entry {
            kind: header.AceType,
            flags: header.AceFlags,
            mask,
            principal: sid.principal(user),
        }
    }
}

/// A SID inside a live [`Descriptor`] (or its list), borrowed from it.
struct Sid<'a> {
    ptr: PSID,
    _descriptor: PhantomData<&'a Descriptor>,
}

impl Sid<'_> {
    fn principal(&self, user: &User) -> Principal {
        if self.equals(user.sid()) {
            Principal::User
        } else if self.is(WinLocalSystemSid) {
            Principal::System
        } else if self.is(WinBuiltinAdministratorsSid) {
            Principal::Administrators
        } else if self.is(WinCreatorOwnerSid) {
            Principal::CreatorOwner
        } else if self.is(WinCreatorOwnerRightsSid) {
            Principal::OwnerRights
        } else {
            Principal::Other
        }
    }

    fn equals(&self, other: PSID) -> bool {
        // SAFETY: `self.ptr` is a SID the system wrote in the live descriptor this `Sid`
        // borrows (whole: its length was checked against its entry, or it is the descriptor's
        // owner); `other` is the user's SID, in a `User` the caller holds for this call.
        unsafe { EqualSid(self.ptr, other) != 0 }
    }

    fn is(&self, kind: WELL_KNOWN_SID_TYPE) -> bool {
        // SAFETY: `self.ptr` is a whole SID in the live descriptor (see `equals`); the call only
        // reads it.
        unsafe { IsWellKnownSid(self.ptr, kind) != 0 }
    }
}

/// Replaces the access list of `path` with one protected entry for the current user.
fn set_owner_only(path: &Path, flags: ACE_FLAGS) -> io::Result<()> {
    let user = User::current()?;
    let acl = owner_only_acl(user.sid(), flags)?;
    let name = wide(path)?;
    // SAFETY: `name` is a NUL-terminated UTF-16 string and `acl` a list built and initialised by
    // `owner_only_acl`; both are owned by this function and outlive the call, which only reads
    // them. Only the list is set, so the owner, group and audit list pointers may be null.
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

/// A list with one entry allowing everything to `sid`, in a buffer of `u64`s.
///
/// Alignment: the Rust `ACL` type is five fields of at most 2 bytes, so Rust only needs 2; Win32
/// asks more of the buffer. `InitializeAcl` requires the length to be a multiple of a `DWORD`
/// (4 bytes) and the entries it lays out after the 8-byte header hold `DWORD` masks at `DWORD`
/// offsets from its start, so the start itself must be `DWORD`-aligned for those to be. A buffer
/// of `u64`s is 8-aligned, which covers both.
fn owner_only_acl(sid: PSID, flags: ACE_FLAGS) -> io::Result<Vec<u64>> {
    // SAFETY: `sid` is the valid SID inside the token buffer of a `User` that the caller keeps
    // alive for this whole function.
    let sid_len = unsafe { GetLengthSid(sid) } as usize;
    // The header of the list, then the entry, whose last field (`SidStart`) is where the SID
    // begins; the length of a list is a multiple of a `DWORD`.
    let size = (size_of::<ACL>() + size_of::<ACCESS_ALLOWED_ACE>() - size_of::<u32>() + sid_len)
        .next_multiple_of(size_of::<u32>());
    let mut buf = vec![0u64; size.div_ceil(size_of::<u64>())];
    let acl = buf.as_mut_ptr().cast::<ACL>();
    let size = u32::try_from(size).map_err(io::Error::other)?;
    // SAFETY: `acl` points to `buf`, which holds at least `size` bytes (`size.div_ceil(8)`
    // `u64`s) and is 8-aligned, more than both the Rust `ACL` (2) and Win32 (a `DWORD`, see
    // above) need; `size` is a multiple of 4; nothing else uses `buf` while the list is built.
    if unsafe { InitializeAcl(acl, size, ACL_REVISION) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `acl` is the list just initialised in `buf` with `size` bytes, room for its header
    // and this one entry (computed above, and checked by the call itself); `sid` is valid (see
    // `GetLengthSid` above) and is copied into the entry, so the list does not borrow it.
    if unsafe { AddAccessAllowedAceEx(acl, ACL_REVISION, flags, FILE_ALL_ACCESS, sid) } == 0 {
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
        // SAFETY: no argument and no precondition; the result is a pseudo handle for this
        // process that is always valid in it and needs no closing.
        let process = unsafe { GetCurrentProcess() };
        // SAFETY: `process` is the pseudo handle above and `token` a local valid for writes of a
        // handle. On success `token` is a handle this function owns, closed below exactly once;
        // on failure nothing was opened.
        if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let user = Self::of(token);
        // SAFETY: `token` was opened above, is not used after this line and is closed only
        // here; `user` owns a copy of what it needed (its own buffer), not the handle.
        unsafe { CloseHandle(token) };
        user
    }

    fn of(token: HANDLE) -> io::Result<Self> {
        let mut len = 0u32;
        // SAFETY: `token` is an open handle with `TOKEN_QUERY`; with a null buffer of length 0
        // the call writes nothing but `len` (a local), the size needed, and fails by design.
        unsafe { GetTokenInformation(token, TokenUser, null_mut(), 0, &mut len) };
        if (len as usize) < size_of::<TOKEN_USER>() {
            return Err(io::Error::last_os_error());
        }
        let mut buf = vec![0u64; (len as usize).div_ceil(size_of::<u64>())];
        // SAFETY: `token` is an open handle with `TOKEN_QUERY`; `buf` holds at least `len` bytes
        // (`len.div_ceil(8)` `u64`s), aligned for `TOKEN_USER` (8 bytes, its own alignment), and
        // the call writes at most `len` bytes into it; `len` is a local valid for writes.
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
        // SAFETY: `buf` is aligned for `TOKEN_USER`, at least its size (checked in `of`), and holds
        // the `TOKEN_USER` written by `GetTokenInformation`, so the read is of an initialised
        // value. The SID it points to lies in the same buffer, which is never changed after `of`
        // and lives as long as `self`: callers use the returned pointer only while they hold
        // `self`.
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
