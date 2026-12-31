//! Where things are kept.

use super::wide;
use crate::brand;
use crate::class::Clock;
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::core::GUID;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::Shell::{
    FOLDERID_Pictures, FOLDERID_RoamingAppData, SHGetKnownFolderPath, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let mut path = null_mut();
        let result = SHGetKnownFolderPath(id, 0, null_mut(), &mut path);
        let folder = (result >= 0 && !path.is_null()).then(|| {
            let len = (0..).take_while(|&i| *path.add(i) != 0).count();
            let units = std::slice::from_raw_parts(path, len);
            PathBuf::from(String::from_utf16_lossy(units))
        });
        CoTaskMemFree(path as *const c_void);
        folder
    }
}

pub fn data_folder() -> Option<PathBuf> {
    let folder = known_folder(&FOLDERID_RoamingAppData)?.join(brand::ID);
    fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

pub fn load(name: &str) -> Option<Vec<u8>> {
    fs::read(data_folder()?.join(name)).ok()
}

/// Writes next to the old file first, so a crash never leaves half a board.
pub fn store(name: &str, data: &[u8]) {
    let Some(folder) = data_folder() else { return };
    let part = folder.join(format!("{name}.part"));
    if fs::write(&part, data).is_ok() {
        let _ = fs::rename(&part, folder.join(name));
    }
}

/// Where the pictures of all classes go.
pub fn pictures_folder() -> Option<PathBuf> {
    Some(known_folder(&FOLDERID_Pictures)?.join(brand::NAME))
}

pub fn clock() -> Clock {
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    Clock {
        year: t.wYear,
        month: t.wMonth,
        day: t.wDay,
        hour: t.wHour,
        minute: t.wMinute,
        seconds: since.map_or(0, |d| d.as_secs()),
    }
}

pub fn open_folder(folder: &Path) {
    let path = wide(&folder.to_string_lossy());
    unsafe {
        ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}
