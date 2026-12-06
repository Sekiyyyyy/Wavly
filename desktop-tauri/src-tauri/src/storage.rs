use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YoutubeMusicAuth {
    pub cookie: String,
    #[serde(default = "default_auth_user")]
    pub auth_user: String,
    #[serde(default)]
    pub page_id: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub handle: String,
    #[serde(default)]
    pub avatar: Option<String>,
}

fn default_auth_user() -> String {
    "0".to_string()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyAuth {
    pub sp_dc: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub handle: String,
    #[serde(default)]
    pub avatar: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountsStore {
    #[serde(default)]
    pub youtube_music: Option<YoutubeMusicAuth>,
    #[serde(default)]
    pub spotify: Option<SpotifyAuth>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountProfile {
    pub connected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountsSummary {
    pub youtube_music: AccountProfile,
    pub spotify: AccountProfile,
}

impl AccountsStore {
    pub fn summarize(&self) -> AccountsSummary {
        let ytm = match &self.youtube_music {
            Some(a) if !a.cookie.is_empty() => AccountProfile {
                connected: true,
                name: Some(if a.name.is_empty() { "YouTube Music".into() } else { a.name.clone() }),
                handle: Some(a.handle.clone()),
                avatar: a.avatar.clone(),
            },
            _ => AccountProfile {
                connected: false,
                name: None,
                handle: None,
                avatar: None,
            },
        };
        let sp = match &self.spotify {
            Some(a) if !a.sp_dc.is_empty() => AccountProfile {
                connected: true,
                name: Some(if a.name.is_empty() { "Spotify".into() } else { a.name.clone() }),
                handle: Some(a.handle.clone()),
                avatar: a.avatar.clone(),
            },
            _ => AccountProfile {
                connected: false,
                name: None,
                handle: None,
                avatar: None,
            },
        };
        AccountsSummary {
            youtube_music: ytm,
            spotify: sp,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemotePlaylist {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    pub track_count: Option<u64>,
    pub thumbnail: Option<String>,
    pub provider: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedTrackMeta {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_sec: Option<u64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerStatePayload {
    #[serde(default)]
    pub has_track: bool,
    #[serde(default)]
    pub playing: bool,
    #[serde(default)]
    pub liked: bool,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
}

/// Persistent user data directory (`%APPDATA%\Wavly` on Windows) — matches prior Electron
/// location so existing signed-in accounts carry over seamlessly and user library data
/// (`library.json`) survives every restart and version update.
pub fn data_dir() -> PathBuf {
    let base = dirs::config_dir()
        .or_else(dirs::data_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("Wavly");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn accounts_path() -> PathBuf {
    data_dir().join("accounts.json")
}

pub fn library_path() -> PathBuf {
    data_dir().join("library.json")
}

pub fn load_accounts_from_disk() -> AccountsStore {
    let path = accounts_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return AccountsStore::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_accounts_to_disk(store: &AccountsStore) {
    let path = accounts_path();
    let tmp = path.with_extension("json.tmp");
    if let Ok(json) = serde_json::to_string_pretty(store) {
        if fs::write(&tmp, &json).is_ok() {
            if fs::rename(&tmp, &path).is_err() {
                let _ = fs::write(&path, &json);
                let _ = fs::remove_file(&tmp);
            }
        }
    }
}

pub fn load_library_from_disk() -> Option<String> {
    fs::read_to_string(library_path()).ok()
}

pub fn save_library_to_disk(data: &str) -> Result<(), String> {
    let path = library_path();
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, data).map_err(|e| e.to_string())?;
    if fs::rename(&tmp, &path).is_err() {
        fs::write(&path, data).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}
