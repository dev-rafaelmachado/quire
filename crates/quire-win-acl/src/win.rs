//! The Win32 calls, compiled on Windows only: the one module of the workspace that allows
//! `unsafe` (TD-07). Each `unsafe` block holds one unsafe operation and says, in a `SAFETY:`
//! comment, why it holds; everything outside this module only sees the safe functions below.
//! What they read is judged elsewhere: the rules in [`crate::policy`], the way to the state in
//! `route`.

use std::ffi::{OsString, c_void};
use std::fs::File;
use std::io;
use std::mem::offset_of;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    GetSecurityInfo, SE_FILE_OBJECT, SetSecurityInfo,
};
use windows_sys::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_REVISION, ACL_SIZE_INFORMATION, AclSizeInformation,
    AddAccessAllowedAceEx, DACL_SECURITY_INFORMATION, GetAce, GetAclInformation, GetLengthSid,
    GetSecurityDescriptorControl, GetTokenInformation, InitializeAcl, InitializeSecurityDescriptor,
    OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SE_DACL_PROTECTED, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, SetSecurityDescriptorControl,
    SetSecurityDescriptorDacl, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    CREATE_NEW, CreateDirectoryW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_ID_INFO,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FileIdInfo,
    GetDriveTypeW, GetFileInformationByHandleEx, GetFinalPathNameByHandleW,
    GetVolumeInformationByHandleW, READ_CONTROL,
};
use windows_sys::Win32::System::SystemServices::{
    FILE_PERSISTENT_ACLS, SECURITY_DESCRIPTOR_REVISION,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use crate::policy::{self, Entry, Principal};

/// Who a file or a folder belongs to and what its access list says, as read from the system.
pub(crate) struct Security {
    /// `None` when it has no owner.
    pub(crate) owner: Option<Principal>,
    /// `None` when it has no list (everyone has full access).
    pub(crate) entries: Option<Vec<Entry>>,
    /// The list does not take entries from the folder above.
    pub(crate) protected: bool,
}

/// The owner and access list of `file`, opened with `READ_CONTROL`.
pub(crate) fn security(file: &File, user: &User) -> io::Result<Security> {
    let descriptor = Descriptor::of(file)?;
    let user = user.bytes();
    Ok(Security {
        owner: descriptor.owner(&user),
        entries: descriptor.entries(&user)?,
        protected: descriptor.protected()?,
    })
}

/// What tells an object from every other one of the computer, whatever its name: the serial
/// number of its volume and its number in it
/// (<https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_id_info>).
/// The number is not given to another object while this one is held open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Identity {
    pub(crate) volume: u64,
    object: [u8; 16],
}

pub(crate) fn identity(file: &File) -> io::Result<Identity> {
    let mut info = FILE_ID_INFO::default();
    // SAFETY: the handle is open for as long as `file` is borrowed; `info` is a local
    // `FILE_ID_INFO`, the type `FileIdInfo` asks for, valid for writes of the size passed.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            (&raw mut info).cast::<c_void>(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Identity {
        volume: info.VolumeSerialNumber,
        object: info.FileId.Identifier,
    })
}

