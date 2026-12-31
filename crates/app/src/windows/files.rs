//! Where things are kept.

use crate::brand;
use std::ffi::c_void;
use std::fs;
use std::path::PathBuf;
use std::ptr::null_mut;
use teach_core::image::Image;
use windows_sys::core::GUID;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::Shell::{
    FOLDERID_Pictures, FOLDERID_RoamingAppData, SHGetKnownFolderPath,
};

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

/// Saves a dated picture and says where, in words.
pub fn save_picture(image: &Image) -> Option<String> {
    let folder = known_folder(&FOLDERID_Pictures)?.join(brand::NAME);
    fs::create_dir_all(&folder).ok()?;
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    let stem = format!(
        "{:04}-{:02}-{:02} {:02}h{:02}m{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    );
    let mut path = folder.join(format!("{stem}.png"));
    let mut n = 2;
    while path.exists() {
        path = folder.join(format!("{stem} ({n}).png"));
        n += 1;
    }
    fs::write(&path, image.to_png()).ok()?;
    Some(format!("Pictures, folder {}", brand::NAME))
}
