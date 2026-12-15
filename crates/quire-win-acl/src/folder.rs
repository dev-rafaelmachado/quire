//! An open folder, listed and changed through its handle (SKI-51), compiled on Windows only.
//!
//! `std` lists a folder by its path, so a junction put in its place between a check and the
//! listing is followed. These calls work on a handle that is already open: what it is does not
//! change when the path starts to lead somewhere else. Like [`crate`]'s `win` module, each
//! `unsafe` block holds one unsafe operation with its `SAFETY:` comment (TD-07).

use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::mem::{offset_of, size_of};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;

use windows_sys::Win32::Foundation::ERROR_NO_MORE_FILES;
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_DISPOSITION_INFO, FILE_FULL_DIR_INFO, FileDispositionInfo, FileFullDirectoryInfo,
    FileFullDirectoryRestartInfo, GetFileInformationByHandle, GetFileInformationByHandleEx,
    GetFinalPathNameByHandleW, SetFileInformationByHandle,
};

/// What an entry of a folder is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    File,
    Folder,
    /// A junction or a symbolic link, to a file or to a folder.
    Link,
}

/// Bytes asked for at a time. A name has at most 255 UTF-16 units, so one entry always fits.
const BUFFER: usize = 64 * 1024;

/// The bit of a reparse tag that says the item stands for another one (junction, symbolic link),
/// as opposed to a file kept by a cloud or deduplication driver.
const NAME_SURROGATE: u32 = 0x2000_0000;

/// The names in the open folder `folder` (opened with at least `FILE_LIST_DIRECTORY`) and what
/// each one is, without `.` and `..`.
pub fn list_open(folder: &File) -> io::Result<Vec<(OsString, ItemKind)>> {
    // `u64` so the buffer is aligned for the structure.
    let mut buffer = vec![0u64; BUFFER / size_of::<u64>()];
    let mut out = Vec::new();
    let mut class = FileFullDirectoryRestartInfo;
    loop {
        // SAFETY: the handle is open for as long as `folder` is borrowed, and the pointer and the
        // size are those of `buffer`, writable memory aligned for `FILE_FULL_DIR_INFO`.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                folder.as_raw_handle(),
                class,
                buffer.as_mut_ptr().cast(),
                BUFFER as u32,
            )
        };
        if ok == 0 {
            let e = io::Error::last_os_error();
            return match e.raw_os_error() {
                Some(code) if code == ERROR_NO_MORE_FILES as i32 => Ok(out),
                _ => Err(e),
            };
        }
        class = FileFullDirectoryInfo;
        let bytes: Vec<u8> = buffer.iter().flat_map(|w| w.to_ne_bytes()).collect();
        entries(&bytes, &mut out)?;
    }
}

/// Reads the `FILE_FULL_DIR_INFO` entries of `bytes`, each one at the offset the one before
/// gives. Every read is checked against the length of the buffer.
fn entries(bytes: &[u8], out: &mut Vec<(OsString, ItemKind)>) -> io::Result<()> {
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "malformed folder listing");
    let word = |at: usize| -> io::Result<u32> {
        let b = bytes.get(at..at + 4).ok_or_else(bad)?;
        Ok(u32::from_ne_bytes([b[0], b[1], b[2], b[3]]))
    };
    let mut at = 0usize;
    loop {
        let attributes = word(at + offset_of!(FILE_FULL_DIR_INFO, FileAttributes))?;
        let len = word(at + offset_of!(FILE_FULL_DIR_INFO, FileNameLength))? as usize;
        let from = at + offset_of!(FILE_FULL_DIR_INFO, FileName);
        let units: Vec<u16> = bytes
            .get(from..from + len)
            .ok_or_else(bad)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_ne_bytes(*c))
            .collect();
        let name = OsString::from_wide(&units);
        if name != "." && name != ".." {
            // For a reparse point `EaSize` holds its tag.
            let tag = word(at + offset_of!(FILE_FULL_DIR_INFO, EaSize))?;
            let link = attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 && tag & NAME_SURROGATE != 0;
            out.push((
                name,
                if link {
                    ItemKind::Link
                } else if attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
                    ItemKind::Folder
                } else {
                    ItemKind::File
                },
            ));
        }
        match word(at + offset_of!(FILE_FULL_DIR_INFO, NextEntryOffset))? {
            0 => return Ok(()),
            next => at += next as usize,
        }
    }
}