/// Whether the file system `file` is in keeps and enforces access lists (NTFS and ReFS do, FAT
/// does not:
/// <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getvolumeinformationbyhandlew>).
pub(crate) fn keeps_lists(file: &File) -> io::Result<bool> {
    let mut flags = 0u32;
    // SAFETY: the handle is open for as long as `file` is borrowed; `flags` is a local valid for
    // writes; the other out pointers are optional and the lengths of the absent buffers are 0.
    let ok = unsafe {
        GetVolumeInformationByHandleW(
            file.as_raw_handle(),
            null_mut(),
            0,
            null_mut(),
            null_mut(),
            &mut flags,
            null_mut(),
            0,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(flags & FILE_PERSISTENT_ACLS != 0)
}

/// Whether `root` (`C:\`, with its backslash) is a disk of this computer: `DRIVE_FIXED`, so
/// neither remote, removable nor of a type the system cannot tell
/// (<https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getdrivetypew>).
pub(crate) fn is_fixed_drive(root: &Path) -> io::Result<bool> {
    // `Win32_System_WindowsProgramming`, a feature this crate does not need otherwise.
    const DRIVE_FIXED: u32 = 3;
    let name = wide(root)?;
    // SAFETY: `name` is a NUL-terminated UTF-16 string that outlives the call, which reads it.
    Ok(unsafe { GetDriveTypeW(name.as_ptr()) } == DRIVE_FIXED)
}

/// The path of `file` with every link and substituted drive resolved, as `\\?\C:\…`
/// (<https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getfinalpathnamebyhandlew>).
pub(crate) fn final_path(file: &File) -> io::Result<PathBuf> {
    let mut name = vec![0u16; 512];
    loop {
        let len = u32::try_from(name.len()).map_err(io::Error::other)?;
        // SAFETY: the handle is open for as long as `file` is borrowed; `name` holds `len`
        // UTF-16 units and the call writes no more than that. Flags 0: the normalised name
        // with a drive letter.
        let written =
            unsafe { GetFinalPathNameByHandleW(file.as_raw_handle(), name.as_mut_ptr(), len, 0) }
                as usize;
        if written == 0 {
            return Err(io::Error::last_os_error());
        }
        if written < name.len() {
            name.truncate(written);
            return Ok(PathBuf::from(OsString::from_wide(&name)));
        }
        // Too small: `written` is the size it needs, with the NUL.
        name.resize(written + 1, 0);
    }
}

/// Makes the folder `path` with the owner-only list, passed on to what is made inside, from
/// the start. `false`, changing nothing, when something has that name already.
pub(crate) fn create_dir(path: &Path, user: &User) -> io::Result<bool> {
    let name = wide(path)?;
    let inherit = policy::OBJECT_INHERIT | policy::CONTAINER_INHERIT;
    with_owner_only(user, inherit, |attributes| {
        // SAFETY: `name` is a NUL-terminated UTF-16 string and `attributes` points to whole
        // security attributes (see `with_owner_only`); both outlive the call, which reads them.
        if unsafe { CreateDirectoryW(name.as_ptr(), attributes) } != 0 {
            return Ok(true);
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(ERROR_ALREADY_EXISTS as i32) {
            return Ok(false);
        }
        Err(error)
    })
}

/// Makes the file `path`, open for writing, with the owner-only list from the start; fails
/// when something has that name already (`CREATE_NEW`, under which the list is applied:
/// <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew>).
pub(crate) fn create_file(path: &Path, user: &User) -> io::Result<File> {
    let name = wide(path)?;
    with_owner_only(user, 0, |attributes| {
        // SAFETY: `name` is a NUL-terminated UTF-16 string and `attributes` points to whole
        // security attributes (see `with_owner_only`); both outlive the call, which reads them.
        // The template handle is optional.
        let handle = unsafe {
            CreateFileW(
                name.as_ptr(),
                // Reading its attributes and its list back takes the other two.
                GENERIC_WRITE | FILE_READ_ATTRIBUTES | READ_CONTROL,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                attributes,
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `handle` is the valid file handle just opened, owned by no one else: the
        // `File` is its one owner and closes it.
        Ok(unsafe { File::from_raw_handle(handle) })
    })
}

/// Runs `make` with the attributes of an object private from the start: the owner-only list,
/// protected. The system adds nothing inherited to a list given this way
/// (<https://learn.microsoft.com/en-us/windows/win32/secauthz/dacl-for-a-new-object>: "unless
/// the SE_DACL_PROTECTED bit is set"). `make` only gets a pointer valid while it runs.
fn with_owner_only<T>(
    user: &User,
    inherit: u8,
    make: impl FnOnce(*const SECURITY_ATTRIBUTES) -> io::Result<T>,
) -> io::Result<T> {
    let acl = owner_only_acl(user.sid(), inherit)?;
    let mut descriptor = SECURITY_DESCRIPTOR::default();
    let target: PSECURITY_DESCRIPTOR = (&raw mut descriptor).cast::<c_void>();
    // SAFETY: `target` points to the local `descriptor`, valid for writes of its type, which is
    // the one this revision of the structure has.
    if unsafe { InitializeSecurityDescriptor(target, SECURITY_DESCRIPTOR_REVISION) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `target` is the descriptor just initialised; `acl` is a list built and initialised
    // by `owner_only_acl`, which the descriptor points to: it lives to the end of this function,
    // as the descriptor does.
    if unsafe { SetSecurityDescriptorDacl(target, 1, acl.as_ptr().cast::<ACL>(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `target` is the initialised descriptor; the call only changes its control bits.
    if unsafe { SetSecurityDescriptorControl(target, SE_DACL_PROTECTED, SE_DACL_PROTECTED) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: target,
        bInheritHandle: 0,
    };
    make(&attributes)
}

/// Replaces the access list of `file`, opened with `WRITE_DAC` and `READ_CONTROL`, with one
/// protected entry for `user`, which what is made inside inherits as `inherit` says. By
/// handle, so it is the object judged that changes. Objects already in a folder get only the
/// inheritable entry and only where their list is not protected
/// (<https://learn.microsoft.com/en-us/windows/win32/api/aclapi/nf-aclapi-setsecurityinfo>).
pub(crate) fn set_owner_only(file: &File, user: &User, inherit: u8) -> io::Result<()> {
    let acl = owner_only_acl(user.sid(), inherit)?;
    // SAFETY: the handle is open for as long as `file` is borrowed; `acl` is a list built and
    // initialised by `owner_only_acl`, owned by this function, and outlives the call, which only
    // reads it. Only the list is set, so the owner, group and audit list pointers may be null.
    let rc = unsafe {
        SetSecurityInfo(
            file.as_raw_handle(),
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

/// A block the system allocated with `LocalAlloc` and handed to us, freed exactly once when
/// dropped, after every pointer into it (held by the [`Descriptor`] that owns it) is gone.
struct LocalBox(PSECURITY_DESCRIPTOR);

impl Drop for LocalBox {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was returned by `GetSecurityInfo`, which allocates it for the
            // caller to free with `LocalFree`; `LocalBox` is built only there, is not `Clone`
            // and frees it only here, once. Every pointer into the block lives in the owning
            // `Descriptor`, so none outlives this drop.
            unsafe { LocalFree(self.0) };
        }
    }
}

/// The owner and access list of a file or a folder, read with `GetSecurityInfo`. The pointers
/// point into `block` and are only used while `self` is alive.
struct Descriptor {
    owner: PSID,
    dacl: *const ACL,
    /// Declared last so it is dropped after the pointers into it (which need no drop anyway).
    block: LocalBox,
}

impl Descriptor {
    fn of(file: &File) -> io::Result<Self> {
        let mut owner: PSID = null_mut();
        let mut dacl: *mut ACL = null_mut();
        let mut block: PSECURITY_DESCRIPTOR = null_mut();
        // SAFETY: the handle is open for as long as `file` is borrowed. `owner`, `dacl` and
        // `block` are locals valid for writes of a pointer; the group and the audit list are not
        // asked for, so their out pointers may be null. On success the system allocates `block`
        // (moved at once into a `LocalBox`, which frees it) and `owner` and `dacl` point into it
        // or are null.
        let rc = unsafe {
            GetSecurityInfo(
                file.as_raw_handle(),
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
        // SAFETY: `self.block.0` is the live descriptor returned by `GetSecurityInfo`; `control`
        // and `revision` are locals of the types the call writes.
        let ok = unsafe { GetSecurityDescriptorControl(self.block.0, &mut control, &mut revision) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(control & SE_DACL_PROTECTED != 0)
    }

    /// The owner, if the descriptor has one.
    fn owner(&self, user: &[u8]) -> Option<Principal> {
        if self.owner.is_null() {
            return None;
        }
        // SAFETY: not null, so the owner's SID, written whole by the system in the live `block`.
        let sid = unsafe { sid_bytes(self.owner) };
        Some(Principal::of(&sid, user))
    }

    /// The entries of the access list, or `None` when there is no list (everyone has full
    /// access). The SID and mask of an entry are read only for the types laid out as
    /// `ACCESS_ALLOWED_ACE` ([`policy::names_principal`]); an entry of such a type too short
    /// for its SID is [`policy::UNREADABLE`], so it refuses the object.
    fn entries(&self, user: &[u8]) -> io::Result<Option<Vec<Entry>>> {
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
    fn entry(&self, ace: *const u8, user: &[u8]) -> Entry {
        // SAFETY: `ace` points to an entry of the live list, and every entry, whatever its
        // type, starts with an `ACE_HEADER` the system wrote, so the bytes are initialised and
        // inside the list. Read unaligned, so nothing is assumed about the entry's alignment.
        let header = unsafe { ace.cast::<ACE_HEADER>().read_unaligned() };
        let unread = |kind| Entry {
            kind,
            flags: header.AceFlags,
            mask: policy::GENERIC_ALL,
            principal: Principal::Other(vec![]),
        };
        if !policy::names_principal(header.AceType) {
            return unread(header.AceType);
        }
        // The entry is laid out as `ACCESS_ALLOWED_ACE`: header, mask, then the SID from
        // `SidStart` to the end of the entry (`AceSize` bytes from `ace`). Offsets and lengths are
        // checked against `AceSize` before anything past the header is read.
        let size = usize::from(header.AceSize);
        let sid_at = offset_of!(ACCESS_ALLOWED_ACE, SidStart);
        // The fixed part of a SID: revision, count of sub-authorities, 6-byte authority.
        const SID_FIXED: usize = 8;
        if size < sid_at + SID_FIXED {
            return unread(policy::UNREADABLE);
        }
        let mask_at = ace.wrapping_add(offset_of!(ACCESS_ALLOWED_ACE, Mask));
        // SAFETY: the entry is `size` bytes from `ace`, inside the live list, and the mask lies
        // in it (`size` covers the header, the mask and more, checked above); read unaligned.
        let mask = unsafe { mask_at.cast::<u32>().read_unaligned() };
        let sid = ace.wrapping_add(sid_at);
        // SAFETY: byte 1 of the SID (its count of sub-authorities) lies inside the entry, as the
        // fixed 8 bytes of the SID do (checked above).
        let count = usize::from(unsafe { sid.wrapping_add(1).read() });
        let length = SID_FIXED + 4 * count;
        if size < sid_at + length {
            return unread(policy::UNREADABLE);
        }
        // SAFETY: the `length` bytes of the SID lie inside the entry (checked above), which the
        // system wrote and nothing changes while `block` is alive; copied before it is freed.
        let sid = unsafe { std::slice::from_raw_parts(sid, length) };
        Entry {
            kind: header.AceType,
            flags: header.AceFlags,
            mask,
            principal: Principal::of(sid, user),
        }
    }
}

/// A copy of the bytes of `sid`.
///
/// # Safety
///
/// `sid` points to a whole SID that stays alive and unchanged during the call.
unsafe fn sid_bytes(sid: PSID) -> Vec<u8> {
    // SAFETY: a whole SID (the caller's promise); the call reads its count of sub-authorities.
    let length = unsafe { GetLengthSid(sid) } as usize;
    // SAFETY: `length` is the size of that SID, every byte of which is written, and it stays as
    // it is during the call (the caller's promise); the bytes are copied here.
    unsafe { std::slice::from_raw_parts(sid.cast::<u8>(), length) }.to_vec()
}

/// A list with one entry allowing everything to `sid`, in a buffer of `u64`s.
///
/// Alignment: the Rust `ACL` type is five fields of at most 2 bytes, so Rust only needs 2; Win32
/// asks more of the buffer. `InitializeAcl` requires the length to be a multiple of a `DWORD`
/// (4 bytes) and the entries it lays out after the 8-byte header hold `DWORD` masks at `DWORD`
/// offsets from its start, so the start itself must be `DWORD`-aligned for those to be. A buffer
/// of `u64`s is 8-aligned, which covers both.
fn owner_only_acl(sid: PSID, flags: u8) -> io::Result<Vec<u64>> {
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
    if unsafe {
        AddAccessAllowedAceEx(
            acl,
            ACL_REVISION,
            u32::from(flags),
            policy::FILE_ALL_ACCESS,
            sid,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(buf)
}

/// The user running the app: the `TOKEN_USER` of the process token, with the SID it points to,
/// in one buffer aligned for it.
pub(crate) struct User {
    buf: Vec<u64>,
}

impl User {
    pub(crate) fn current() -> io::Result<Self> {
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

    /// The bytes of its SID.
    fn bytes(&self) -> Vec<u8> {
        // SAFETY: the SID of `sid`, written whole by `GetTokenInformation`, in the buffer of
        // `self`, borrowed for this call.
        unsafe { sid_bytes(self.sid()) }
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
