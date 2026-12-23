//! Sign-ins on disk. Windows encrypts them for the user who signed in, so a copy of the file is of
//! no use elsewhere.

use crate::user_data::save_file;
use serde::{de::DeserializeOwned, Serialize};
use std::path::Path;

#[cfg(windows)]
fn protect(bytes: &[u8], on: bool) -> Option<Vec<u8>> {
    #[repr(C)]
    struct Blob {
        len: u32,
        data: *mut u8,
    }
    type Crypt = unsafe extern "system" fn(*const Blob, *const u16, *const Blob, *const u8, *const u8, u32, *mut Blob) -> i32;
    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(a: *const Blob, b: *const u16, c: *const Blob, d: *const u8, e: *const u8, f: u32, out: *mut Blob) -> i32;
        fn CryptUnprotectData(a: *const Blob, b: *const u16, c: *const Blob, d: *const u8, e: *const u8, f: u32, out: *mut Blob) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(p: *mut u8) -> *mut u8;
    }
    const NO_QUESTIONS: u32 = 1;
    let input = Blob { len: bytes.len() as u32, data: bytes.as_ptr() as *mut u8 };
    let mut out = Blob { len: 0, data: std::ptr::null_mut() };
    // The second takes a pointer for the description in the same place, and null as well.
    let run: Crypt = if on { CryptProtectData } else { CryptUnprotectData };
    // SAFETY: both read `input`, which outlives the call, and fill `out` with memory for LocalFree.
    unsafe {
        if run(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), NO_QUESTIONS, &mut out) == 0 || out.data.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(out.data, out.len as usize).to_vec();
        LocalFree(out.data);
        Some(bytes)
    }
}
// shortcut: only Windows encrypts, use the keychain when there is a release for another system
#[cfg(not(windows))]
fn protect(bytes: &[u8], _: bool) -> Option<Vec<u8>> {
    Some(bytes.to_vec())
}

pub fn load<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&protect(&std::fs::read(path).ok()?, false)?).ok()
}
pub fn save<T: Serialize>(path: &Path, value: &T) -> bool {
    let sealed = serde_json::to_vec(value).ok().and_then(|b| protect(&b, true));
    sealed.is_some_and(|b| save_file(path, &b).is_ok())
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_is_saved_comes_back_and_is_not_readable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.bin");
        assert!(super::save(&path, &"a very secret token"));
        assert_eq!(super::load::<String>(&path).unwrap(), "a very secret token");
        let raw = std::fs::read(&path).unwrap();
        assert!(!cfg!(windows) || !raw.windows(6).any(|w| w == b"secret"));
        std::fs::write(&path, b"broken").unwrap();
        assert!(super::load::<String>(&path).is_none())
    }
}