/// Where the open file or folder `file` really is, as the system says now, in the form
/// `std::fs::canonicalize` gives (`\\?\C:\…`).
pub fn final_path(file: &File) -> io::Result<PathBuf> {
    let mut buffer = vec![0u16; 512];
    loop {
        let size = u32::try_from(buffer.len()).map_err(io::Error::other)?;
        // SAFETY: the handle is open for as long as `file` is borrowed, and the pointer and the
        // size are those of `buffer`. Flags 0 ask for the normalized name with a drive letter.
        let len = unsafe {
            GetFinalPathNameByHandleW(file.as_raw_handle(), buffer.as_mut_ptr(), size, 0)
        } as usize;
        if len == 0 {
            return Err(io::Error::last_os_error());
        }
        // Too small: `len` is the size it needs.
        if len >= buffer.len() {
            buffer.resize(len + 1, 0);
            continue;
        }
        return Ok(OsString::from_wide(&buffer[..len]).into());
    }
}

/// Which file or folder `file` is: the serial number of its volume and its number there. `None`
/// when the file system gives it no number, so it cannot be told from another.
pub fn identity(file: &File) -> io::Result<Option<(u32, u64)>> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open for as long as `file` is borrowed, and `info` is writable memory
    // of the structure the call fills.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &raw mut info) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    Ok((index != 0 && index != u64::MAX).then_some((info.dwVolumeSerialNumber, index)))
}

/// Deletes the open file `file` (opened with `DELETE` access): that file, whatever its path leads
/// to by now. It goes when its last handle is closed.
pub fn delete_open(file: &File) -> io::Result<()> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: the handle is open for as long as `file` is borrowed, and the pointer and the size
    // are those of `info`, which the call only reads.
    let ok = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            (&raw const info).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::Path;

    const BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const DELETE: u32 = 0x0001_0000;

    fn open(path: &Path) -> File {
        fs::OpenOptions::new()
            .read(true)
            .custom_flags(BACKUP_SEMANTICS)
            .open(path)
            .unwrap()
    }

    fn junction(target: &Path, at: &Path) {
        let win = |p: &Path| p.to_string_lossy().replace('/', "\\");
        let out = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J", &win(at), &win(target)])
            .output()
            .unwrap();
        assert!(out.status.success(), "mklink /J failed: {out:?}");
    }

    /// The listing is the folder's, whole (more names than one buffer holds), with the kind of
    /// each entry; a junction is a link, not a folder.
    #[test]
    fn an_open_folder_is_listed_with_the_kind_of_each_entry() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("folder");
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::create_dir(tmp.path().join("away")).unwrap();
        junction(&tmp.path().join("away"), &dir.join("linked"));
        for n in 0..700 {
            fs::write(dir.join(format!("ação-{n:04}-{}.md", "x".repeat(60))), "x").unwrap();
        }
        let mut found = list_open(&open(&dir)).unwrap();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(found.len(), 702);
        let kind = |name: &str| found.iter().find(|(n, _)| n == name).unwrap().1;
        assert_eq!(kind("sub"), ItemKind::Folder);
        assert_eq!(kind("linked"), ItemKind::Link);
        assert_eq!(
            kind(&format!("ação-0699-{}.md", "x".repeat(60))),
            ItemKind::File
        );

        let empty = tmp.path().join("empty");
        fs::create_dir(&empty).unwrap();
        assert!(list_open(&open(&empty)).unwrap().is_empty());
    }

    /// Opened through a junction, the handle says where the folder really is.
    #[test]
    fn the_final_path_is_the_one_behind_a_junction() {
        let tmp = tempfile::tempdir().unwrap();
        let away = tmp.path().join("away");
        fs::create_dir(&away).unwrap();
        junction(&away, &tmp.path().join("linked"));
        let real = final_path(&open(&tmp.path().join("linked"))).unwrap();
        assert_eq!(real, away.canonicalize().unwrap());
    }

    /// The file that was opened is deleted, and never another one that took its name.
    #[test]
    fn the_open_file_is_deleted_not_another_with_its_name() {
        let tmp = tempfile::tempdir().unwrap();
        let open = |p: &Path| fs::OpenOptions::new().access_mode(DELETE).open(p).unwrap();
        let (a, b) = (tmp.path().join("a.tmp"), tmp.path().join("b.tmp"));
        fs::write(&a, "opened").unwrap();
        fs::write(&b, "other").unwrap();
        let file = open(&a);
        delete_open(&file).unwrap();
        drop(file);
        assert!(!a.exists());
        assert!(b.exists());

        fs::write(&a, "opened").unwrap();
        let file = open(&a);
        fs::rename(&a, tmp.path().join("moved.tmp")).unwrap();
        fs::write(&a, "newer").unwrap();
        delete_open(&file).unwrap();
        drop(file);
        assert_eq!(fs::read_to_string(&a).unwrap(), "newer");
    }
}
