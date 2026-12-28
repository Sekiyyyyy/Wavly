//! What the pages show, and how it is read from YouTube Music.

use crate::artist_names::{learn, shown};
use crate::client::{ApiClient, Identity};
use crate::error::CoreError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ImageSource {
    pub url: String,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ImageSet {
    pub sources: Vec<ImageSource>,
    /// Four covers shown together, for a playlist without a cover of its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tiles: Vec<ImageSet>,
}

impl ImageSet {
    /// Picks the smallest source that is at least `target` wide, otherwise the largest.
    pub fn pick(&self, target: u32) -> Option<String> {
        let w = |s: &&ImageSource| s.width.or(s.height).unwrap_or(0);
        let fits = self.sources.iter().filter(|s| w(s) >= target).min_by_key(w);
        fits.or_else(|| self.sources.iter().max_by_key(w)).map(|s| s.url.clone())
    }
}

/// Google resizes its pictures on request, so one address stands for every size.
pub fn art_from_url(url: &str) -> ImageSet {
    let one = |url: String, size: u32| ImageSource { url, width: Some(size), height: Some(size) };
    let base = url.rfind('=').map(|i| &url[..i]).filter(|_| url.contains("googleusercontent.com/") || url.contains("ggpht.com/"));
    let sources = match base {
        Some(base) => [120, 300, 544, 1200].map(|s| one(format!("{base}=w{s}-h{s}-l90-rj"), s)).into(),
        None if url.is_empty() => Vec::new(),
        None => vec![one(url.into(), 544)],
    };
    ImageSet { sources, ..Default::default() }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArtistRef {
    pub uri: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AlbumRef {
    pub uri: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Track {
    pub uri: String,
    pub title: String,
    pub artists: Vec<ArtistRef>,
    pub artist_names: String,
    pub album: Option<AlbumRef>,
    pub duration_ms: u64,
    pub art: ImageSet,
    pub color: Option<u32>,
    pub playable: bool,
    pub explicit: bool,
    pub track_number: u32,
    pub disc_number: u32,
    pub playcount: Option<u64>,
    /// ISO timestamp when the track was added to the containing playlist or
    /// collection (empty when the loader has no such metadata).
    #[serde(default)]
    pub added_at: String,
}

impl Track {
    pub fn is_playable(&self) -> bool {
        self.playable
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntityKind {
    Album,
    Playlist,
    Artist,
    Track,
    Other,
}

impl Default for EntityKind {
    fn default() -> Self {
        Self::Other
    }
}

#[derive(Clone, Debug)]
pub struct Card {
    pub uri: String,
    pub kind: EntityKind,
    pub title: String,
    pub subtitle: String,
    pub art: ImageSet,
    pub color: Option<u32>,
    pub round: bool,
    pub track: Option<Track>,
}

#[derive(Clone, Debug)]
pub struct HomeChip {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct HomeSection {
    pub title: String,
    pub subtitle: String,
    pub cards: Vec<Card>,
}

#[derive(Clone, Debug, Default)]
pub struct HomeData {
    pub greeting: String,
    pub chips: Vec<HomeChip>,
    pub sections: Vec<HomeSection>,
}

#[derive(Clone, Debug)]
pub struct BrowseCard {
    pub uri: String,
    pub title: String,
    pub color: u32,
    pub art: ImageSet,
}

#[derive(Clone, Debug)]
pub enum TopResult {
    Card(Card),
    Track(Track),
}

/// A kind of search result that loads page by page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SearchGroup {
    Tracks,
    Videos,
    Albums,
    Artists,
    Playlists,
}

impl SearchGroup {
    pub const ALL: [Self; 5] = [Self::Tracks, Self::Videos, Self::Albums, Self::Artists, Self::Playlists];

    /// The filter chips of the search page.
    fn params(self) -> &'static str {
        match self {
            Self::Tracks => "EgWKAQIIAWoMEA4QChADEAQQCRAF",
            Self::Videos => "EgWKAQIQAWoMEA4QChADEAQQCRAF",
            Self::Albums => "EgWKAQIYAWoMEA4QChADEAQQCRAF",
            Self::Artists => "EgWKAQIgAWoMEA4QChADEAQQCRAF",
            Self::Playlists => "EgeKAQQoAEABagwQDhAKEAMQBBAJEAU%3D",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SearchData {
    pub query: String,
    pub top: Option<TopResult>,
    pub tracks: Vec<Track>,
    pub videos: Vec<Track>,
    pub albums: Vec<Card>,
    pub artists: Vec<Card>,
    pub playlists: Vec<Card>,
    /// Asks for the next page of each group that has one.
    pub next: HashMap<SearchGroup, String>,
}

impl SearchData {
    /// Appends a page of `group`, without the results that are already here.
    pub fn extend(&mut self, group: SearchGroup, mut page: SearchData) {
        match page.next.remove(&group) {
            Some(token) => self.next.insert(group, token),
            None => self.next.remove(&group),
        };
        fn append<T>(to: &mut Vec<T>, from: Vec<T>, uri: impl Fn(&T) -> &String) {
            let mut seen: HashSet<String> = to.iter().map(|x| uri(x).clone()).collect();
            to.extend(from.into_iter().filter(|x| seen.insert(uri(x).clone())));
        }
        match group {
            SearchGroup::Tracks => append(&mut self.tracks, page.tracks, |t| &t.uri),
            SearchGroup::Videos => append(&mut self.videos, page.videos, |t| &t.uri),
            SearchGroup::Albums => append(&mut self.albums, page.albums, |c| &c.uri),
            SearchGroup::Artists => append(&mut self.artists, page.artists, |c| &c.uri),
            SearchGroup::Playlists => append(&mut self.playlists, page.playlists, |c| &c.uri),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct PlaylistPage {
    pub uri: String,
    pub title: String,
    pub description: String,
    /// Name to show. Links to the profile use `owner_id`.
    pub owner: String,
    pub owner_id: String,
    pub art: ImageSet,
    pub color: Option<u32>,
    pub tracks: Vec<Track>,
    /// Playlist item row ids (GraphQL `uid`), aligned with `tracks`. Used by
    /// remove/move playlist item mutations. May be empty for fallback loads.
    pub uids: Vec<String>,
    pub total_tracks: u64,
    pub total_ms: u64,
}

#[derive(Clone, Debug, Default)]
pub struct AlbumPage {
    pub uri: String,
    pub title: String,
    pub artists: Vec<ArtistRef>,
    pub artist_names: String,
    pub art: ImageSet,
    pub color: Option<u32>,
    pub tracks: Vec<Track>,
    pub total_ms: u64,
    pub year: String,
    pub album_type: String,
    pub label: String,
    pub copyright: String,
}

#[derive(Clone, Debug, Default)]
pub struct ArtistPage {
    pub uri: String,
    pub name: String,
    pub bio: String,
    pub monthly_listeners: u64,
    pub followers: u64,
    pub art: ImageSet,
    pub header_art: ImageSet,
    pub color: Option<u32>,
    pub top_tracks: Vec<Track>,
    pub albums: Vec<Card>,
    pub singles: Vec<Card>,
    /// Videos, live performances, playlists and similar artists.
    pub more: Vec<HomeSection>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LibraryKind {
    #[default]
    Other,
    LikedSongs,
    Playlist,
    Artist,
    Album,
}

#[derive(Clone, Debug, Default)]
pub struct LibraryItem {
    pub uri: String,
    pub kind: LibraryKind,
    pub name: String,
    pub subtitle: String,
    pub art: ImageSet,
    pub color: Option<u32>,
    pub pinned: bool,
    pub count: Option<u64>,
    /// When it was saved and last played, in ISO 8601. Empty when that is not known.
    pub added_at: String,
    pub played_at: String,
}

#[derive(Clone, Debug, Default)]
pub struct LibraryV3 {
    pub items: Vec<LibraryItem>,
    pub total_count: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RecentItem {
    pub uri: String,
    pub kind: EntityKind,
    pub title: String,
    pub subtitle: String,
    pub art: ImageSet,
    pub color: Option<u32>,
    pub added_at: String,
}

pub const COLLECTION_TRACKS_URI: &str = "wavly:collection:tracks";

pub fn parse_uri_kind(uri: &str) -> (EntityKind, String) {
    if let Some(id) = uri.strip_prefix("wavly:track:") {
        (EntityKind::Track, id.to_string())
    } else if let Some(id) = uri.strip_prefix("wavly:album:") {
        (EntityKind::Album, id.to_string())
    } else if let Some(id) = uri.strip_prefix("wavly:artist:") {
        (EntityKind::Artist, id.to_string())
    } else if let Some(id) = uri.strip_prefix("wavly:playlist:") {
        (EntityKind::Playlist, id.to_string())
    } else {
        (EntityKind::Other, uri.to_string())
    }
}

pub fn format_ms(ms: u64) -> String {
    let total = ms / 1000;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub fn format_duration_long(ms: u64) -> String {
    let total_min = ms / 60000;
    let h = total_min / 60;
    let m = total_min % 60;
    if h > 0 {
        format!("{h} hr {m} min")
    } else {
        format!("{m} min")
    }
}

pub fn format_count(n: u64) -> String {
    fn comma(n: u64) -> String {
        let s = n.to_string();
        let mut out = String::new();
        for (i, ch) in s.chars().enumerate() {
            if i > 0 && (s.len() - i) % 3 == 0 {
                out.push(',');
            }
            out.push(ch);
        }
        out
    }
    comma(n)
}

pub fn ellipsize(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let mut s: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

// ---------------------------------------------------------------------------
// Reading InnerTube

fn walk<'a>(v: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Array(items) => items.iter().for_each(|x| walk(x, key, out)),
        Value::Object(map) => {
            for (k, x) in map {
                if k == key {
                    out.push(x)
                }
                walk(x, key, out)
            }
        }
        _ => {}
    }
}
/// Everything stored under `key`, in the order of the response.
pub(crate) fn all<'a>(v: &'a Value, key: &str) -> Vec<&'a Value> {
    let mut out = Vec::new();
    walk(v, key, &mut out);
    out
}
pub(crate) fn first<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Array(items) => items.iter().find_map(|x| first(x, key)),
        Value::Object(map) => map.get(key).or_else(|| map.values().find_map(|x| first(x, key))),
        _ => None,
    }
}
fn runs(v: &Value) -> &[Value] {
    v["runs"].as_array().map_or(&[], Vec::as_slice)
}
pub(crate) fn text(v: &Value) -> String {
    runs(v).iter().filter_map(|r| Some(shown(r["text"].as_str()?, browse_id(r).unwrap_or_default()))).collect()
}
fn browse_id(v: &Value) -> Option<&str> {
    v.pointer("/navigationEndpoint/browseEndpoint/browseId")?.as_str()
}
fn thumbnail(v: &Value) -> ImageSet {
    let largest = first(v, "thumbnails").and_then(Value::as_array).and_then(|t| t.iter().max_by_key(|t| t["width"].as_u64()));
    largest.and_then(|t| t["url"].as_str()).map(art_from_url).unwrap_or_default()
}

/// The uri of a browse id, and what it is. `None` for pages the app has no view for.
fn entity(id: &str) -> Option<(EntityKind, String)> {
    if id.starts_with("MPREb_") {
        Some((EntityKind::Album, format!("wavly:album:{id}")))
    } else if id.starts_with("UC") || id.starts_with("MPLAUC") {
        Some((EntityKind::Artist, format!("wavly:artist:{}", id.trim_start_matches("MPLA"))))
    } else {
        id.starts_with("VL").then(|| (EntityKind::Playlist, format!("wavly:playlist:{id}")))
    }
}

/// "3:42" or "1:02:03".
fn clock(s: &str) -> Option<u64> {
    let parts: Vec<&str> = s.split(':').collect();
    if !(2..=3).contains(&parts.len()) || parts[1..].iter().any(|p| p.len() != 2) {
        return None;
    }
    parts.iter().try_fold(0, |sum, p| Some(sum * 60 + p.parse::<u64>().ok()?)).map(|s| s * 1000)
}
/// The number in "4.5B plays", "63.6M subscribers" or "1,204 views".
fn amount(s: &str) -> Option<u64> {
    let word = s.split_whitespace().next()?.replace(',', "");
    let (digits, factor) = match word.as_bytes().last()? {
        b'K' => (&word[..word.len() - 1], 1e3),
        b'M' => (&word[..word.len() - 1], 1e6),
        b'B' => (&word[..word.len() - 1], 1e9),
        _ => (word.as_str(), 1.),
    };
    Some((digits.parse::<f64>().ok()? * factor).round() as u64)
}

pub fn join_artists(artists: &[ArtistRef]) -> String {
    artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
}

/// What the runs behind a title say: "Song • Artist, Artist • Album • 3:42".
fn credit(track: &mut Track, line: &[Value]) {
    const KINDS: [&str; 6] = ["Song", "Video", "Single", "Album", "EP", "Playlist"];
    let mut plain = Vec::new();
    for run in line {
        let name = run["text"].as_str().unwrap_or("").trim();
        match browse_id(run).and_then(entity) {
            Some((EntityKind::Artist, uri)) => track.artists.push(ArtistRef { name: shown(name, &uri), uri }),
            Some((EntityKind::Album, uri)) => track.album = Some(AlbumRef { uri, name: name.into() }),
            _ => {
                if let Some(ms) = clock(name) {
                    track.duration_ms = ms
                } else if name.ends_with(" plays") || name.ends_with(" views") {
                    track.playcount = amount(name)
                } else if !matches!(name, "" | "•" | "," | "&") && !KINDS.contains(&name) {
                    plain.push(name)
                }
            }
        }
    }
    // Artists without a page are not linked. They come first; a year or an album may follow.
    if track.artists.is_empty() {
        if let Some(name) = plain.first().filter(|n| n.parse::<u16>().is_err()) {
            track.artists.push(ArtistRef { uri: String::new(), name: (*name).into() })
        }
    }
    track.artist_names = join_artists(&track.artists);
}

fn explicit(v: &Value) -> bool {
    all(&v["badges"], "iconType").iter().any(|i| *i == "MUSIC_EXPLICIT_BADGE")
}

enum Item {
    Track(Track),
    Card(Card),
}

/// One row of a list.
fn row(v: &Value) -> Option<Item> {
    let columns: Vec<&Value> = v["flexColumns"].as_array()?.iter().map(|c| &c["musicResponsiveListItemFlexColumnRenderer"]["text"]).collect();
    let title = text(columns.first()?);
    let line: Vec<Value> = columns[1..].iter().flat_map(|c| runs(c).to_vec()).collect();
    let id = v.pointer("/playlistItemData/videoId").or_else(|| first(columns[0], "videoId")).and_then(Value::as_str);
    let Some(id) = id else {
        let (kind, uri) = entity(browse_id(v)?)?;
        let subtitle = columns[1..].iter().map(|c| text(c)).collect::<Vec<_>>().join(" ");
        learn(&uri, &title);
        return Some(Item::Card(Card { uri, kind, title, subtitle, art: thumbnail(&v["thumbnail"]), color: None, round: kind == EntityKind::Artist, track: None }));
    };
    let mut t = Track {
        uri: format!("wavly:track:{id}"),
        title,
        art: thumbnail(&v["thumbnail"]),
        explicit: explicit(v),
        playable: v["musicItemRendererDisplayPolicy"] != "MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT",
        track_number: text(&v["index"]).parse().unwrap_or(0),
        ..Default::default()
    };
    credit(&mut t, &line);
    if let Some(ms) = first(&v["fixedColumns"], "text").and_then(|c| clock(&text(c))) {
        t.duration_ms = ms
    }
    Some(Item::Track(t))
}

fn track_card(t: Track) -> Card {
    Card {
        uri: t.uri.clone(),
        kind: EntityKind::Track,
        title: t.title.clone(),
        subtitle: t.artist_names.clone(),
        art: t.art.clone(),
        color: None,
        round: false,
        track: Some(t),
    }
}

/// One picture of a shelf or grid.
fn tile(v: &Value) -> Option<Card> {
    let (title, subtitle) = (text(&v["title"]), text(&v["subtitle"]));
    let art = thumbnail(&v["thumbnailRenderer"]);
    if let Some(id) = v.pointer("/navigationEndpoint/watchEndpoint/videoId").and_then(Value::as_str) {
        let mut t = Track { uri: format!("wavly:track:{id}"), title, art, playable: true, ..Default::default() };
        credit(&mut t, runs(&v["subtitle"]));
        return Some(Card { subtitle, ..track_card(t) });
    }
    let list = v.pointer("/navigationEndpoint/watchPlaylistEndpoint/playlistId").and_then(Value::as_str).map(|id| format!("VL{id}"));
    let (kind, uri) = entity(list.as_deref().or_else(|| browse_id(v))?)?;
    learn(&uri, &title);
    Some(Card { uri, kind, title, subtitle, art, color: None, round: kind == EntityKind::Artist, track: None })
}

fn items(contents: &Value) -> Vec<Item> {
    let one = |c: &Value| {
        row(&c["musicResponsiveListItemRenderer"]).or_else(|| tile(&c["musicTwoRowItemRenderer"]).map(Item::Card))
    };
    contents.as_array().map(|c| c.iter().filter_map(one).collect()).unwrap_or_default()
}
fn tracks(contents: &Value) -> Vec<Track> {
    items(contents).into_iter().filter_map(|i| if let Item::Track(t) = i { Some(t) } else { None }).collect()
}
fn cards(contents: &Value) -> Vec<Card> {
    items(contents).into_iter().map(|i| match i {
        Item::Track(t) => track_card(t),
        Item::Card(c) => c,
    }).collect()
}

/// Shelves and grids, wherever they are in a page.
fn sections(v: &Value) -> Vec<HomeSection> {
    let mut out = Vec::new();
    for key in ["musicCarouselShelfRenderer", "gridRenderer", "musicShelfRenderer"] {
        for shelf in all(v, key) {
            let contents = if key == "gridRenderer" { &shelf["items"] } else { &shelf["contents"] };
            let title = match key {
                "musicCarouselShelfRenderer" => text(&shelf["header"]["musicCarouselShelfBasicHeaderRenderer"]["title"]),
                "gridRenderer" => text(&shelf["header"]["gridHeaderRenderer"]["title"]),
                _ => text(&shelf["title"]),
            };
            let cards = cards(contents);
            if !cards.is_empty() {
                out.push(HomeSection { title, subtitle: String::new(), cards })
            }
        }
    }
    out
}

/// The token for more of a list. Newer lists carry it in their last row.
fn more(list: &Value) -> Option<String> {
    let old = list.pointer("/continuations/0/nextContinuationData/continuation");
    let token = old.or_else(|| list["contents"].as_array()?.last()?.pointer("/continuationItemRenderer/continuationEndpoint/continuationCommand/token"));
    token.and_then(Value::as_str).map(str::to_owned)
}

// ---------------------------------------------------------------------------
// Pages

/// Moods and genres open as a page of shelves, like Home does.
const GENRE: &str = "wavly:genre:";
const EXPLORE: &str = "FEmusic_explore";
const GENRES: &str = "FEmusic_moods_and_genres";

pub async fn load_home(api: &ApiClient, chip: &str) -> Result<HomeData, CoreError> {
    let mut page = api.browse("FEmusic_home", Some(chip)).await?;
    let chip_of = |c: &Value| Some(HomeChip {
        id: c.pointer("/navigationEndpoint/browseEndpoint/params")?.as_str()?.into(),
        label: text(&c["text"]),
    });
    let mut home = HomeData { chips: all(&page, "chipCloudChipRenderer").into_iter().filter_map(chip_of).collect(), ..Default::default() };
    // A page holds two or three shelves. Four of them fill the screen and some more.
    for left in (0..4).rev() {
        home.sections.extend(sections(&page));
        let token = first(&page, "sectionListRenderer").or_else(|| first(&page, "sectionListContinuation")).and_then(more);
        let Some(token) = token.filter(|_| left > 0) else { break };
        match api.call("browse", Identity::Web, json!({ "continuation": token })).await {
            Ok(next) => page = next,
            // What is there already is worth more than an error.
            Err(_) => break,
        }
    }
    if chip.is_empty() {
        let recent = api.library.history().into_iter().take(8).map(track_card).collect::<Vec<_>>();
        if !recent.is_empty() {
            home.sections.insert(0, HomeSection { title: "Recently Played".into(), subtitle: String::new(), cards: recent })
        }
    }
    if home.sections.is_empty() {
        return Err(CoreError::Status { status: 200, body: "Home came back empty".into() });
    }
    Ok(home)
}

/// New releases, trending songs and new videos.
pub async fn load_explore(api: &ApiClient) -> Result<HomeData, CoreError> {
    Ok(HomeData { sections: sections(&api.browse(EXPLORE, None).await?), ..Default::default() })
}

pub async fn load_genre(api: &ApiClient, uri: &str) -> Result<HomeData, CoreError> {
    let params = uri.strip_prefix(GENRE).unwrap_or_default();
    let page = api.browse("FEmusic_moods_and_genres_category", Some(params)).await?;
    Ok(HomeData { greeting: first(&page, "musicHeaderRenderer").map(|h| text(&h["title"])).unwrap_or_default(), sections: sections(&page), ..Default::default() })
}

pub async fn load_browse(api: &ApiClient) -> Result<Vec<BrowseCard>, CoreError> {
    let page = api.browse(GENRES, None).await?;
    let card = |b: &Value| Some(BrowseCard {
        uri: format!("{GENRE}{}", b.pointer("/clickCommand/browseEndpoint/params")?.as_str()?),
        title: text(&b["buttonText"]),
        color: b.pointer("/solid/leftStripeColor").and_then(Value::as_u64).unwrap_or(0x7c3aed) as u32 & 0xffffff,
        art: Default::default(),
    });
    Ok(all(&page, "musicNavigationButtonRenderer").into_iter().filter_map(card).collect())
}

fn group_page(v: &Value, group: SearchGroup, query: &str) -> SearchData {
    let mut data = SearchData { query: query.into(), ..Default::default() };
    let Some(shelf) = first(v, "musicShelfRenderer").or_else(|| first(v, "musicShelfContinuation")) else { return data };
    if let Some(token) = more(shelf) {
        data.next.insert(group, token);
    }
    let contents = &shelf["contents"];
    match group {
        SearchGroup::Tracks => data.tracks = tracks(contents),
        SearchGroup::Videos => data.videos = tracks(contents),
        SearchGroup::Albums => data.albums = cards(contents),
        SearchGroup::Artists => data.artists = cards(contents),
        SearchGroup::Playlists => data.playlists = cards(contents),
    }
    data
}

fn top_result(v: &Value) -> Option<TopResult> {
    let card = first(v, "musicCardShelfRenderer")?;
    let title = runs(&card["title"]).first()?;
    let mut t = Track { title: text(&card["title"]), art: thumbnail(&card["thumbnail"]), playable: true, explicit: all(card, "iconType").iter().any(|i| *i == "MUSIC_EXPLICIT_BADGE"), ..Default::default() };
    if let Some(id) = title.pointer("/navigationEndpoint/watchEndpoint/videoId").and_then(Value::as_str) {
        t.uri = format!("wavly:track:{id}");
        credit(&mut t, runs(&card["subtitle"]));
        return Some(TopResult::Track(t));
    }
    let (kind, uri) = entity(browse_id(title)?)?;
    Some(TopResult::Card(Card { uri, kind, title: t.title, subtitle: text(&card["subtitle"]), art: t.art, color: None, round: kind == EntityKind::Artist, track: None }))
}

async fn ask_group(api: &ApiClient, query: &str, group: SearchGroup) -> Result<Value, CoreError> {
    api.call("search", Identity::Web, json!({ "query": query, "params": group.params() })).await
}
async fn search_group(api: &ApiClient, query: &str, group: SearchGroup) -> Result<SearchData, CoreError> {
    Ok(group_page(&ask_group(api, query, group).await?, group, query))
}

/// Songs only, without the rest of a search page.
pub async fn search_songs(api: &ApiClient, query: &str) -> Result<Vec<Track>, CoreError> {
    Ok(search_group(api, query, SearchGroup::Tracks).await?.tracks)
}

/// What the search field offers while one types.
#[derive(Clone, Debug, Default)]
pub struct Suggestions {
    /// Searches, as the part that was typed and how it goes on.
    pub queries: Vec<(String, String)>,
    pub cards: Vec<Card>,
}

pub async fn load_suggestions(api: &ApiClient, input: &str) -> Result<Suggestions, CoreError> {
    let v = api.call("music/get_search_suggestions", Identity::Web, json!({ "input": input })).await?;
    let mut out = Suggestions::default();
    for section in all(&v, "searchSuggestionsSectionRenderer") {
        for s in section["contents"].as_array().into_iter().flatten().filter_map(|c| c.pointer("/searchSuggestionRenderer/suggestion")) {
            // YouTube sets in bold what was typed.
            let part = |bold: bool| runs(s).iter().filter(|r| (r["bold"] == true) == bold).filter_map(|r| r["text"].as_str()).collect::<String>();
            out.queries.push((part(true), part(false)))
        }
        out.cards.extend(cards(&section["contents"]))
    }
    Ok(out)
}

pub async fn load_search(api: &ApiClient, query: &str) -> Result<SearchData, CoreError> {
    let one = |g| ask_group(api, query, g);
    let (all, tracks, videos, albums, artists, playlists) = tokio::join!(
        api.call("search", Identity::Web, json!({ "query": query })),
        one(SearchGroup::Tracks), one(SearchGroup::Videos), one(SearchGroup::Albums), one(SearchGroup::Artists), one(SearchGroup::Playlists),
    );
    // Read ahead: they tell how they write their names, and the others are credited to them.
    if let Ok(v) = &artists {
        group_page(v, SearchGroup::Artists, query);
    }
    let mut data = SearchData { query: query.into(), top: all.as_ref().ok().and_then(top_result), ..Default::default() };
    let mut failed = all.err();
    for (group, page) in SearchGroup::ALL.into_iter().zip([tracks, videos, albums, artists, playlists]) {
        match page {
            Ok(v) => data.extend(group, group_page(&v, group, query)),
            Err(e) => failed = Some(e),
        }
    }
    let empty = data.top.is_none() && data.tracks.is_empty() && data.albums.is_empty() && data.artists.is_empty() && data.playlists.is_empty();
    match failed {
        Some(e) if empty => Err(e),
        _ => Ok(data),
    }
}

pub async fn load_search_page(api: &ApiClient, query: &str, group: SearchGroup, token: &str) -> Result<SearchData, CoreError> {
    let v = api.call("search", Identity::Web, json!({ "continuation": token })).await?;
    Ok(group_page(&v, group, query))
}

fn no_page() -> CoreError {
    CoreError::Status { status: 404, body: "YouTube Music has no such page".into() }
}

pub async fn load_album(api: &ApiClient, uri: &str) -> Result<AlbumPage, CoreError> {
    let v = api.browse(uri.rsplit(':').next().unwrap_or_default(), None).await?;
    parse_album(&v, uri).ok_or_else(no_page)
}

fn parse_album(v: &Value, uri: &str) -> Option<AlbumPage> {
    let header = first(v, "musicResponsiveHeaderRenderer")?;
    let (title, art) = (text(&header["title"]), thumbnail(&header["thumbnail"]));
    let mut by = Track::default();
    credit(&mut by, runs(&header["straplineTextOne"]));
    let mut kind = String::new();
    let mut year = String::new();
    for run in runs(&header["subtitle"]) {
        match run["text"].as_str().unwrap_or("").trim() {
            "" | "•" => {}
            y if y.len() == 4 && y.parse::<u16>().is_ok() => year = y.into(),
            k => kind = k.into(),
        }
    }
    // Rows leave out what the header says.
    let mut list = tracks(&first(v, "musicShelfRenderer")?["contents"]);
    for t in &mut list {
        t.album = Some(AlbumRef { uri: uri.into(), name: title.clone() });
        t.art = art.clone();
        if t.artists.is_empty() {
            (t.artists, t.artist_names) = (by.artists.clone(), by.artist_names.clone())
        }
    }
    Some(AlbumPage {
        uri: uri.into(), title, artists: by.artists, artist_names: by.artist_names, art, color: None,
        total_ms: list.iter().map(|t| t.duration_ms).sum(), tracks: list, year, album_type: kind,
        label: String::new(), copyright: String::new(),
    })
}

/// How many songs an artist page lists, as on the phone.
const TOP_SONGS: usize = 20;

pub async fn load_artist(api: &ApiClient, uri: &str) -> Result<ArtistPage, CoreError> {
    let v = api.browse(uri.rsplit(':').next().unwrap_or_default(), None).await?;
    let (mut page, songs) = parse_artist(&v, uri).ok_or_else(no_page)?;
    // The page itself lists five songs. The playlist behind them has the rest.
    if let Some(id) = songs {
        if let Ok(list) = load_playlist_part(api, &format!("wavly:playlist:{id}"), 1).await {
            if list.tracks.len() > page.top_tracks.len() {
                page.top_tracks = list.tracks.into_iter().take(TOP_SONGS).collect()
            }
        }
    }
    Ok(page)
}

fn parse_artist(v: &Value, uri: &str) -> Option<(ArtistPage, Option<String>)> {
    let header = first(&v["header"], "musicImmersiveHeaderRenderer").or_else(|| first(&v["header"], "musicVisualHeaderRenderer"))?;
    let art = thumbnail(&header["thumbnail"]);
    learn(uri, &text(&header["title"]));
    let shelf = first(v, "musicShelfRenderer");
    let mut page = ArtistPage {
        uri: uri.into(),
        name: text(&header["title"]),
        bio: text(&header["description"]),
        monthly_listeners: amount(&text(&header["monthlyListenerCount"])).unwrap_or(0),
        followers: first(&header["subscriptionButton"], "subscriberCountText").and_then(|c| amount(&text(c))).unwrap_or(0),
        header_art: art.clone(),
        art,
        top_tracks: shelf.map(|s| tracks(&s["contents"])).unwrap_or_default(),
        ..Default::default()
    };
    for shelf in all(v, "musicCarouselShelfRenderer") {
        for section in sections(&json!({ "musicCarouselShelfRenderer": shelf })) {
            match section.title.as_str() {
                "Albums" => page.albums = section.cards,
                "Singles & EPs" | "Singles" => page.singles = section.cards,
                _ => page.more.push(section),
            }
        }
    }
    let songs = shelf.and_then(|s| s.pointer("/bottomEndpoint/browseEndpoint/browseId")).and_then(Value::as_str);
    Some((page, songs.filter(|id| id.starts_with("VL")).map(str::to_owned)))
}

/// YouTube hands out a playlist in pages of a hundred. No list here is longer than this many.
const PLAYLIST_PAGES: usize = 30;

/// The playlists of the YouTube Music account that is signed in.
pub async fn load_own_playlists(api: &ApiClient) -> Result<Vec<Card>, CoreError> {
    let v = api.browse("FEmusic_liked_playlists", None).await?;
    let mut list: Vec<Card> = all(&v, "gridRenderer").iter().flat_map(|g| cards(&g["items"])).collect();
    list.retain(|c| c.kind == EntityKind::Playlist && c.uri.starts_with("wavly:playlist:VL"));
    Ok(list)
}
/// Name, handle and picture of that account.
pub async fn load_own_profile(api: &ApiClient) -> Result<(String, String), CoreError> {
    let v = api.call("account/account_menu", Identity::Web, json!({})).await?;
    let head = first(&v, "activeAccountHeaderRenderer").ok_or_else(no_page)?;
    let photo = head.pointer("/accountPhoto/thumbnails").and_then(Value::as_array).and_then(|l| l.last()).and_then(|t| t["url"].as_str());
    Ok((text(&head["accountName"]), photo.unwrap_or_default().to_owned()))
}

pub async fn load_playlist(api: &ApiClient, uri: &str) -> Result<PlaylistPage, CoreError> {
    if uri == COLLECTION_TRACKS_URI {
        return Ok(api.library.liked());
    }
    if crate::library::Library::is_own(uri) {
        return api.library.own(uri).ok_or_else(no_page);
    }
    if uri.starts_with(crate::account::SHARED) {
        return api.account.shared_playlist(uri).await;
    }
    load_playlist_part(api, uri, PLAYLIST_PAGES).await
}

async fn load_playlist_part(api: &ApiClient, uri: &str, pages: usize) -> Result<PlaylistPage, CoreError> {
    let id = uri.rsplit(':').next().unwrap_or_default();
    let v = api.browse(&if id.starts_with("VL") { id.into() } else { format!("VL{id}") }, None).await?;
    let (mut page, mut token) = parse_playlist(&v, uri).ok_or_else(no_page)?;
    for _ in 1..pages {
        let Some(next) = token else { break };
        let v = api.call("browse", Identity::Web, json!({ "continuation": next })).await?;
        let list = first(&v, "continuationItems").map(|c| json!({ "contents": c }));
        let Some(list) = list.or_else(|| first(&v, "musicPlaylistShelfContinuation").cloned()) else { break };
        page.tracks.extend(tracks(&list["contents"]));
        token = more(&list)
    }
    page.total_tracks = page.tracks.len() as u64;
    page.total_ms = page.tracks.iter().map(|t| t.duration_ms).sum();
    Ok(page)
}

fn parse_playlist(v: &Value, uri: &str) -> Option<(PlaylistPage, Option<String>)> {
    let shelf = first(v, "musicPlaylistShelfRenderer").or_else(|| first(v, "musicShelfRenderer"))?;
    let header = first(v, "musicResponsiveHeaderRenderer").or_else(|| first(v, "musicDetailHeaderRenderer"));
    let mut page = PlaylistPage { uri: uri.into(), tracks: tracks(&shelf["contents"]), ..Default::default() };
    if let Some(h) = header {
        page.title = text(&h["title"]);
        page.art = thumbnail(&h["thumbnail"]);
        page.description = first(&h["description"], "description").map(text).unwrap_or_default();
        let stack = h.pointer("/facepile/avatarStackViewModel/text/content").and_then(Value::as_str);
        page.owner = stack.map_or_else(|| text(&h["straplineTextOne"]), str::to_owned);
    }
    Some((page, more(shelf)))
}

/// A row of a watch queue. It says more about a track than any other list does.
fn panel(v: &Value) -> Option<Track> {
    let mut t = Track {
        uri: format!("wavly:track:{}", v["videoId"].as_str()?),
        title: text(&v["title"]),
        art: thumbnail(&v["thumbnail"]),
        explicit: explicit(v),
        playable: v["unplayableText"].is_null(),
        ..Default::default()
    };
    credit(&mut t, runs(&v["longBylineText"]));
    t.duration_ms = clock(&text(&v["lengthText"])).unwrap_or(0);
    Some(t)
}

/// The watch queue of `list`, or of the station YouTube Music plays after `id`.
async fn watch(api: &ApiClient, id: Option<&str>, list: &str) -> Result<Value, CoreError> {
    let mut body = json!({ "playlistId": list, "isAudioOnly": true, "enablePersistentPlaylistPanel": true });
    if let Some(id) = id {
        body["videoId"] = id.into()
    }
    api.call("next", Identity::Web, body).await
}
fn panels(v: &Value) -> Vec<Track> {
    let list = first(v, "playlistPanelRenderer").map(|p| &p["contents"]).and_then(Value::as_array);
    // Some rows pair a song with its video. The first of the two is the one the station plays.
    list.into_iter().flatten().filter_map(|c| first(c, "playlistPanelVideoRenderer").and_then(panel)).collect()
}

pub async fn load_track(api: &ApiClient, uri: &str) -> Result<Track, CoreError> {
    let id = uri.rsplit(':').next().unwrap_or_default();
    let v = watch(api, Some(id), &format!("RDAMVM{id}")).await?;
    panels(&v).into_iter().find(|t| t.uri == uri).or_else(|| panels(&v).into_iter().next()).ok_or_else(no_page)
}

/// What to play after `track`, when a list has come to its end.
pub async fn load_autoplay(api: &ApiClient, track: &str) -> Result<Vec<Track>, CoreError> {
    let id = track.rsplit(':').next().unwrap_or_default();
    let v = watch(api, Some(id), &format!("RDAMVM{id}")).await?;
    let list: Vec<Track> = panels(&v).into_iter().filter(|t| t.uri != track && t.playable).collect();
    if list.is_empty() { Err(no_page()) } else { Ok(list) }
}

/// The browse id of the Lyrics tab of a track.
pub(crate) async fn lyrics_tab(api: &ApiClient, id: &str) -> Option<String> {
    let v = watch(api, Some(id), &format!("RDAMVM{id}")).await.ok()?;
    let tabs = all(&v, "browseEndpoint");
    let tab = tabs.into_iter().find(|b| first(b, "pageType").is_some_and(|p| p == "MUSIC_PAGE_TYPE_TRACK_LYRICS"))?;
    tab["browseId"].as_str().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_clocks() {
        assert_eq!([amount("4.5B plays"), amount("63.6M"), amount("1,204 views"), amount("No views")], [Some(4_500_000_000), Some(63_600_000), Some(1204), None]);
        assert_eq!([clock("3:42"), clock("1:02:03"), clock("3:4"), clock("Lover"), clock("Re: Stacks")], [Some(222_000), Some(3_723_000), None, None, None]);
    }

    #[test]
    fn a_picture_in_any_size() {
        let art = art_from_url("https://yt3.googleusercontent.com/abc=w60-h60-l90-rj");
        assert_eq!(art.pick(200).unwrap(), "https://yt3.googleusercontent.com/abc=w300-h300-l90-rj");
        assert_eq!(art_from_url("https://i.ytimg.com/vi/x/hq720.jpg?a=b").pick(9999).unwrap(), "https://i.ytimg.com/vi/x/hq720.jpg?a=b");
    }

    #[test]
    fn credits_sort_out_artists_album_and_length() {
        let link = |text: &str, id: &str| json!({"text": text, "navigationEndpoint": {"browseEndpoint": {"browseId": id}}});
        let dot = json!({"text": " • "});
        let mut t = Track::default();
        credit(&mut t, &[json!({"text": "Song"}), dot.clone(), link("Ado", "UC1"), json!({"text": " & "}), link("Vaundy", "UC2"), dot.clone(), link("Kyogen", "MPREb_9"), dot.clone(), json!({"text": "3:25"}), json!({"text": "1.2M plays"})]);
        assert_eq!((t.artist_names.as_str(), t.duration_ms, t.playcount), ("Ado, Vaundy", 205_000, Some(1_200_000)));
        assert_eq!(t.album.unwrap().uri, "wavly:album:MPREb_9");
        let mut t = Track::default();
        credit(&mut t, &[json!({"text": "Nobody Special"}), dot, json!({"text": "2021"})]);
        assert_eq!((t.artist_names.as_str(), t.artists[0].uri.as_str()), ("Nobody Special", ""));
    }

    #[test]
    fn songs_are_by_the_name_of_the_artist() {
        let link = |text: &str, id: &str| json!({"text": text, "navigationEndpoint": {"browseEndpoint": {"browseId": id}}});
        let column = |runs: Value| json!({"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": runs}}});
        let artist = json!({"flexColumns": [column(json!([{"text": "Tulus"}])), column(json!([{"text": "Artist"}]))], "navigationEndpoint": {"browseEndpoint": {"browseId": "UC_catalog"}}});
        let album = json!({"flexColumns": [column(json!([{"text": "Gajah"}])), column(json!([{"text": "Album"}, {"text": " • "}, link("Muhammad Tulus", "UC_catalog")]))], "navigationEndpoint": {"browseEndpoint": {"browseId": "MPREb_gajah"}}});
        row(&artist);
        let Some(Item::Card(card)) = row(&album) else { panic!() };
        assert_eq!(card.subtitle, "Album • Tulus");
        let mut t = Track::default();
        credit(&mut t, &[link("Muhammad Tulus", "UC_catalog")]);
        assert_eq!((t.artist_names.as_str(), t.artists[0].uri.as_str()), ("Tulus", "wavly:artist:UC_catalog"));
    }

    /// Talks to YouTube: `cargo test -p wavly-core -- --ignored`.
    #[tokio::test]
    #[ignore = "needs the network"]
    async fn every_page_loads() {
        let dir = tempfile::tempdir().unwrap();
        let api = ApiClient::with_library(std::sync::Arc::new(crate::library::Library::open(&dir.path().join("l.json"), None)));
        let (home, explore, genres, search) = tokio::join!(load_home(&api, ""), load_explore(&api), load_browse(&api), load_search(&api, "taylor swift lover"));
        let (home, explore, genres, search) = (home.unwrap(), explore.unwrap(), genres.unwrap(), search.unwrap());
        assert!(home.sections.len() >= 4 && home.chips.len() > 5, "{} {}", home.sections.len(), home.chips.len());
        assert!(explore.sections.len() >= 3 && genres.len() > 20);
        assert!(search.top.is_some());
        let found = [search.tracks.len(), search.videos.len(), search.albums.len(), search.artists.len(), search.playlists.len()];
        println!("search found {found:?}");
        assert!(found.iter().zip([10, 10, 5, 1, 5]).all(|(n, least)| *n >= least), "{found:?}");
        let song = &search.tracks[0];
        assert!(song.duration_ms > 60_000 && !song.artists[0].uri.is_empty() && song.album.is_some(), "{song:?}");
        let token = &search.next[&SearchGroup::Tracks];
        assert!(load_search_page(&api, "", SearchGroup::Tracks, token).await.unwrap().tracks.len() > 5);
        let (genre, album, artist, list, radio, one) = tokio::join!(
            load_genre(&api, &genres[0].uri), load_album(&api, &search.albums[0].uri), load_artist(&api, &search.artists[0].uri),
            load_playlist(&api, &search.playlists[0].uri), load_autoplay(&api, &song.uri), load_track(&api, &song.uri),
        );
        assert!(!genre.unwrap().sections.is_empty());
        let album = album.unwrap();
        assert!(album.tracks.len() > 3 && album.tracks[0].duration_ms > 0 && !album.artist_names.is_empty() && album.year.len() == 4, "{album:?}");
        let artist = artist.unwrap();
        assert!(artist.top_tracks.len() >= 10 && !artist.albums.is_empty() && !artist.more.is_empty() && artist.monthly_listeners > 1000);
        let list = list.unwrap();
        assert!(list.tracks.len() > 3 && !list.title.is_empty() && !list.owner.is_empty());
        assert!(radio.unwrap().len() > 10);
        assert_eq!(one.unwrap().title, song.title);
        // A list of more than one page.
        assert!(load_playlist(&api, "wavly:playlist:PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI").await.unwrap().tracks.len() > 100);
    }
}
