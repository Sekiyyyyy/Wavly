//! Where the app keeps its files, and the player preferences in them.

use crate::error::CoreError;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub fn data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        let local = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into());
        // `Wavly` may be the folder the Tauri version is installed in.
        PathBuf::from(local).join("wavly-native")
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            if !home.is_empty() {
                return PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("wavly");
            }
        }
        PathBuf::from(".wavly")
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("wavly");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.is_empty() {
                return PathBuf::from(home).join(".local").join("share").join("wavly");
            }
        }
        PathBuf::from(".wavly")
    }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

/// Like [`now_ms`], but as the clock on the wall shows it.
pub fn local_ms() -> u64 {
    #[cfg(windows)]
    let minutes = {
        // SYSTEMTIME: year, month, weekday, day, hour, minute, second, milliseconds.
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLocalTime(t: *mut [u16; 8]);
            fn GetSystemTime(t: *mut [u16; 8]);
        }
        let (mut here, mut utc) = ([0; 8], [0; 8]);
        // SAFETY: both write one SYSTEMTIME, which is eight u16.
        unsafe { GetLocalTime(&mut here); GetSystemTime(&mut utc) }
        let days = match (here[2] + 7 - utc[2]) % 7 { 1 => 1, 6 => -1, _ => 0 };
        days * 1440 + (here[4] as i64 - utc[4] as i64) * 60 + here[5] as i64 - utc[5] as i64
    };
    #[cfg(not(windows))]
    let minutes = 0;
    now_ms().saturating_add_signed(minutes * 60_000)
}

/// Writes a file next to `path` first, so that a crash leaves the old one whole.
pub fn save_file(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// `ms` since 1970 in ISO 8601.
pub fn iso(ms: u64) -> String {
    let (day, s) = (ms / 86_400_000 + 719_468, ms / 1000 % 86_400);
    // Years that begin in March have their leap day at the end, so months count evenly.
    let (era, day) = (day / 146_097, day % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let (d, m) = (day - (153 * month + 2) / 5 + 1, if month < 10 { month + 3 } else { month - 9 });
    let y = era * 400 + year + (m < 3) as u64;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// 0.0..=1.0 output volume.
    pub volume: f32,
    pub shuffle: bool,
    /// "off" | "context" | "track"
    pub repeat: String,
    pub auto_advance: bool,
    /// Maximum size of the decrypted audio cache in MiB.
    pub audio_cache_limit_mb: u64,
    pub last_context_uri: String,
    pub last_context_label: String,
    pub last_track_uri: String,
    pub last_position_ms: u64,
    /// Account that owns the saved playback snapshot; empty for older prefs.
    pub last_account: String,
    /// Folders scanned for local audio files.
    #[serde(default)]
    pub local_folders: Vec<String>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            volume: 0.8,
            shuffle: false,
            repeat: "off".into(),
            auto_advance: true,
            audio_cache_limit_mb: 512,
            last_context_uri: String::new(),
            last_context_label: String::new(),
            last_track_uri: String::new(),
            last_position_ms: 0,
            last_account: String::new(),
            local_folders: Vec::new(),
        }
    }
}

pub fn preferences_path() -> PathBuf {
    data_dir().join("prefs.json")
}

pub fn load_preferences_from(path: &Path) -> Preferences {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(_) => Preferences::default(),
    }
}

pub fn load_preferences() -> Preferences {
    load_preferences_from(&preferences_path())
}

pub fn save_preferences_to(path: &Path, prefs: &Preferences) -> Result<(), CoreError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(prefs)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn save_preferences(prefs: &Preferences) {
    let _ = save_preferences_to(&preferences_path(), prefs);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_roundtrip() {
        let dir = std::env::temp_dir().join(format!("wavly-prefs-test-{}", std::process::id()));
        let path = dir.join("prefs.json");
        let _ = fs::remove_dir_all(&dir);
        let mut p = Preferences::default();
        p.volume = 0.42;
        p.shuffle = true;
        p.repeat = "track".into();
        save_preferences_to(&path, &p).unwrap();
        let loaded = load_preferences_from(&path);
        assert!((loaded.volume - 0.42).abs() < 1e-6);
        assert!(loaded.shuffle);
        assert_eq!(loaded.repeat, "track");
        p.last_account = "listener".into();
        p.last_track_uri = "wavly:track:test".into();
        save_preferences_to(&path, &p).unwrap();
        let loaded = load_preferences_from(&path);
        assert_eq!(loaded.last_account, "listener");
        assert_eq!(loaded.last_track_uri, "wavly:track:test");
        let _ = fs::remove_dir_all(&dir);
    }
}
