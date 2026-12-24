//! Network and blocking work live outside the render loop. Each signed-in
//! session owns a separate channel, so a late reply cannot reach a new account.
use super::*;

pub enum DownloadOutcome {
    Done(Box<OfflinePlaylist>),
    Cancelled,
    Failed(String),
}

pub enum Event {
    Outputs(Vec<(String, String)>),
    Page(Route, u64, Result<Arc<Page>, &'static str>),
    /// Lyrics once more, now with their translation.
    Translated(Route, lyrics::Lyrics),
    /// `Err(true)` if the server does not have the picture.
    Art(String, Result<(u32, u32, Vec<u8>, u32, Vec<u8>), bool>),
    SearchMore(Route, SearchGroup, String, Result<SearchData, &'static str>),
    Changed(Result<Option<String>, &'static str>),
    Import(u64, importer::News),
    Account(accounts::News),
    Party(together::News),
    /// The older Wavly was uninstalled, or could not be.
    OlderGone(Result<(), String>),
    /// Where the clip for a cover is, if there is one.
    Clip(String, Option<String>),
    /// The cover for a card, and its colors.
    CardArt(String, Option<share::Picture>),
    /// A card was saved or copied, or could not be.
    Card(Result<&'static str, &'static str>),
    /// What the search field offers for a text.
    Offers(String, Suggestions),
    Picked(Option<String>),
    Scanned(bool),
    Cache(Option<u64>),
    Radio(String, String, u64, Result<Vec<Track>, &'static str>),
    DownloadProgress(String, String, usize, usize),
    DownloadDone(String, DownloadOutcome),
    /// A single song is kept, or could not be.
    Kept(Box<Track>, bool),
}
#[derive(Clone)]
pub struct Jobs {
    pub api: ApiClient,
    pub tx: mpsc::Sender<Event>,
    pub limit: Arc<tokio::sync::Semaphore>,
    pub translate: Arc<AtomicBool>,
    pub lyrics: Arc<std::sync::Mutex<lyric_sources::Choice>>,
}
impl Jobs {
    pub fn send(&self, event: Event) {
        let _ = self.tx.send(event);
    }
    pub fn load(&self, r: Route, id: u64) {
        let j = self.clone();
        tokio::spawn(async move {
            let data = tokio::time::timeout(Duration::from_secs(40), j.fetch(&r))
                .await
                .map_err(|_| tr("Request timed out. Try again."))
                .and_then(|x| x.map(Arc::new).map_err(|e| friendly(&e.to_string())));
            let words = match data.as_deref() {
                Ok(Page::Lyrics(l)) if j.translate.load(Ordering::Relaxed) => Some(l.clone()),
                _ => None,
            };
            j.send(Event::Page(r.clone(), id, data));
            if let Some(done) = match words { Some(l) => lyrics::translate(&j.api, &l).await, None => None } {
                j.send(Event::Translated(r, done))
            }
        });
    }
    pub fn offers(&self, q: String) {
        let j = self.clone();
        tokio::spawn(async move {
            // Without an answer there is nothing to offer, and Enter searches all the same.
            if let Ok(offers) = load_suggestions(&j.api, &q).await {
                j.send(Event::Offers(q, offers))
            }
        });
    }
    pub fn search_more(&self, r: Route, query: String, group: SearchGroup, token: String) {
        let j = self.clone();
        tokio::spawn(async move {
            let data = tokio::time::timeout(Duration::from_secs(40), load_search_page(&j.api, &query, group, &token))
                .await
                .map_err(|_| tr("Request timed out. Try again."))
                .and_then(|x| x.map_err(|e| friendly(&e.to_string())));
            j.send(Event::SearchMore(r, group, token, data));
        });
    }
    pub(crate) async fn fetch(&self, r: &Route) -> Result<Page, CoreError> {
        match self.fetch_online(r).await {
            Ok(page) => Ok(page),
            Err(e) => {
                let offline = OfflineManifest::load_default();
                match r {
                    Route::Item(u, _) => offline
                        .get(u)
                        .map(|p| Page::List(p.to_page()))
                        .ok_or(e),
                    _ => Err(e),
                }
            }
        }
    }

    async fn fetch_online(&self, r: &Route) -> Result<Page, CoreError> {
        let api = &self.api;
        Ok(match r {
            Route::Home(f) => Page::Home(load_home(api, f).await?),
            Route::New => Page::Home(load_explore(api).await?),
            Route::Search(q) if q.is_empty() => Page::Browse(load_browse(api).await?),
            Route::Search(q) => Page::Search(load_search(api, q).await?),
            Route::Library(_) => Page::Library(api.library.overview()),
            Route::Item(u, _) => match u.split(':').nth(1) {
                Some("album") => Page::Album(load_album(api, u).await?),
                Some("artist") => Page::Artist(load_artist(api, u).await?),
                Some("track") => Page::Track(load_track(api, u).await?),
                Some("genre") => Page::Home(load_genre(api, u).await?),
                _ => Page::List(load_playlist(api, u).await?),
            },
            Route::Recents(_) => Page::Recent(api.library.history()),
            Route::Downloads | Route::Settings | Route::Party(_) => return Err(CoreError::Status { status: 404, body: "not a page to load".into() }),
            Route::Replay(period) => Page::Replay(api.library.replay.summary(*period, local_ms())),
            Route::Profile(name) => Page::Profile(Box::new(api.account.view(name).await.map_err(|e| match e {
                wavly_core::account::Trouble::BadName => CoreError::Status { status: 404, body: "no such person".into() },
                e => CoreError::Status { status: 401, body: accounts::say(e).into() },
            })?)),
            Route::Files => Page::Files(tokio::task::spawn_blocking(local_files::all_tracks).await.unwrap_or_default()),
            Route::Lyrics(u) => {
                let want = self.lyrics.lock().unwrap_or_else(|e| e.into_inner()).of(u);
                Page::Lyrics(lyrics::load_lyrics(api, u, &want).await?)
            }
        })
    }
    pub fn image(&self, url: String) {
        fn local_cover_bytes(url: &str) -> Option<Vec<u8>> {
            use std::path::Component;
            let raw = url.strip_prefix("wavly-cover:")?;
            let path = PathBuf::from(raw);
            let covers = wavly_core::user_data::data_dir().join("covers");
            if !path.is_absolute()
                || !path.starts_with(&covers)
                || path.components().any(|c| c == Component::ParentDir)
            {
                return None;
            }
            let meta = std::fs::symlink_metadata(&path).ok()?;
            if !meta.file_type().is_file() || meta.len() > 8 * 1024 * 1024 {
                return None;
            }
            std::fs::read(&path).ok()
        }
        let j = self.clone();
        tokio::spawn(async move {
            let Ok(_slot) = j.limit.acquire().await else { return };
            let kept = url.strip_prefix("data:").and_then(|d| base64::Engine::decode(&base64::prelude::BASE64_STANDARD, d.split_once(";base64,")?.1).ok());
            let (data, gone) = if let Some(bytes) = kept.or_else(|| local_cover_bytes(&url)) {
                (Some(bytes), false)
            } else {
                let data = tokio::time::timeout(
                    Duration::from_secs(14),
                    j.api.get_public_bytes(&url),
                )
                .await;
                let gone = matches!(&data, Ok(Err(CoreError::Status { status: 404, .. })));
                let data = data.ok().and_then(Result::ok);
                (data, gone)
            };
            let img = tokio::task::spawn_blocking(move || {
                let data = data?;
                let img = image::load_from_memory(&data).ok()?;
                drop(data);
                let avg = img.thumbnail_exact(1, 1).to_rgb8().get_pixel(0, 0).0;
                let mut backdrop = img.thumbnail_exact(80, 80).blur(3.2).to_rgba8().into_raw();
                // Lift dark covers and preserve the original hue under the contrast scrim.
                for px in backdrop.chunks_exact_mut(4) {
                    let l = (px[0] as f32 + px[1] as f32 + px[2] as f32) / 3.;
                    for c in &mut px[..3] {
                        *c = (l * 1.12 + (*c as f32 - l) * 1.62).clamp(0., 255.) as u8
                    }
                }
                // The big player at a scale of 2. Larger originals only cost memory.
                let img = if img.width().max(img.height()) > 1280 {
                    img.resize(1280, 1280, image::imageops::FilterType::Lanczos3)
                } else {
                    img
                };
                Some((
                    img.width(),
                    img.height(),
                    img.into_rgba8().into_raw(),
                    u32::from_be_bytes([0, avg[0], avg[1], avg[2]]),
                    backdrop,
                ))
            })
            .await
            .ok()
            .flatten();
            j.send(Event::Art(url, img.ok_or(gone)));
        });
    }
    pub fn outputs(&self) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || j.send(Event::Outputs(Player::outputs())));
    }
    pub fn scan(&self, dirs: Vec<String>) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || {
            let paths: Vec<_> = dirs.into_iter().map(PathBuf::from).collect();
            j.send(Event::Scanned(
                local_files::scan_and_register(&paths).is_ok(),
            ));
        });
    }
    pub fn pick_folder(&self) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || j.send(Event::Picked(native::pick_folder())));
    }
    pub fn cache(&self, clear: bool) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || {
            let cache = AudioCache::default_dir();
            let res = (|| -> std::io::Result<u64> {
                let mut bytes = 0;
                if cache.dir().is_dir() {
                    for entry in std::fs::read_dir(cache.dir())? {
                        let entry = entry?;
                        let p = entry.path();
                        if !entry.file_type()?.is_file()
                            || p.extension().and_then(|x| x.to_str()) != Some("m4a")
                            || !p.with_extension("fmt").is_file()
                        {
                            continue;
                        }
                        if clear {
                            std::fs::remove_file(&p)?;
                            std::fs::remove_file(p.with_extension("fmt"))?
                        } else {
                            bytes += entry.metadata()?.len()
                        }
                    }
                }
                Ok(bytes)
            })();
            j.send(Event::Cache(res.ok()))
        });
    }
    pub fn radio(&self, label: String, context: String, seed: String, request: u64) {
        let j = self.clone();
        tokio::spawn(async move {
            let mut seed = seed;
            if seed.is_empty() && context.starts_with("wavly:artist:") {
                if let Ok(artist) = load_artist(&j.api, &context).await {
                    seed = artist.top_tracks.first().map(|t| t.uri.clone()).unwrap_or_default();
                }
            }
            if seed.is_empty() {
                seed = context.clone();
            }
            let result = load_autoplay(&j.api, &seed)
                .await
                .map_err(|_| tr("Couldn't start radio. Try again."));
            j.send(Event::Radio(label, context, request, result));
        });
    }
    pub fn keep(&self, track: Track) {
        let j = self.clone();
        tokio::spawn(async move {
            let ok = download_track(&j.api, &AudioCache::default_dir(), &track.uri).await.is_ok();
            j.send(Event::Kept(Box::new(track), ok))
        });
    }
    pub fn download_playlist(
        &self,
        uri: String,
        snapshot: Option<OfflinePlaylist>,
        cancel: Arc<AtomicBool>,
    ) {
        let j = self.clone();
        tokio::spawn(async move {
            let cache = AudioCache::default_dir();
            let result = download_playlist_job(&j, &uri, snapshot, &cache, &cancel).await;
            if matches!(result, DownloadOutcome::Cancelled | DownloadOutcome::Failed(_)) {
                let manifest = OfflineManifest::load_default();
                manifest.cleanup_orphans(&cache);
            }
            j.send(Event::DownloadDone(uri, result));
        });
    }
}

