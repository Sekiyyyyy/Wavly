//! The Wavly for Windows from before this one (made with Tauri, up to 1.16.6). It has a place and a
//! window of its own, so with both on a PC nobody knows which one opens.
use crate::i18n::tr;
use std::{path::{Path, PathBuf}, process::Command, time::Duration};
use windows_registry::CURRENT_USER;

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Wavly";

pub struct Older {
    uninstaller: PathBuf,
    pub version: String,
}

pub fn find() -> Option<Older> {
    let key = CURRENT_USER.open(KEY).ok()?;
    let uninstaller = PathBuf::from(key.get_string("UninstallString").ok()?.trim_matches('"'));
    let ours = key.get_string("Publisher").ok()? == "Wavly" && uninstaller.file_name()? == "uninstall.exe" && uninstaller.is_file();
    ours.then_some(Older { uninstaller, version: key.get_string("DisplayVersion").unwrap_or_default() })
}

impl Older {
    #[cfg(test)]
    pub fn preview() -> Option<Self> {
        Some(Self { uninstaller: r"D:\App\Wavly\uninstall.exe".into(), version: "1.16.6".into() })
    }
    pub fn dir(&self) -> &Path {
        self.uninstaller.parent().unwrap_or(&self.uninstaller)
    }
    /// Runs its own uninstaller, which closes it first. What it saved stays on the PC, and so does
    /// what is not its own in its folder.
    pub fn remove(&self) -> Result<(), String> {
        let failed = || tr("Couldn’t remove the older Wavly. Uninstall it in the Windows settings.").to_owned();
        Command::new(&self.uninstaller).arg("/S").status().map_err(|_| failed())?;
        // It goes on from a copy of itself, and takes its entry out of the list of apps last.
        for _ in 0..240 {
            if CURRENT_USER.open(KEY).is_err() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(250))
        }
        Err(failed())
    }
}

/// On GitHub only, with the real Wavly 1.16.6 installed before: it would remove yours.
#[test]
#[ignore = "removes the older Wavly from this PC"]
fn removes_the_older_wavly() {
    assert_eq!(std::env::var("CI").as_deref(), Ok("true"));
    let older = find().expect("the older Wavly is installed");
    assert_eq!(older.version, "1.16.6");
    let exe = older.uninstaller.with_file_name("wavly-desktop.exe");
    assert!(exe.is_file());
    let new = older.dir().join("Wavly.exe");
    std::fs::write(&new, "the one that replaces it").unwrap();
    let mut open = Command::new(&exe).spawn().unwrap();
    std::thread::sleep(Duration::from_secs(5));
    assert!(open.try_wait().unwrap().is_none(), "it is running");
    older.remove().unwrap();
    assert!(open.try_wait().unwrap().is_some(), "it was closed");
    assert!(find().is_none() && !exe.exists());
    assert_eq!(std::fs::read_dir(older.dir()).unwrap().count(), 1, "nothing of it is left");
    std::fs::remove_file(new).unwrap();
}
