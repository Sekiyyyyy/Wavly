//! One name for one artist.
//!
//! YouTube Music credits a song with the name its release was delivered under, so one artist can
//! have two: the older songs of Tulus are by "Muhammad Tulus". Both link to one channel, and the
//! name on its page is the one every song is shown with here.

use crate::catalog::{first, join_artists, text, Track};
use crate::ApiClient;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, RwLock};

#[derive(Default)]
struct Names {
    /// By the id of the channel.
    own: HashMap<String, String>,
    file: Option<PathBuf>,
}

static NAMES: LazyLock<RwLock<Names>> = LazyLock::new(Default::default);
static REVISION: AtomicU64 = AtomicU64::new(0);

/// Artists are named by an id or by a uri that ends in it.
fn id(artist: &str) -> &str {
    artist.rsplit(':').next().unwrap_or_default()
}

/// Reads what was learned before, an artist to a line, and adds to it from now on.
pub fn open(path: &Path) {
    let mut names = NAMES.write().unwrap_or_else(|e| e.into_inner());
    for line in std::fs::read_to_string(path).unwrap_or_default().lines() {
        if let Some((id, name)) = line.split_once('\t') {
            names.own.insert(id.into(), name.into());
        }
    }
    names.file = Some(path.into());
}

/// `name` stands on the page of `artist`.
pub fn learn(artist: &str, name: &str) {
    let (id, name) = (id(artist), name.split_whitespace().collect::<Vec<_>>().join(" "));
    if !id.starts_with("UC") || name.is_empty() {
        return;
    }
    let mut names = NAMES.write().unwrap_or_else(|e| e.into_inner());
    if names.own.get(id) == Some(&name) {
        return;
    }
    if let Some(file) = &names.file {
        // Without the file the names last until Wavly closes.
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(file).and_then(|mut f| writeln!(f, "{id}\t{name}"));
    }
    names.own.insert(id.into(), name);
    REVISION.fetch_add(1, Ordering::Relaxed);
}

/// Goes up with every name that is learned.
pub fn revision() -> u64 {
    REVISION.load(Ordering::Relaxed)
}

/// What to show for `artist`, whom a song credits as `credited`.
pub fn shown(credited: &str, artist: &str) -> String {
    let names = NAMES.read().unwrap_or_else(|e| e.into_inner());
    match names.own.get(id(artist)) {
        Some(name) if another_spelling(credited, name) => name.clone(),
        _ => credited.into(),
    }
}

/// Puts the artists of `track` under their own names. Whether that changed any.
pub fn rename(track: &mut Track) -> bool {
    let mut changed = false;
    for artist in &mut track.artists {
        let name = shown(&artist.name, &artist.uri);
        changed |= name != artist.name;
        artist.name = name;
    }
    if changed {
        track.artist_names = join_artists(&track.artists);
    }
    changed
}

/// Asks the pages of the artists of `track` that are not known yet.
pub async fn ask(api: &ApiClient, track: &Track) {
    let unknown: Vec<String> = {
        let names = NAMES.read().unwrap_or_else(|e| e.into_inner());
        let ids = track.artists.iter().map(|a| id(&a.uri)).filter(|id| id.starts_with("UC") && !names.own.contains_key(*id));
        ids.take(3).map(str::to_owned).collect()
    };
    for id in unknown {
        let Ok(page) = api.browse(&id, None).await else { continue };
        let header = first(&page["header"], "musicImmersiveHeaderRenderer").or_else(|| first(&page["header"], "musicVisualHeaderRenderer"));
        if let Some(header) = header {
            learn(&id, &text(&header["title"]));
        }
    }
}