async fn wait_or_cancel<F: std::future::Future>(
    fut: F,
    cancel: &AtomicBool,
) -> Option<F::Output> {
    tokio::pin!(fut);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        tokio::select! {
            out = &mut fut => return Some(out),
            _ = tokio::time::sleep(Duration::from_millis(120)) => {}
        }
    }
}

async fn download_playlist_job(
    j: &Jobs,
    uri: &str,
    snapshot: Option<OfflinePlaylist>,
    cache: &AudioCache,
    cancel: &AtomicBool,
) -> DownloadOutcome {
    let playlist = match snapshot {
        Some(p) => p,
        None => {
            let loaded = wait_or_cancel(load_playlist(&j.api, uri), cancel).await;
            match loaded {
                None => return DownloadOutcome::Cancelled,
                Some(Ok(page)) => OfflinePlaylist::from(&page),
                Some(Err(e)) => return DownloadOutcome::Failed(download_error(&e)),
            }
        }
    };
    if cancel.load(Ordering::Relaxed) {
        return DownloadOutcome::Cancelled;
    }
    let uris = playlist.download_uris();
    if uris.is_empty() {
        return DownloadOutcome::Failed(tr("No playable tracks in this playlist.").into());
    }
    let total = uris.len();
    j.send(Event::DownloadProgress(
        playlist.uri.clone(),
        playlist.title.clone(),
        0,
        total,
    ));
    for (idx, track_uri) in uris.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return DownloadOutcome::Cancelled;
        }
        if !cache.is_pinned(track_uri) {
            let result = wait_or_cancel(download_track(&j.api, cache, track_uri), cancel).await;
            match result {
                None => return DownloadOutcome::Cancelled,
                Some(Err(e)) => {
                    if cancel.load(Ordering::Relaxed) {
                        return DownloadOutcome::Cancelled;
                    }
                    return DownloadOutcome::Failed(download_error(&e));
                }
                Some(Ok(())) => {}
            }
        }
        j.send(Event::DownloadProgress(
            playlist.uri.clone(),
            playlist.title.clone(),
            idx + 1,
            total,
        ));
    }
    if cancel.load(Ordering::Relaxed) {
        return DownloadOutcome::Cancelled;
    }
    DownloadOutcome::Done(Box::new(playlist))
}

async fn download_track(api: &ApiClient, cache: &AudioCache, uri: &str) -> Result<(), CoreError> {
    let (format, data) = match cache.get(uri) {
        Some(here) => here,
        None => stream::load(api, uri).await?,
    };
    let (cache, uri) = (cache.clone(), uri.to_owned());
    tokio::task::spawn_blocking(move || cache.put_pinned(&uri, format, &data)).await.unwrap_or(Ok(()))
}

fn download_error(e: &CoreError) -> String {
    let s = e.to_string();
    if s.contains("http status 429") || s.contains("rate-limited") {
        tr("YouTube asks for a break. Wait a minute and try again.").into()
    } else if s.contains("http status 403") || s.contains("unplayable") {
        tr("Some tracks can’t be downloaded.").into()
    } else {
        tr("Couldn't download this playlist. Check your connection and try again.").into()
    }
}
