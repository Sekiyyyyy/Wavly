//! Native platform services: folder picker and Canvas frame decoding.
//! Windows uses shell/Media Foundation; other desktops use desktop dialogs and
//! the cross-platform Canvas decoder (`canvas_codec`).

#[cfg(windows)]
#[cfg(windows)]
use windows::{
    Win32::{System::Com::*, UI::Shell::*},
};

pub use rust_glass::app::open_url;

/// Puts a file into the folder for downloads, under a name that is still free. Returns its path.
pub fn save_download(name: &str, bytes: &[u8]) -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    let folder = unsafe {
        // SAFETY: the shell allocates the path, and it is freed here.
        let path = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let folder = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        std::path::PathBuf::from(folder?)
    };
    #[cfg(not(windows))]
    let folder = std::path::PathBuf::from(std::env::var_os("HOME")?).join("Downloads");
    let (stem, kind) = name.rsplit_once('.').unwrap_or((name, ""));
    let path = (1..).map(|n| folder.join(if n == 1 { name.to_owned() } else { format!("{stem} ({n}).{kind}") })).find(|p| !p.exists())?;
    std::fs::write(&path, bytes).ok().map(|_| path)
}

/// Every track needs a few short-lived buffers of many megabytes. After the
/// first ones glibc raises its mmap threshold and serves the rest from
/// per-thread arenas, which rarely shrink. A fixed threshold keeps large
/// buffers in their own mappings, returned to the system when freed.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub fn tune_allocator() {
    extern "C" {
        fn mallopt(param: i32, value: i32) -> i32;
    }
    const M_MMAP_THRESHOLD: i32 = -3;
    unsafe {
        mallopt(M_MMAP_THRESHOLD, 1 << 20);
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub fn tune_allocator() {}

#[cfg(all(not(windows), not(target_os = "macos")))]
pub fn pick_folder() -> Option<String> {
    use std::process::Command;
    for (bin, args) in [
        ("zenity", vec!["--file-selection", "--directory"]),
        ("kdialog", vec!["--getexistingdirectory", "."]),
    ] {
        let Ok(out) = Command::new(bin).args(args).output() else {
            continue;
        };
        if !out.status.success() {
            continue;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !path.is_empty() {
            return Some(path);
        }
    }
    None
}

#[cfg(target_os = "macos")]
pub fn pick_folder() -> Option<String> {
    use std::process::Command;
    let script = format!(
        r#"POSIX path of (choose folder with prompt "{}")"#,
        crate::i18n::tr("Choose a music folder")
    );
    let out = Command::new("osascript")
        .args(["-e", script.as_str()])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!path.is_empty()).then_some(path)
}

#[cfg(windows)]
struct Apartment;
#[cfg(windows)]
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
#[cfg(windows)]
pub fn pick_folder() -> Option<String> {
    // A fresh STA avoids inheriting a media worker's MTA.
    std::thread::spawn(|| unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let _apt = Apartment;
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog
            .SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)
            .ok()?;
        dialog.Show(None).ok()?;
        let path = dialog
            .GetResult()
            .ok()?
            .GetDisplayName(SIGDN_FILESYSPATH)
            .ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        text
    })
    .join()
    .ok()
    .flatten()
}

#[cfg(windows)]
pub fn pick_file() -> Option<String> {
    std::thread::spawn(|| unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let _apt = Apartment;
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog
            .SetOptions(FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST)
            .ok()?;
        dialog.Show(None).ok()?;
        let path = dialog
            .GetResult()
            .ok()?
            .GetDisplayName(SIGDN_FILESYSPATH)
            .ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        text
    })
    .join()
    .ok()
    .flatten()
}

#[cfg(all(not(windows), not(target_os = "macos")))]
pub fn pick_file() -> Option<String> {
    use std::process::Command;
    for (bin, args) in [
        ("zenity", vec!["--file-selection", "--title=Wavly"]),
        ("kdialog", vec!["--getopenfilename", "."]),
    ] {
        let Ok(out) = Command::new(bin).args(args).output() else {
            continue;
        };
        if !out.status.success() {
            continue;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !path.is_empty() {
            return Some(path);
        }
    }
    None
}

#[cfg(target_os = "macos")]
pub fn pick_file() -> Option<String> {
    use std::process::Command;
    let script = r#"POSIX path of (choose file with prompt "Choose a file")"#;
    let out = Command::new("osascript")
        .args(["-e", script])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!path.is_empty()).then_some(path)
}