/// Whether both are one name written in two ways: "Muhammad Tulus" and "Tulus". That they belong
/// to one channel is not enough: a credit may name guests in the same breath, and an artist who
/// took a new name did release the older songs under the old one.
fn another_spelling(credited: &str, name: &str) -> bool {
    let (a, b) = (credited.to_lowercase(), name.to_lowercase());
    let (a, b): (Vec<&str>, Vec<&str>) = (a.split_whitespace().collect(), b.split_whitespace().collect());
    let guests = |w: &&str| matches!(w.trim_end_matches('.'), "feat" | "ft" | "featuring" | "with" | "and" | "dan" | "vs" | "x");
    if a.is_empty() || b.is_empty() || a == b || credited.contains([',', ';', '&', '/', '+', '，', '、', '・', '＆']) || a.iter().skip(1).any(guests) {
        return false;
    }
    let (left, right): (HashSet<_>, HashSet<_>) = (a.iter().collect(), b.iter().collect());
    a.concat() == b.concat() || left.is_subset(&right) || right.is_subset(&left)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::ArtistRef;

    /// The names are what YouTube Music answered on 2026-12-28.
    #[test]
    fn only_another_spelling_gives_way() {
        for (credited, name) in [("Muhammad Tulus", "Tulus"), ("Vidi Aldiano", "VIDI"), ("Mytha", "Mytha Lestari"), ("Prinsamandagie", "Prinsa Mandagie")] {
            assert!(another_spelling(credited, name), "{credited} is {name}");
        }
        for (credited, name) in [
            ("Rizky Febian Feat. Chandra Liow", "Rizky Febian"), ("Hivi!, Gerald Situmorang, Ify Alyssa & Sri Hanuraga", "Hivi!"),
            ("Chilla Irawan", "Ashira Zamita"), ("Raim Laode", "Raim laode"), ("Peterpan", "NOAH"), ("", "Tulus"),
        ] {
            assert!(!another_spelling(credited, name), "{credited} is not {name}");
        }
    }

    #[test]
    fn a_song_takes_the_name_of_its_artist() {
        let by = |name: &str, id: &str| ArtistRef { uri: format!("wavly:artist:{id}"), name: name.into() };
        let mut t = Track { artists: vec![by("Glenn Fredly", "UC_names_1"), by("Muhammad Tulus", "UC_names_2")], artist_names: "Glenn Fredly, Muhammad Tulus".into(), ..Default::default() };
        assert!(!rename(&mut t), "nothing is known yet");
        let before = revision();
        learn("wavly:artist:UC_names_2", " Tulus ");
        assert!(revision() > before && rename(&mut t) && !rename(&mut t));
        assert_eq!((t.artist_names.as_str(), t.artists[1].name.as_str()), ("Glenn Fredly, Tulus", "Tulus"));
    }

    #[test]
    fn names_outlive_the_app() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("artist_names.tsv");
        std::fs::write(&file, "UC_names_3\tMuhammad Tulus\nnonsense\nUC_names_3\tTulus\n").unwrap();
        open(&file);
        assert_eq!(shown("Muhammad Tulus", "UC_names_3"), "Tulus");
        learn("UC_names_4", "VIDI");
        NAMES.write().unwrap().file = None;
        assert!(std::fs::read_to_string(&file).unwrap().contains("UC_names_4\tVIDI\n"));
    }

    /// Talks to YouTube: `cargo test -p wavly-core -- --ignored an_older_song`.
    #[tokio::test]
    #[ignore = "needs the network"]
    async fn an_older_song_of_tulus() {
        let dir = tempfile::tempdir().unwrap();
        let api = ApiClient::with_library(std::sync::Arc::new(crate::library::Library::open(&dir.path().join("l.json"), None)));
        let mut song = crate::catalog::load_track(&api, "wavly:track:FUjEcpRpHA0").await.unwrap();
        println!("credited to {}", song.artist_names);
        ask(&api, &song).await;
        rename(&mut song);
        assert_eq!(song.artist_names, "Tulus");
        let again = crate::catalog::load_track(&api, "wavly:track:FUjEcpRpHA0").await.unwrap();
        assert_eq!(again.artist_names, "Tulus");
    }
}
