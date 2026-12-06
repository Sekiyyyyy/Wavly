use crate::models::{LocalPlaylist, PersistedLibrary, SupabaseSession, Track};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

const MAX_HISTORY: usize = 100;

pub fn data_dir() -> PathBuf {
    let base = dirs::config_dir()
        .or_else(dirs::data_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("Wavly");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn audio_cache_dir() -> PathBuf {
    let dir = std::env::temp_dir().join("wavly_native_audio");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn library_path() -> PathBuf {
    data_dir().join("library.json")
}

fn session_path() -> PathBuf {
    data_dir().join("supabase_session.json")
}

fn atomic_write(path: &PathBuf, content: &str) {
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, content).is_ok() {
        if fs::rename(&tmp, path).is_err() {
            let _ = fs::write(path, content);
            let _ = fs::remove_file(&tmp);
        }
    }
}

pub fn load_library() -> PersistedLibrary {
    let Ok(raw) = fs::read_to_string(library_path()) else {
        return PersistedLibrary::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_library(lib: &PersistedLibrary) {
    if let Ok(json) = serde_json::to_string(lib) {
        atomic_write(&library_path(), &json);
    }
}

pub fn load_session() -> Option<SupabaseSession> {
    let raw = fs::read_to_string(session_path()).ok()?;
    let sess: SupabaseSession = serde_json::from_str(&raw).ok()?;
    if sess.refresh_token.is_empty() || sess.user_id.is_empty() {
        return None;
    }
    Some(sess)
}

pub fn save_session(session: &SupabaseSession) {
    if let Ok(json) = serde_json::to_string_pretty(session) {
        atomic_write(&session_path(), &json);
    }
}

pub fn clear_session() {
    let _ = fs::remove_file(session_path());
}

/// Lossless merge matching `web/app/src/state/localLibrary.ts` (`mergeLibraries`).
pub fn merge_libraries(primary: &PersistedLibrary, secondary: &PersistedLibrary) -> PersistedLibrary {
    let mut liked_seen = HashSet::new();
    let mut liked: Vec<Track> = Vec::new();
    for t in primary.liked.iter().chain(secondary.liked.iter()) {
        if !t.video_id.is_empty() && liked_seen.insert(t.video_id.clone()) {
            liked.push(t.clone());
        }
    }

    let mut hist_seen = HashSet::new();
    let mut history: Vec<Track> = Vec::new();
    for t in primary.history.iter().chain(secondary.history.iter()) {
        if !t.video_id.is_empty() && hist_seen.insert(t.video_id.clone()) {
            history.push(t.clone());
            if history.len() >= MAX_HISTORY {
                break;
            }
        }
    }

    let mut pl_map: HashMap<String, LocalPlaylist> = HashMap::new();
    for pl in &secondary.playlists {
        if !pl.id.is_empty() && !pl.name.is_empty() {
            pl_map.insert(pl.id.clone(), pl.clone());
        }
    }
    for pl in &primary.playlists {
        if pl.id.is_empty() || pl.name.is_empty() {
            continue;
        }
        let replace = match pl_map.get(&pl.id) {
            None => true,
            Some(prev) => {
                pl.updated_at.unwrap_or(pl.created_at) >= prev.updated_at.unwrap_or(prev.created_at)
            }
        };
        if replace {
            pl_map.insert(pl.id.clone(), pl.clone());
        }
    }
    let mut playlists: Vec<LocalPlaylist> = pl_map.into_values().collect();
    playlists.sort_by(|a, b| {
        b.updated_at
            .unwrap_or(b.created_at)
            .cmp(&a.updated_at.unwrap_or(a.created_at))
    });

    PersistedLibrary {
        liked,
        history,
        playlists,
    }
}
