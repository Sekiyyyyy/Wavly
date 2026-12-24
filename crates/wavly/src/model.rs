use super::*;
pub use crate::i18n::Language;
pub use wavly_core::{
    replay::{Period, Summary},
    stream::AudioQuality,
};

pub const LIKED: &str = COLLECTION_TRACKS_URI;
pub const LOCAL: &str = "wavly:files";
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Route {
    Home(String),
    /// New releases and what is trending.
    New,
    /// What is kept on this device.
    Downloads,
    Search(String),
    Library(String),
    Item(String, u64),
    Recents(u64),
    Replay(Period),
    Files,
    Settings,
    Lyrics(String),
    /// Somebody by their username, or the listener without one.
    Profile(String),
    /// Listen Together, with an invite if there is one.
    Party(String),
}
impl Route {
    pub fn home() -> Self {
        Self::Home(String::new())
    }
    pub fn library() -> Self {
        Self::Library(String::new())
    }
    pub fn item(u: &str) -> Self {
        Self::Item(u.into(), 0)
    }
    pub fn uri(&self) -> &str {
        match self {
            Self::Item(u, _) | Self::Library(u) => u,
            Self::Files => LOCAL,
            _ => "",
        }
    }
    /// The page of a uri of this app, or of a link to YouTube.
    pub fn link(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        if wavly_core::party::parse_invite(raw).is_some() {
            return Some(Self::Party(raw.into()));
        }
        if let Some(name) = raw.strip_prefix(accounts::PERSON).or_else(|| wavly_core::account::own_link(raw)?.strip_prefix("/u/")) {
            let name = wavly_core::account::username(name.split(['?', '/', '#']).next()?);
            return (!name.is_empty()).then_some(Self::Profile(name));
        }
        let uri = if raw.starts_with("https://") { uri_of(raw)? } else { raw.to_owned() };
        let mut parts = uri.strip_prefix("wavly:")?.splitn(2, ':');
        let (kind, id) = (parts.next()?, parts.next()?);
        let valid = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.=%".contains(c));
        (valid && matches!(kind, "track" | "playlist" | "artist" | "album" | "collection" | "genre")).then(|| Self::item(&uri))
    }
}

fn uri_of(link: &str) -> Option<String> {
    let rest = link.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let value = |name: &str| query.split('#').next()?.split('&').find_map(|p| p.strip_prefix(name)?.strip_prefix('='));
    if wavly_core::account::own_link(link).is_some() {
        let (kind, id) = path.split_once('/')?;
        return match kind {
            "track" => Some(format!("wavly:track:{id}")),
            "p" => Some(format!("{}{id}", wavly_core::account::SHARED)),
            _ => None,
        };
    }
    if host == "youtu.be" {
        return Some(format!("wavly:track:{path}"));
    }
    if !matches!(host, "music.youtube.com" | "www.youtube.com" | "youtube.com" | "m.youtube.com") {
        return None;
    }
    Some(match path.trim_end_matches('/').split_once('/').unwrap_or((path, "")) {
        ("watch", _) => format!("wavly:track:{}", value("v")?),
        ("playlist", _) => format!("wavly:playlist:VL{}", value("list")?),
        ("channel", id) => format!("wavly:artist:{id}"),
        ("browse", id) if id.starts_with("MPREb_") => format!("wavly:album:{id}"),
        ("browse", id) if id.starts_with("UC") => format!("wavly:artist:{id}"),
        ("browse", id) if id.starts_with("VL") => format!("wavly:playlist:{id}"),
        _ => return None,
    })
}

#[derive(Clone)]
pub enum Page {
    Home(HomeData),
    Browse(Vec<BrowseCard>),
    Search(SearchData),
    Library(LibraryV3),
    List(PlaylistPage),
    Album(AlbumPage),
    Artist(ArtistPage),
    Track(Track),
    Recent(Vec<Track>),
    Replay(Summary),
    Files(Vec<Track>),
    Lyrics(lyrics::Lyrics),
    Profile(Box<wavly_core::account::ProfileView>),
}
impl Page {
    pub fn playback(&self) -> Option<(&str, &str, &[Track])> {
        Some(match self {
            Self::List(p) => (item_title(&p.uri, &p.title), &p.uri, &p.tracks),
            Self::Album(p) => (&p.title, &p.uri, &p.tracks),
            Self::Artist(p) => (&p.name, &p.uri, &p.top_tracks),
            Self::Track(t) => (&t.title, &t.uri, std::slice::from_ref(t)),
            Self::Files(ts) => (tr("Local Files"), LOCAL, ts),
            Self::Search(s) => (tr("Search"), "", &s.tracks),
            _ => return None,
        })
    }
    pub fn color(&self) -> Option<u32> {
        match self {
            Self::List(p) => p.color,
            Self::Album(p) => p.color,
            Self::Artist(p) => p.color,
            Self::Track(t) => t.color,
            _ => None,
        }
    }
}

/// Local playlist cover art, keyed by the playlist URI. The image is copied
/// into the app's data dir and loaded by the worker without network requests.
pub fn playlist_cover_art(path: &str) -> ImageSet {
    ImageSet {
        sources: vec![ImageSource {
            url: format!("wavly-cover:{path}"),
            width: Some(640),
            height: Some(640),
        }],
        ..Default::default()
    }
}

pub fn apply_playlist_covers(page: &mut Page, covers: &HashMap<String, String>) {
    let card = |c: &mut Card| {
        if let Some(path) = covers.get(&c.uri) {
            c.art = playlist_cover_art(path);
        }
    };
    match page {
        Page::List(l) => {
            if let Some(path) = covers.get(&l.uri) {
                l.art = playlist_cover_art(path);
            }
        }
        Page::Library(l) => {
            for item in &mut l.items {
                if item.kind == LibraryKind::Playlist {
                    if let Some(path) = covers.get(&item.uri) {
                        item.art = playlist_cover_art(path);
                    }
                }
            }
        }
        Page::Home(h) => {
            for section in &mut h.sections {
                for c in &mut section.cards {
                    card(c);
                }
            }
        }
        Page::Search(s) => {
            if let Some(TopResult::Card(c)) = s.top.as_mut() {
                card(c);
            }
            for c in &mut s.playlists {
                card(c);
            }
        }
        _ => {}
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Pane {
    #[default]
    None,
    Queue,
    Lyrics,
    AudioOutput,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Transition {
    #[default]
    None,
    Reveal,
    Slide(f32),
    Morph,
}
pub const MORPH_DURATION: f64 = 0.26;
pub const PAGE_FADE: f64 = 0.26;
pub const SPINNER_FADE: f64 = 0.26;
#[derive(Clone)]
pub struct CoverMorph {
    pub art: ImageSet,
    /// Whether the cover is a circle where the flight starts and where it ends.
    pub round: [bool; 2],
    pub fallback: Icon,
    pub from: Rect,
    pub to: Rect,
    pub dest_route: Route,
    pub at: f64,
    pub reverse: bool,
}
#[derive(Clone)]
pub struct MorphBack {
    pub origin: Route,
    pub dest: Route,
    pub art: ImageSet,
    /// Whether the cover is a circle in the card and on the page.
    pub round: [bool; 2],
    pub fallback: Icon,
    pub card: Rect,
    pub hero: Option<Rect>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FpsLimit {
    Fps60,
    Fps90,
    #[default]
    #[serde(alias = "Monitor")]
    Adaptive,
}
impl FpsLimit {
    pub fn interval(self) -> Option<std::time::Duration> {
        match self {
            Self::Fps60 => Some(std::time::Duration::from_micros(16_666)),
            Self::Fps90 => Some(std::time::Duration::from_micros(11_111)),
            Self::Adaptive => None,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ArtworkQuality {
    Low,
    #[default]
    Default,
    Highest,
}
impl ArtworkQuality {
    pub const ALL: [Self; 3] = [Self::Low, Self::Default, Self::Highest];

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Default => "Default",
            Self::Highest => "Highest",
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CloseBehavior {
    #[default]
    MinimizeToTray,
    Quit,
}
/// Order of the library. Pinned entries stay on top in all of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum LibrarySort {
    #[default]
    Recents,
    Added,
    Name,
    Creator,
}
impl LibrarySort {
    pub const ALL: [(Self, &'static str); 4] = [(Self::Recents, "Recents"), (Self::Added, "Recently added"), (Self::Name, "Alphabetical"), (Self::Creator, "Creator")];
}
/// Sizes of the interface. The usual one is in the middle.
const ZOOM: [f32; 7] = [0.7, 0.8, 0.9, 1., 1.1, 1.2, 1.3];
/// Steps there are in either direction.
pub const ZOOM_STEPS: i8 = 3;
/// The factor `steps` away from the usual size.
pub fn zoom(steps: i8) -> f32 {
    ZOOM[(ZOOM_STEPS + steps.clamp(-ZOOM_STEPS, ZOOM_STEPS)) as usize]
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaylistSort {
    #[default]
    Custom,
    Title,
    Artist,
    Album,
    Added,
    Duration,
}
impl PlaylistSort {
    pub fn default_desc(self) -> bool {
        matches!(self, Self::Added)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PlaylistSortSetting {
    pub key: PlaylistSort,
    pub desc: bool,
}
impl PlaylistSortSetting {
    pub fn new(key: PlaylistSort) -> Self {
        Self {
            key,
            desc: key.default_desc(),
        }
    }
}
pub const PLAYLIST_SORTS: [PlaylistSort; 6] = [
    PlaylistSort::Custom,
    PlaylistSort::Title,
    PlaylistSort::Artist,
    PlaylistSort::Album,
    PlaylistSort::Added,
    PlaylistSort::Duration,
];
pub const LIKED_SORTS: [PlaylistSort; 5] = [
    PlaylistSort::Added,
    PlaylistSort::Title,
    PlaylistSort::Artist,
    PlaylistSort::Album,
    PlaylistSort::Duration,
];
pub fn playlist_sort_label(key: PlaylistSort, liked: bool) -> &'static str {
    match key {
        PlaylistSort::Custom => tr("Custom order"),
        PlaylistSort::Title => tr("Title"),
        PlaylistSort::Artist => tr("Artist"),
        PlaylistSort::Album => tr("Album"),
        PlaylistSort::Added if liked => tr("Recently added"),
        PlaylistSort::Added => tr("Added to playlist"),
        PlaylistSort::Duration => tr("Duration"),
    }
}
pub fn playlist_sort_order(tracks: &[Track], setting: PlaylistSortSetting) -> Vec<usize> {
    let mut order: Vec<usize> = (0..tracks.len()).collect();
    if setting.key == PlaylistSort::Custom || tracks.len() < 2 {
        return order;
    }
    let desc = setting.desc;
    order.sort_by(|&ia, &ib| {
        let a = &tracks[ia];
        let b = &tracks[ib];
        let cmp = match setting.key {
            PlaylistSort::Custom => std::cmp::Ordering::Equal,
            PlaylistSort::Title => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
            PlaylistSort::Artist => a
                .artist_names
                .to_lowercase()
                .cmp(&b.artist_names.to_lowercase()),
            PlaylistSort::Album => {
                let an = a.album.as_ref().map_or("", |x| x.name.as_str());
                let bn = b.album.as_ref().map_or("", |x| x.name.as_str());
                an.to_lowercase().cmp(&bn.to_lowercase())
            }
            PlaylistSort::Added => {
                return match (a.added_at.is_empty(), b.added_at.is_empty()) {
                    (true, true) => std::cmp::Ordering::Equal,
                    (true, false) => std::cmp::Ordering::Greater,
                    (false, true) => std::cmp::Ordering::Less,
                    _ if desc => b.added_at.cmp(&a.added_at),
                    _ => a.added_at.cmp(&b.added_at),
                };
            }
            PlaylistSort::Duration => a.duration_ms.cmp(&b.duration_ms),
        };
        if desc {
            cmp.reverse()
        } else {
            cmp
        }
    });
    order
}
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Extras {
    pub last_volume: Option<f32>,
    pub history: Vec<String>,
    pub discord: bool,
    pub reduce: bool,
    pub theme: theme::ThemeId,
    /// Opaque panels instead of glass.
    pub solid: bool,
    /// The sidebar is folded to icons.
    pub compact: bool,
    /// The Now Playing panel was closed.
    pub dock_hidden: bool,
    pub library_sort: LibrarySort,
    /// Steps larger or smaller than usual, for [`zoom`].
    pub zoom: i8,
    pub eco: bool,
    pub fps_limit: FpsLimit,
    pub close_behavior: CloseBehavior,
    /// Was asked whether the older Wavly should go.
    pub asked_older: bool,
    pub plain: bool,
    pub output: Option<String>,
    /// Seconds a song and the next one overlap.
    pub crossfade: u8,
    /// Covers stay still, and videos are not shown, or only up to so many lines.
    pub still_covers: bool,
    pub no_video: bool,
    pub video_height: u32,
    /// Songs go over into each other on the beat, for at most so many bars.
    pub automix: bool,
    pub automix_bars: u8,
    pub audio_quality: AudioQuality,
    /// Change it with [`Desk::set_artwork`].
    pub artwork: ArtworkQuality,
    #[serde(default)]
    pub language: Option<Language>,
    pub no_keys: bool,
    pub custom_css: bool,
    #[serde(default = "normal_size")]
    pub lyric_size: usize,
    pub offset: i32,
    pub no_sweep: bool,
    /// Lyrics stay as they are, without their Indonesian translation.
    #[serde(default)]
    pub no_translation: bool,
    /// Sources of lyrics in the order they count, and those that are not asked.
    pub lyric_order: Vec<lyrics::Source>,
    pub lyric_off: Vec<lyrics::Source>,
    /// The first source wins even if it only has the time of whole lines.
    pub lyric_order_only: bool,
    /// The name others see in a party, if not that of the account, and the server of parties.
    pub party_name: String,
    pub party_server: String,
    /// What was opened from the search.
    #[serde(default)]
    pub local_recent: Vec<RecentItem>,
    #[serde(default)]
    pub blocked_artists: Vec<String>,
    pub eq_enabled: bool,
    #[serde(default = "flat_eq")]
    pub eq_gains: [f32; EQ_BANDS],
    pub eq_preset: usize,
    pub eq_pro: bool,
    pub eq_detail: [f32; 6],
    pub eq_preamp: Option<f32>,
    pub eq_no_spectrum: bool,
    #[serde(
        default,
        alias = "eq_underwater",
        deserialize_with = "crate::equalizer::deserialize_effect_index"
    )]
    pub eq_effect: u8,
    pub eq_saved: Vec<(String, equalizer::Curve)>,
    pub eq_devices: HashMap<String, equalizer::Profile>,
    pub eq_name: Option<String>,
    #[serde(default)]
    pub playlist_sort: HashMap<String, PlaylistSortSetting>,
    /// Local cover images (playlist URI -> file path inside the data dir).
    #[serde(default)]
    pub playlist_covers: HashMap<String, String>,
}
fn normal_size() -> usize {
    1
}
fn flat_eq() -> [f32; EQ_BANDS] {
    [0.0; EQ_BANDS]
}
pub const EQ_CUSTOM: usize = EQ_PRESETS.len();
pub const EQ_PRESETS: &[(&str, [f32; EQ_BANDS])] = &[
    ("Flat", [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Acoustic", [4.0, 3.0, 1.0, 1.5, 2.5, 2.0]),
    ("Bass Booster", [5.0, 4.0, 3.0, 1.0, 0.0, 0.0]),
    ("Bass Reducer", [-3.0, -3.0, -1.0, 0.0, 0.0, 0.0]),
    ("Classical", [4.0, 3.0, 0.0, 0.0, 0.0, 3.0]),
    ("Dance", [5.0, 3.0, 0.0, 1.0, 3.0, 4.0]),
    ("Deep", [4.0, 2.0, 0.0, 1.0, 3.0, 2.0]),
    ("Electronic", [4.0, 2.0, 0.0, 0.0, 3.0, 5.0]),
    ("Hip-Hop", [5.0, 3.0, 0.0, 1.0, 2.0, 1.0]),
    ("Jazz", [3.0, 1.0, 0.0, 1.0, 2.0, 3.0]),
    ("Latin", [3.0, 0.0, 0.0, 1.0, 3.0, 4.0]),
    ("Loudness", [5.0, 3.0, 0.0, 0.0, 3.0, 4.0]),
    ("Lounge", [3.0, 0.0, 0.0, 0.0, 2.0, 3.0]),
    ("Piano", [3.0, 1.0, 0.0, 1.0, 2.0, 3.0]),
    ("Pop", [-1.0, -1.0, 2.0, 3.0, 2.0, 0.0]),
    ("R&B", [4.0, 2.0, 0.0, 1.0, 2.0, 1.0]),
    ("Rock", [4.0, 2.0, 0.0, 1.0, 3.0, 4.0]),
    ("Small Speakers", [4.0, 2.0, 0.0, -1.0, -2.0, -2.0]),
    ("Spoken Word", [-2.0, -1.0, 0.0, 2.0, 3.0, 1.0]),
    ("Treble Booster", [0.0, 0.0, 0.0, 1.0, 3.0, 5.0]),
    ("Treble Reducer", [0.0, 0.0, 0.0, -2.0, -3.0, -3.0]),
    ("Vocal Booster", [-1.0, -2.0, 0.0, 3.0, 3.0, 2.0]),
];
impl Extras {
    pub fn bars(&self) -> u8 {
        if self.automix_bars == 0 { 16 } else { self.automix_bars }
    }
    pub fn toggle_mute(&mut self, current: f32) -> f32 {
        if current > 0.0 {
            self.last_volume = Some(current);
            0.0
        } else {
            self.last_volume.unwrap_or(0.3)
        }
    }

    pub fn remember(&mut self, q: &str) {
        if q.trim().is_empty() {
            return;
        }
        self.history.retain(|s| !s.eq_ignore_ascii_case(q));
        self.history.insert(0, q.into());
        self.history.truncate(10)
    }
}
pub type Pages = HashMap<Route, Arc<Page>>;
#[derive(Default)]
pub struct View {
    pub eq: equalizer::Editor,
    pub edit_when_ready: Option<String>,
    pub membership: HashMap<String, bool>,
    pub revision: u64,
    pub radio_seq: u64,
    pub mini_requested: bool,
    pub mini_artwork: mini::MiniArtwork,
    pub mini_lyrics: mini::MiniLyricsCache,
    pub recent_start: Option<(String, f64)>,
    pub past: Vec<Route>,
    pub forward: Vec<Route>,
    pub entered: f64,
    pub query: String,
    pub search_at: Option<f64>,
    pub focus_search: bool,
    /// Some text field has the keyboard, so letters are not shortcuts.
    pub editing: bool,
    /// The search field has it.
    pub searching: bool,
    /// Library filter, an index into `library::KINDS`. `None` shows everything.
    pub kind: Option<usize>,
    /// The filtered library, the whole one and the open folder, in order. Kept until something
    /// they depend on changes.
    pub found: [Option<library::Found>; 3],
    /// The button that the menu of sort orders and views grows from.
    pub library_sort: Rect,
    /// The list that played last, and since when which ones did. Kept over reloads.
    pub library_last: String,
    pub library_played: HashMap<String, String>,
    /// The sidebar shows icons only.
    pub rail: bool,
    /// Lists and texts that were asked to show everything.
    pub opened: HashSet<String>,
    /// What floats over the page.
    pub floating: [Rect; 2],
    /// The button the player menu grows from, and the speaker with its slider.
    pub more: Rect,
    pub speaker: Rect,
    /// A soft round light, for washes.
    pub glow: Option<ImageId>,
    pub flow: wave::Flow,
    /// The window was maximized before it covered the screen.
    pub was_maximized: bool,
    pub local_filter: String,
    pub pane: Pane,
    pub last_pane: Pane,
    pub expanded: bool,
    pub seek: Option<f32>,
    pub menu: Option<menus::Menu>,
    pub menu_pos: Vec2,
    pub menu_time: f64,
    pub menu_focus: bool,
    pub menu_exit: Option<menus::MenuExit>,
    pub submenu: Option<menus::Submenu>,
    pub submenu_pos: Vec2,
    pub submenu_time: f64,
    pub right_targets: Vec<(Rect, menus::Menu)>,
    /// How many of them belong to the page, and so lie under the player.
    pub page_targets: usize,
    pub create_add_track: Option<Track>,
    pub sleep: Option<SleepTimer>,
    /// Settings asked for it. `Wavly::update` has the window and the timings it needs.
    pub copy_debug_info: bool,
    pub cache_bytes: Option<u64>,
    pub scanning: bool,
    pub rescan: bool,
    pub error_serial: u64,
    pub finished: u64,
    pub saved_at: f64,
    pub snapshot_ready: bool,
    pub last_presence: Option<(String, bool, i64)>,
    pub pending_play: Option<Route>,
    pub restore: Option<Route>,
    pub started: bool,
    pub outputs: Option<Vec<(String, String)>>,
    pub fullscreen: bool,
    pub media_tried: bool,
    pub media_error: bool,
    pub stage: stage::Stage,
    pub loading_done: Option<f64>,
    pub loading_out_from: f32,
    pub loading_since: Option<f64>,
    pub page_in_at: f64,
    pub cover_morph: Option<CoverMorph>,
    pub morph_back: Option<MorphBack>,
    pub hero_current: Option<(Route, Rect)>,
    pub rendering_old: bool,
    pub search_history_open: bool,
    /// What the search field offers, the text it was asked for, and the line the arrow keys are on.
    pub offers: Suggestions,
    pub offered: String,
    pub chosen: Option<usize>,
    pub import: Option<importer::Sheet>,
    pub import_id: u64,
    pub account: accounts::State,
    pub party: together::State,
    pub screen: screen::State,
    pub lyric_sheet: bool,
    pub share: Option<share::Sheet>,
    pub search_rect: Rect,
    pub search_filter: usize,
    /// When the current UI language was picked, for the fade/slide swap.
    pub lang_at: f64,
    /// Scroll position of each search page and filter. The state of a scroll
    /// area is forgotten when it is not drawn for a while.
    pub search_scroll: HashMap<(Route, usize), Place>,
    /// Where the endless list of the search page drawn last starts on screen.
    pub search_list: Option<(ListKind, f32)>,
    pub search_loading: HashSet<(Route, SearchGroup)>,
    pub search_errors: HashMap<(Route, SearchGroup), &'static str>,
    pub transition: Transition,
    pub transition_at: f64,
    pub next_transition: Option<Transition>,
    pub side_index: usize,
    pub prev_route: Option<Route>,
    pub prev_page: Option<Arc<Page>>,
}
/// An endless list on the search page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ListKind {
    Tracks,
    Cards,
}
impl ListKind {
    /// Items in a row and the height of a row, in a list this wide.
    pub fn rows(self, width: f32) -> (usize, f32) {
        match self {
            Self::Tracks => (1, 60.),
            Self::Cards => {
                let (count, gap, w) = card_columns(width);
                (count, w + 59. + gap)
            }
        }
    }
}
/// Number of cards in a row of this width, the gap and the width of a card.
pub fn card_columns(width: f32) -> (usize, f32, f32) {
    let count = (width / 166.).floor().clamp(3., 10.) as usize;
    let gap = 18.;
    (count, gap, (width + gap) / count as f32 - gap)
}
/// A scroll position that stays at the same item when the width changes, and
/// with it the number of cards in a row.
#[derive(Clone, Copy, Debug, Default)]
pub struct Place {
    pub y: f32,
    /// The list, and where it starts in the content.
    list: Option<(ListKind, f32)>,
    width: f32,
    /// The item at the top, and how much of its row is scrolled away. There is
    /// none while the page is above the list.
    pub item: Option<usize>,
    part: f32,
}
impl Place {
    /// Takes over a position the reader scrolled to. The item stays the same
    /// if the position did, so going through several widths adds up to nothing.
    pub fn scrolled(&mut self, y: f32) {
        if (y - self.y).abs() <= 0.5 {
            return;
        }
        self.y = y;
        self.item = None;
        if let Some((kind, top)) = self.list.filter(|(_, top)| y > *top) {
            let (count, height) = kind.rows(self.width);
            let row = ((y - top) / height).round();
            self.item = Some(row as usize * count);
            self.part = (y - top) / height - row;
        }
    }
    /// Notes the layout of this frame. Returns `true` if the position moved.
    pub fn laid_out(&mut self, list: Option<(ListKind, f32)>, width: f32) -> bool {
        let same = self.width == width
            && match (self.list, list) {
                (Some((a, x)), Some((b, y))) => a == b && (x - y).abs() <= 1.,
                (a, b) => a == b,
            };
        if same {
            return false;
        }
        let old = self.y;
        let first = self.list.is_none();
        (self.list, self.width) = (list, width);
        if first {
            self.y = f32::NEG_INFINITY;
            self.scrolled(old);
        } else if let (Some(item), Some((kind, top))) = (self.item, list) {
            let (count, height) = kind.rows(width);
            self.y = (top + ((item / count) as f32 + self.part) * height).max(0.);
        }
        (self.y - old).abs() > 0.5
    }
    pub fn resized(&mut self, width: f32) -> bool {
        self.laid_out(self.list, width)
    }
}
pub enum SleepTimer {
    Minutes {
        until: std::time::Instant,
        minutes: u64,
    },
    EndOfTrack {
        uri: String,
    },
}

pub fn friendly(e: &str) -> &'static str {
    if e.contains("http status 429") {
        tr("YouTube asks for a break. Wait a minute and try again.")
    } else if e.contains("confirm your age") {
        tr("This song is age-restricted, so YouTube only plays it to signed-in listeners.")
    } else if e.contains("unplayable") || e.contains("http status 403") {
        tr("YouTube doesn’t play this song here. It may be blocked in your country or taken down.")
    } else if e.contains("no lyrics") {
        tr("No lyrics found for this song.")
    } else if e.contains("output") {
        tr("Check your audio output device and try again.")
    } else if e.contains("local file") {
        tr("File unavailable. Rescan your music folders.")
    } else {
        tr("Couldn’t load this item. Check your connection and try again.")
    }
}
/// Order of the places in the library column. Pages slide in from the side they are on.
pub fn sidebar_index(route: &Route) -> Option<usize> {
    match route {
        Route::Search(_) => Some(0),
        Route::Home(_) => Some(1),
        Route::Item(u, _) if u == LIKED => Some(4),
        Route::New => Some(2),
        Route::Recents(_) | Route::Replay(_) | Route::Party(_) => Some(3),
        Route::Downloads => Some(5),
        Route::Files => Some(6),
        Route::Library(_) => Some(7),
        _ => None,
    }
}
/// Name of a list or track, with the built-in one translated.
pub fn item_title<'a>(uri: &str, title: &'a str) -> &'a str {
    if uri == COLLECTION_TRACKS_URI {
        tr("Liked Songs")
    } else {
        title
    }
}
pub fn as_card(t: &Track) -> Card {
    Card {
        uri: t.uri.clone(),
        kind: EntityKind::Track,
        title: t.title.clone(),
        subtitle: t.artist_names.clone(),
        art: t.art.clone(),
        color: t.color,
        round: false,
        track: Some(t.clone()),
    }
}
pub fn recent_item_from_card(c: &Card) -> RecentItem {
    RecentItem {
        uri: c.uri.clone(),
        kind: c.kind,
        title: c.title.clone(),
        subtitle: c.subtitle.clone(),
        art: c.art.clone(),
        color: c.color,
        added_at: String::new(),
    }
}
pub fn recent_item_from_track(t: &Track) -> RecentItem {
    RecentItem {
        uri: t.uri.clone(),
        kind: EntityKind::Track,
        title: t.title.clone(),
        subtitle: t.artist_names.clone(),
        art: t.art.clone(),
        color: t.color,
        added_at: String::new(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_place_stays_at_its_item_through_widths() {
        let list = Some((ListKind::Cards, 57.));
        let mut p = Place::default();
        p.scrolled(4000.);
        p.laid_out(list, 1076.);
        let (y, item) = (p.y, p.item.unwrap());
        assert!(y == 4000. && item > 0 && item % 6 == 0);
        // A drawer slides open and shut: every width on the way is drawn.
        for w in (500..=1076).rev().chain(500..=1076) {
            p.resized(w as f32);
            p.scrolled(p.y);
            p.laid_out(list, w as f32);
            let (count, height) = ListKind::Cards.rows(w as f32);
            let top = 57. + (item / count) as f32 * height;
            assert!((p.y - top).abs() <= height * 0.51, "width {w}");
            assert_eq!(p.item, Some(item));
        }
        assert!((p.y - y).abs() < 0.5);

        // Songs keep their row when the shelves above them grow.
        let mut p = Place::default();
        p.scrolled(3000.);
        p.laid_out(Some((ListKind::Tracks, 2000.)), 1076.);
        assert!(p.laid_out(Some((ListKind::Tracks, 2150.)), 900.));
        assert!((p.y - 3150.).abs() < 0.5);
    }

    #[test]
    fn mute_preserves_quiet_volume_across_restart() {
        let mut prefs: Extras = serde_json::from_str("{}").unwrap();
        assert_eq!(prefs.toggle_mute(0.0), 0.3);
        assert_eq!(prefs.toggle_mute(0.02), 0.0);
        let mut restored: Extras =
            serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert_eq!(restored.toggle_mute(0.0), 0.02);
    }
    #[test]
    fn equalizer_prefs_roundtrip_and_defaults() {
        let mut prefs = Extras::default();
        assert!(!prefs.eq_enabled);
        assert_eq!(prefs.eq_gains, [0.0; EQ_BANDS]);
        assert_eq!(prefs.eq_preset, 0);
        prefs.eq_enabled = true;
        prefs.eq_gains = EQ_PRESETS[2].1;
        prefs.eq_preset = 2;
        let restored: Extras =
            serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert!(restored.eq_enabled);
        assert_eq!(restored.eq_gains, prefs.eq_gains);
        assert_eq!(restored.eq_preset, 2);
        let legacy: Extras = serde_json::from_str("{\"history\":[]}").unwrap();
        assert!(!legacy.eq_enabled);
        assert_eq!(legacy.eq_gains, [0.0; EQ_BANDS]);
        assert_eq!(legacy.eq_preset, 0);
        for (name, gains) in EQ_PRESETS {
            assert!(
                gains.iter().all(|g| g.abs() <= EQ_MAX_DB),
                "preset {name} out of range"
            );
        }
    }
    #[test]
    fn links() {
        for (path, at) in [("u/budi", Route::Profile("budi".into())), ("track/abc", Route::item("wavly:track:abc"))] {
            assert_eq!(Route::link(&format!("https://wavly.kyverse.my.id/{path}")), Some(at.clone()));
            assert_eq!(Route::link(&format!("https://wavly-web.vercel.app/{path}")), Some(at), "the address before");
        }
        assert_eq!(Route::link(" https://wavly-web.vercel.app/invite/abc123 "), Some(Route::Party("https://wavly-web.vercel.app/invite/abc123".into())));
        let link = |s: &str| Route::link(s).map(|r| r.uri().to_owned());
        assert_eq!(link("https://music.youtube.com/watch?v=lYBUbBu4W08&si=x").unwrap(), "wavly:track:lYBUbBu4W08");
        assert_eq!(link("https://youtu.be/lYBUbBu4W08?t=3").unwrap(), "wavly:track:lYBUbBu4W08");
        assert_eq!(link("https://www.youtube.com/playlist?list=PL12_a-b").unwrap(), "wavly:playlist:VLPL12_a-b");
        assert_eq!(link("https://music.youtube.com/channel/UC123").unwrap(), "wavly:artist:UC123");
        assert_eq!(link("wavly:playlist:my.pl-1").unwrap(), "wavly:playlist:my.pl-1");
        assert_eq!(link("wavly:genre:ggMPOg1uX%3D").unwrap(), "wavly:genre:ggMPOg1uX%3D");
        for bad in ["other:track:abc", "https://evil.example/watch?v=abc", "wavly:track:", "wavly:track:a/b", "https://music.youtube.com/watch?x=1", "hello"] {
            assert_eq!(link(bad), None, "{bad}");
        }
    }
    #[test]
    fn frame_rate_limit_defaults_to_adaptive() {
        let extras: Extras = serde_json::from_str("{}").unwrap();
        assert_eq!(extras.fps_limit, FpsLimit::Adaptive);
        assert_eq!(extras.close_behavior, CloseBehavior::MinimizeToTray);
        assert_eq!(extras.audio_quality, AudioQuality::High);
        assert_eq!(extras.artwork, ArtworkQuality::Default);
        assert_eq!(extras.language, None);
        assert!(!extras.custom_css);
        assert_eq!(
            FpsLimit::Fps60.interval(),
            Some(std::time::Duration::from_micros(16_666))
        );
        assert_eq!(
            FpsLimit::Fps90.interval(),
            Some(std::time::Duration::from_micros(11_111))
        );
        assert_eq!(FpsLimit::Adaptive.interval(), None);
    }
    #[test]
    fn history() {
        let mut x = Extras::default();
        for n in 0..15 {
            x.remember(&n.to_string())
        }
        x.remember("12");
        assert_eq!(x.history.len(), 10);
        assert_eq!(x.history[0], "12");
    }
}
