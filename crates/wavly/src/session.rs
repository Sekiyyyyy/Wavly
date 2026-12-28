use super::*;
fn extras_path() -> PathBuf {
    user_data::data_dir().join("interface.json")
}

fn history_label(item: &RecentItem) -> Option<(String, String)> {
    (item.kind == EntityKind::Track).then(|| {
        (
            item.title.trim().to_lowercase(),
            item.subtitle.trim().to_lowercase(),
        )
    })
}

pub use user_data::{iso, now_ms};

/// Presses that seek, one soon after the other.
#[derive(Clone, Default)]
struct SeekRun {
    song: String,
    to: u64,
    /// Time of the last press, and of the last request.
    at: f64,
    sent: f64,
    /// The target still has to be sent.
    waits: bool,
}
/// Stops a second before the end, so a key that is held down does not run into the next song.
fn seek_target(from: u64, by: i64, duration: u64) -> u64 {
    from.saturating_add_signed(by).min(duration.saturating_sub(1000))
}
impl Desk {
    pub fn playlist_sort_for(&self, uri: &str, liked: bool) -> PlaylistSortSetting {
        self.extra
            .playlist_sort
            .get(uri)
            .copied()
            .unwrap_or_else(|| {
                if liked {
                    PlaylistSortSetting::new(PlaylistSort::Added)
                } else {
                    PlaylistSortSetting::default()
                }
            })
    }
    pub fn playlist_order(&self, l: &PlaylistPage) -> Vec<usize> {
        let liked = l.uri == LIKED;
        playlist_sort_order(&l.tracks, self.playlist_sort_for(&l.uri, liked))
    }
    pub fn playlist_tracks_ordered(&self, l: &PlaylistPage) -> Vec<Track> {
        let order = self.playlist_order(l);
        if order.iter().enumerate().all(|(i, &j)| i == j) {
            l.tracks.clone()
        } else {
            order
                .into_iter()
                .filter_map(|i| l.tracks.get(i).cloned())
                .collect()
        }
    }
    pub fn new(api: ApiClient) -> Self {
        let prefs = user_data::load_preferences();
        let mut extra: Extras = match std::fs::read(extras_path()) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(extra) => extra,
                Err(_) => {
                    let _ = std::fs::write(extras_path().with_extension("json.bak"), &bytes);
                    Extras {
                        lyric_size: 1,
                        ..Default::default()
                    }
                }
            },
            Err(_) => Extras {
                lyric_size: 1,
                ..Default::default()
            },
        };
        let language_first = extra.language.is_none();
        if language_first {
            extra.language = Some(crate::i18n::Language::detect());
        }
        crate::i18n::set(extra.language.unwrap_or_default());
        extra.validate_eq();
        stream::set_audio_quality(extra.audio_quality);
        let (tx, rx) = mpsc::channel();
        let jobs = Jobs {
            api: api.clone(),
            tx,
            limit: Arc::new(tokio::sync::Semaphore::new(6)),
            translate: Arc::new(AtomicBool::new(!extra.no_translation)),
            lyrics: Arc::new(std::sync::Mutex::new(lyric_sources::Choice { want: lyric_sources::want(&extra), ..Default::default() })),
        };
        let cache = AudioCache::new(
            AudioCache::default_dir().dir(),
            prefs.audio_cache_limit_mb.clamp(64, 16384) * 1024 * 1024,
        );
        let mut downloads = OfflineManifest::load_default();
        if downloads.prune_missing(&cache) {
            let _ = downloads.save_default();
        }
        downloads.cleanup_orphans(&cache);
        let player = Player::spawn_with(api, cache);
        let audio = player.snapshot();
        player.set_volume(prefs.volume);
        player.equalizer().configure(extra.eq_config());
        player.send(PlayerCommand::SetOutput(extra.output.clone()));
        player.set_auto_advance(prefs.auto_advance);
        player.set_blocked_artists(extra.blocked_artists.clone());
        player.set_shuffle(prefs.shuffle);
        player.set_repeat(match prefs.repeat.as_str() {
            "track" => RepeatMode::Track,
            "context" => RepeatMode::Context,
            _ => RepeatMode::Off,
        });
        let mut d = Self {
            #[cfg(windows)]
            startup: None,
            #[cfg(windows)]
            setup_child: None,
            media: None,
            jobs,
            rx,
            player,
            audio,
            prefs,
            extra,
            downloads,
            download: None,
            presence: None,
            route: Route::home(),
            pages: Pages::new(),
            loading: HashMap::new(),
            errors: HashMap::new(),
            serial: 0,
            likes: HashSet::new(),
            pending: None,
            art: Art::default(),
            updater: Default::default(),
            news: updater::News::startup(),
            v: View::default(),
            look: Look::default(),
        };
        d.set_overlap();
        if language_first {
            d.save();
        }
        if d.extra.discord && !cfg!(test) {
            d.presence = discord::spawn()
        }
        for r in [
            Route::home(),
            Route::library(),
            Route::item(LIKED),
        ] {
            d.reload(r)
        }
        if !d.prefs.last_track_uri.is_empty() {
            let r = if local_files::is_local_uri(&d.prefs.last_track_uri) {
                Some(Route::Files)
            } else {
                Route::link(&d.prefs.last_context_uri)
                    .or_else(|| Route::link(&d.prefs.last_track_uri))
            };
            if let Some(r) = r {
                d.ensure(&r);
                d.v.restore = Some(r)
            }
        }
        d.v.transition = Transition::Reveal;
        d.v.transition_at = -1.;
        d.v.entered = -1.;
        d
    }
    pub fn history_items(&self) -> &[RecentItem] {
        &self.extra.local_recent
    }
    pub fn remember_history(&mut self, item: RecentItem) {
        if item.uri.is_empty() || local_files::is_local_uri(&item.uri) {
            return;
        }
        let label = history_label(&item);
        self.extra
            .local_recent
            .retain(|x| x.uri != item.uri && label.as_ref().is_none_or(|l| history_label(x).as_ref() != Some(l)));
        self.extra.local_recent.insert(0, item);
        self.extra.local_recent.truncate(80);
        self.save();
    }
    pub fn remove_history_item(&mut self, uri: &str) {
        self.extra.local_recent.retain(|x| x.uri != uri);
        self.save();
    }
    pub fn clear_history(&mut self) {
        self.extra.local_recent.clear();
        self.extra.history.clear();
        self.save();
    }
    pub fn save(&mut self) {
        // Headless playback tests use a muted player and a temporary queue.
        if cfg!(test) {
            return;
        }
        let a = self.player.snapshot();
        let p = &mut self.prefs;
        // What a party plays, and how, is not how the listener left it.
        let party = self.player.party().active() || a.context_uri == wavly_player::PARTY;
        if self.v.snapshot_ready && !party {
            p.volume = a.volume;
            p.shuffle = a.shuffle;
            p.auto_advance = a.auto_advance;
            p.repeat = format!("{:?}", a.repeat).to_lowercase();
        }
        if let Some(t) = a.now_playing.as_ref().filter(|_| !party) {
            p.last_track_uri = t.uri.clone();
            p.last_context_uri = a.context_uri.clone();
            p.last_context_label = a.context_label.clone();
            p.last_position_ms = if a.position_ms >= a.duration_ms {
                0
            } else {
                a.position_ms
            };
        }
        user_data::save_preferences(p);
        if let Ok(bytes) = serde_json::to_vec(&self.extra) {
            let path = extras_path();
            let tmp = path.with_extension("tmp");
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(tmp, path);
            }
        }
    }
    pub fn reload(&mut self, r: Route) {
        if matches!(r, Route::Downloads | Route::Party(_)) {
            return;
        }
        if r == Route::Settings {
            self.jobs.cache(false);
            if self.extra.output.is_some() && self.v.outputs.is_none() {
                self.jobs.outputs();
            }
            return;
        }
        self.serial += 1;
        self.errors.remove(&r);
        self.loading.insert(r.clone(), self.serial);
        self.jobs.load(r, self.serial)
    }
    pub fn ensure(&mut self, r: &Route) {
        let door = *r == Route::Profile(String::new()) && self.jobs.api.account.session().is_none();
        if !matches!(r, Route::Settings | Route::Downloads | Route::Party(_)) && !door
            && !self.pages.contains_key(r)
            && !self.loading.contains_key(r)
            && !self.errors.contains_key(r)
        {
            self.reload(r.clone())
        }
    }
    pub fn go(&mut self, r: Route) {
        if r != self.route {
            self.v.past.push(self.route.clone());
            self.v.forward.clear();
            self.switch(r)
        } else {
            self.v.expanded = false
        }
    }
    pub fn switch(&mut self, r: Route) {
        self.v.menu = None;
        self.v.search_history_open = false;
        self.v.editing = false;
        self.v.expanded = false;
        // The field may be gone from the next page, and only it could clear this.
        self.v.searching = false;
        self.v.search_at = None;
        self.v.query = if let Route::Search(q) = &r {
            q.clone()
        } else {
            String::new()
        };
        let old_route = self.route.clone();
        let old_page = self.pages.get(&old_route).cloned();
        let keep_home_nav = matches!(r, Route::Home(_)) && matches!(old_route, Route::Home(_));
        if self.v.edit_when_ready.as_deref() != Some(r.uri()) {
            self.v.edit_when_ready = None;
        }
        let leave_home = matches!(old_route, Route::Home(_)) && !matches!(r, Route::Home(_));
        let transition = self
            .v
            .next_transition
            .take()
            .unwrap_or(Transition::Reveal);
        self.v.transition = transition;
        self.v.transition_at = -1.;
        self.v.loading_since = None;
        self.v.loading_out_from = 0.;
        self.v.page_in_at = 0.;
        self.v.hero_current = None;
        self.v.rendering_old = false;
        if !keep_home_nav
            && matches!(
                transition,
                Transition::Slide(_) | Transition::Morph
            )
        {
            self.v.prev_route = Some(old_route.clone());
            self.v.prev_page = old_page;
        } else {
            self.v.prev_route = None;
            self.v.prev_page = None;
        }
        if !matches!(transition, Transition::Morph) {
            self.v.cover_morph = None;
            self.v.morph_back = None;
        }
        if matches!(transition, Transition::Reveal) {
            self.v.entered = -1.;
        }
        if let Some(index) = sidebar_index(&r) {
            self.v.side_index = index;
        }
        if r == Route::Settings {
            self.jobs.cache(false)
        }
        self.ensure(&r);
        self.route = r;
        if matches!(self.route, Route::Recents(_) | Route::Replay(_))
            && self.pages.contains_key(&self.route)
            && !self.loading.contains_key(&self.route)
            && !self.errors.contains_key(&self.route)
        {
            let recents = self.route.clone();
            self.reload(recents);
        }
        // Refresh Home in the background while the user is on another page,
        // so returning to it never swaps the visible feed in place.
        if leave_home
            && self.pages.contains_key(&old_route)
            && !self.loading.contains_key(&old_route)
            && !self.errors.contains_key(&old_route)
        {
            self.reload(old_route);
        }
    }
    /// Switching from the sidebar moves the page vertically in the direction
    /// of the sidebar item (`1.0` from below, `-1.0` from above).
    pub fn navigate_side(&mut self, r: Route, index: usize) {
        if r == self.route {
            self.v.next_transition = None;
            self.go(r);
            return;
        }
        let same_home = matches!((&self.route, &r), (Route::Home(_), Route::Home(_)));
        let old = self.v.side_index;
        let dir = if index > old {
            1.
        } else if index < old {
            -1.
        } else {
            1.
        };
        self.v.side_index = index;
        self.v.next_transition = Some(if same_home {
            Transition::None
        } else {
            Transition::Slide(dir)
        });
        self.go(r);
    }
    fn reverse_morph_for(&self, target: &Route, old: &Route) -> Option<CoverMorph> {
        let b = self
            .v
            .morph_back
            .as_ref()
            .filter(|b| b.dest == *old && b.origin == *target)?
            .clone();
        let from = self
            .v
            .hero_current
            .as_ref()
            .filter(|(r, _)| *r == *old)
            .map(|(_, r)| *r)
            .or(b.hero)?;
        Some(CoverMorph {
            art: b.art,
            round: [b.round[1], b.round[0]],
            fallback: b.fallback,
            from,
            to: b.card,
            dest_route: target.clone(),
            at: -1.,
            reverse: true,
        })
    }
    fn forward_morph_for(&self, target: &Route, old: &Route) -> Option<CoverMorph> {
        let b = self
            .v
            .morph_back
            .as_ref()
            .filter(|b| b.origin == *old && b.dest == *target)?
            .clone();
        Some(CoverMorph {
            art: b.art,
            round: b.round,
            fallback: b.fallback,
            from: b.card,
            to: Rect::default(),
            dest_route: target.clone(),
            at: -1.,
            reverse: false,
        })
    }
    pub fn history_back(&mut self) {
        let Some(r) = self.v.past.pop() else {
            return;
        };
        self.v.forward.push(self.route.clone());
        let old = self.v.side_index;
        let target = sidebar_index(&r);
        if let Some(index) = target {
            self.v.side_index = index;
        }
        let dir = match target {
            Some(index) if index < old => -1.,
            Some(index) if index > old => 1.,
            _ => -1.,
        };
        let same_home = matches!((&self.route, &r), (Route::Home(_), Route::Home(_)));
        let reverse = self
            .reverse_morph_for(&r, &self.route)
            .filter(|_| !same_home);
        self.v.next_transition = Some(if same_home {
            Transition::None
        } else if let Some(m) = reverse {
            self.v.cover_morph = Some(m);
            Transition::Morph
        } else {
            Transition::Slide(dir)
        });
        self.switch(r);
    }
    pub fn history_forward(&mut self) {
        let Some(r) = self.v.forward.pop() else {
            return;
        };
        self.v.past.push(self.route.clone());
        let old = self.v.side_index;
        let target = sidebar_index(&r);
        if let Some(index) = target {
            self.v.side_index = index;
        }
        let dir = match target {
            Some(index) if index < old => -1.,
            Some(index) if index > old => 1.,
            _ => 1.,
        };
        let same_home = matches!((&self.route, &r), (Route::Home(_), Route::Home(_)));
        let forward = self
            .forward_morph_for(&r, &self.route)
            .filter(|_| !same_home);
        self.v.next_transition = Some(if same_home {
            Transition::None
        } else if let Some(m) = forward {
            self.v.cover_morph = Some(m);
            Transition::Morph
        } else {
            Transition::Slide(dir)
        });
        self.switch(r);
    }
    pub fn open(&mut self, ctx: &mut Context, u: &str) {
        if let Some(r) = Route::link(u) {
            self.go(r)
        } else if u == LOCAL {
            self.go(Route::Files)
        } else {
            ctx.toast(
                Some(Icon::Info),
                tr("This link isn’t available in the catalog"),
            )
        }
    }
    /// Moves a list that starts to play to the front of Recents.
    fn touch_library(&mut self) {
        if self.audio.is_playing() && self.audio.context_uri != self.v.library_last {
            self.v.library_last = self.audio.context_uri.clone();
            self.v.library_played.insert(self.v.library_last.clone(), iso(now_ms()));
            self.mark_played()
        }
    }
    /// The library does not say when a list was played, so every load of it is told again.
    fn mark_played(&mut self) {
        let Some(page) = self.pages.get_mut(&Route::library()).filter(|_| !self.v.library_played.is_empty()) else { return };
        if let Page::Library(l) = Arc::make_mut(page) {
            for i in &mut l.items {
                let at = library::item_route(i).and_then(|r| self.v.library_played.get(r.uri()));
                if let Some(at) = at.filter(|at| **at > i.played_at) {
                    i.played_at = at.clone()
                }
            }
        }
    }
    pub fn library(&self) -> &[LibraryItem] {
        match self.pages.get(&Route::library()).map(AsRef::as_ref) {
            Some(Page::Library(l)) => &l.items,
            _ => &[],
        }
    }
    pub fn saved(&self, u: &str) -> bool {
        if let Some(value) = self.v.membership.get(u) {
            return *value;
        }
        if u.starts_with("wavly:track:") {
            self.likes.contains(u)
        } else {
            self.pages.iter().any(|(r, p)| {
                matches!(r, Route::Library(_))
                    && matches!(p.as_ref(),Page::Library(l) if l.items.iter().any(|i|i.uri==u))
            })
        }
    }
    pub fn artist_blocked(&self, uri: &str) -> bool {
        self.extra.blocked_artists.iter().any(|u| u == uri)
    }
    pub fn track_blocked(&self, track: &Track) -> bool {
        track.artists.iter().any(|a| self.artist_blocked(&a.uri))
    }
    pub fn sleep_status(&self) -> Option<String> {
        match self.v.sleep.as_ref()? {
            SleepTimer::Minutes { until, .. } => {
                let secs = until
                    .saturating_duration_since(Instant::now())
                    .as_secs()
                    .max(1);
                Some(format!("{}:{:02}", secs / 60, secs % 60))
            }
            SleepTimer::EndOfTrack { .. } => Some(tr("End of track").into()),
        }
    }
    pub fn set_sleep_minutes(&mut self, ctx: &mut Context, minutes: u64) {
        let until = Instant::now() + Duration::from_secs(minutes * 60);
        self.v.sleep = Some(SleepTimer::Minutes { until, minutes });
        self.set_overlap();
        ctx.toast(
            Some(Icon::Clock),
            &tf(
                "Sleep timer set for {count} minutes",
                &[("count", &minutes.to_string())],
            ),
        );
        ctx.request_repaint();
    }
    pub fn set_sleep_end_of_track(&mut self, ctx: &mut Context) {
        let Some(uri) = self.audio.now_playing.as_ref().map(|t| t.uri.clone()) else {
            ctx.toast(Some(Icon::Info), tr("Nothing is playing."));
            return;
        };
        self.v.sleep = Some(SleepTimer::EndOfTrack { uri });
        self.set_overlap();
        ctx.toast(
            Some(Icon::Clock),
            tr("Sleep timer set for the end of this track"),
        );
        ctx.request_repaint();
    }
    /// Tells the player how songs follow each other. One that somebody wants to fall asleep to the
    /// end of has to have one.
    pub fn set_overlap(&self) {
        let ends = matches!(self.v.sleep, Some(SleepTimer::EndOfTrack { .. }));
        self.player.send(PlayerCommand::SetCrossfade(if ends { 0 } else { self.extra.crossfade as u64 * 1000 }));
        self.player.send(PlayerCommand::SetAutomix((self.extra.automix && !ends).then(|| self.extra.bars() as u32)))
    }
    pub fn clear_sleep(&mut self, ctx: Option<&mut Context>) {
        self.v.sleep = None;
        self.set_overlap();
        if let Some(c) = ctx {
            c.toast(Some(Icon::Clock), tr("Sleep timer turned off"));
            c.request_repaint();
        }
    }
    pub fn seek_active(&mut self, ms: u64) {
        self.player.seek_ms(ms)
    }
    /// Seeks `by` milliseconds from here, or from the last target while presses follow each other:
    /// the player reports its position late, and another device much later. Runs every frame, with
    /// 0 when nothing was pressed.
    pub fn seek_by(&mut self, ctx: &mut Context, by: i64) {
        let duration = self.audio.duration_ms;
        let Some(song) = self.audio.now_playing.as_ref().map(|t| &t.uri).filter(|_| duration > 0) else { return };
        let id = Id::new("seek-run");
        let mut run: SeekRun = ctx.take(id);
        if run.song != *song || ctx.time - run.at > 2. {
            if by == 0 {
                return;
            }
            run = SeekRun { song: song.clone(), to: self.audio.position_ms, at: ctx.time, sent: f64::NEG_INFINITY, waits: false }
        }
        if by != 0 {
            let played = if self.audio.is_playing() { ((ctx.time - run.at) * 1000.) as u64 } else { 0 };
            run.to = seek_target(run.to + played, by, duration);
            run.at = ctx.time;
            run.waits = true
        }
        // Whatever else was pressed may move the song too.
        let over = by == 0 && (ctx.input.pressed || !ctx.input.keys.is_empty());
        if run.waits {
            self.seek_active(run.to);
            run.sent = ctx.time;
            run.waits = false
        }
        if !over {
            ctx.set(id, run)
        }
    }
    pub fn set_volume_active(&mut self, volume: f32) {
        self.player.set_volume(volume)
    }
    pub fn toggle_shuffle_active(&mut self) {
        self.player.set_shuffle(!self.audio.shuffle)
    }
    pub fn cycle_repeat_active(&mut self) {
        self.player.set_repeat(match self.audio.repeat {
            RepeatMode::Off => RepeatMode::Context,
            RepeatMode::Context => RepeatMode::Track,
            RepeatMode::Track => RepeatMode::Off,
        })
    }
    pub fn queue_track_active(&mut self, track: &Track, next: bool) {
        if next {
            self.player.play_next(track.clone());
        } else {
            self.player.add_to_queue(track.clone());
        }
    }
    pub fn sleep_poll(&mut self, ctx: Option<&mut Context>) {
        let Some(timer) = self.v.sleep.take() else {
            return;
        };
        let mut ended = false;
        match timer {
            SleepTimer::Minutes { until, minutes } => {
                if Instant::now() >= until {
                    if self.audio.is_playing() {
                        self.player.rest();
                    }
                    ended = true;
                } else {
                    self.v.sleep = Some(SleepTimer::Minutes { until, minutes });
                }
            }
            SleepTimer::EndOfTrack { uri } => {
                let now_uri = self.audio.now_playing.as_ref().map(|t| t.uri.clone());
                if now_uri.as_deref() == Some(uri.as_str()) {
                    if self.audio.is_playing()
                        && self.audio.duration_ms > 0
                        && self.audio.position_ms + 900 >= self.audio.duration_ms
                    {
                        self.player.rest();
                        ended = true;
                    } else {
                        self.v.sleep = Some(SleepTimer::EndOfTrack { uri });
                    }
                } else if let Some(new_uri) = now_uri {
                    self.v.sleep = Some(SleepTimer::EndOfTrack { uri: new_uri });
                } else {
                    ended = true;
                }
            }
        }
        if ended {
            self.set_overlap();
            if let Some(c) = ctx {
                c.toast(Some(Icon::Moon), tr("Sleep timer ended"));
                c.request_repaint();
            }
        }
    }
    pub fn check_saved(&mut self, u: &str) {
        self.v.membership.insert(u.into(), self.jobs.api.library.contains(u));
    }
    pub fn scan(&mut self) {
        if !self.v.scanning {
            self.v.scanning = true;
            self.jobs.scan(self.prefs.local_folders.clone())
        }
    }
    pub fn add_folder(&mut self, path: String) {
        if self.v.scanning {
            self.v.rescan = true
        }
        if !self
            .prefs
            .local_folders
            .iter()
            .any(|x| x.eq_ignore_ascii_case(&path))
        {
            self.prefs.local_folders.push(path);
            self.save()
        }
        self.scan()
    }
    pub fn sync_discord(&mut self) {
        if !self.extra.discord {
            return;
        }
        let Some(p) = &self.presence else { return };
        let a = &self.audio;
        if let Some(t) = a.now_playing.as_ref().filter(|_| a.playing || a.paused) {
            let stamp = if a.paused {
                a.position_ms as i64
            } else {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as i64
                    - a.position_ms as i64
            };
            let shown = format!("{}\n{}", t.uri, t.artist_names);
            if self.v.last_presence.as_ref().is_some_and(|(u, paused, s)| {
                *u == shown && *paused == a.paused && (s - stamp).abs() < 1100
            }) {
                return;
            }
            self.v.last_presence = Some((shown, a.paused, stamp));
            let duration = if a.duration_ms > 0 {
                a.duration_ms
            } else {
                t.duration_ms
            };
            let activity =
                discord::DiscordActivity::for_track(t, a.position_ms, duration, a.paused);
            if a.paused {
                p.set_paused(activity)
            } else {
                p.set(activity)
            }
        } else if self.v.last_presence.take().is_some() {
            p.clear()
        }
    }
    pub fn sync_tray(&mut self) {
        let a = &self.audio;
        let tip = match a.now_playing.as_ref().filter(|_| a.playing || a.paused) {
            Some(t) => {
                let artists = t.artist_names.trim();
                if artists.is_empty() {
                    format!("Wavly — {}", t.title)
                } else {
                    format!("Wavly — {} — {}", t.title, artists)
                }
            }
            None => "Wavly".into(),
        };
        tray::status(&tip, a.is_playing());
    }
    pub fn start(&mut self, label: &str, uri: &str, ts: &[Track], idx: usize) {
        if ts.is_empty() {
            return;
        }
        let tracks: Vec<Track> = if self.extra.blocked_artists.is_empty() {
            ts.to_vec()
        } else {
            ts.iter()
                .filter(|t| !self.track_blocked(t))
                .cloned()
                .collect()
        };
        self.v.radio_seq = self.v.radio_seq.wrapping_add(1);
        self.v.started = true;
        self.v.pending_play = None;
        self.v.restore = None;
        if tracks.is_empty() {
            return;
        }
        let start = ts
            .get(idx)
            .and_then(|t| tracks.iter().position(|x| x.uri == t.uri))
            .unwrap_or(0);
        self.player
            .play_context(label.into(), uri.into(), tracks, start)
    }
    pub fn single(&mut self, t: &Track) {
        if self.track_blocked(t) {
            return;
        }
        self.v.radio_seq = self.v.radio_seq.wrapping_add(1);
        self.v.started = true;
        self.v.pending_play = None;
        self.v.restore = None;
        self.player.play_track(t.clone())
    }
    pub fn choose_playlist_cover(&mut self, ctx: &mut Context, uri: &str) {
        if let Some(path) = native::pick_file() {
            self.set_playlist_cover(ctx, uri, Some(&path));
        }
    }

    pub fn set_playlist_cover(&mut self, ctx: &mut Context, uri: &str, source: Option<&str>) {
        if !uri.starts_with("wavly:") {
            return;
        }
        let covers = user_data::data_dir().join("covers");
        let remove_old = |old: String, covers: &std::path::Path| {
            use std::path::Component;
            let path = PathBuf::from(old);
            if path.starts_with(covers)
                && path.components().all(|c| !matches!(c, Component::ParentDir))
            {
                let _ = std::fs::remove_file(path);
            }
        };
        if let Some(source) = source {
            use std::hash::{Hash, Hasher};
            use std::io::Cursor;
            use std::time::{SystemTime, UNIX_EPOCH};
            let bytes = match std::fs::read(source) {
                Ok(bytes) if !bytes.is_empty() && bytes.len() <= 8 * 1024 * 1024 => bytes,
                _ => {
                    ctx.toast(Some(Icon::Warning), tr("Couldn't use this image"));
                    return;
                }
            };
            let valid = image::ImageReader::new(Cursor::new(&bytes))
                .with_guessed_format()
                .ok()
                .is_some_and(|mut reader| {
                    let mut limits = image::Limits::default();
                    limits.max_image_width = Some(4096);
                    limits.max_image_height = Some(4096);
                    limits.max_alloc = Some(64 * 1024 * 1024);
                    reader.limits(limits);
                    reader.decode().is_ok()
                });
            if !valid {
                ctx.toast(Some(Icon::Warning), tr("Couldn't use this image"));
                return;
            }
            if std::fs::create_dir_all(&covers).is_err() {
                ctx.toast(Some(Icon::Warning), tr("Couldn't use this image"));
                return;
            }
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            uri.hash(&mut hasher);
            let path = covers.join(format!("{:016x}-{stamp}.img", hasher.finish()));
            if std::fs::write(&path, &bytes).is_err() {
                ctx.toast(Some(Icon::Warning), tr("Couldn't use this image"));
                return;
            }
            if let Some(old) = self.extra
                .playlist_covers
                .insert(uri.to_owned(), path.to_string_lossy().into_owned())
            {
                remove_old(old, &covers);
            }
        } else if let Some(old) = self.extra.playlist_covers.remove(uri) {
            remove_old(old, &covers);
        }
        let had_library = self.pages.contains_key(&Route::library());
        self.v.found = Default::default();
        self.pages.clear();
        self.loading.clear();
        self.errors.clear();
        if had_library {
            self.reload(Route::library());
        }
        let current = self.route.clone();
        if current != Route::Settings {
            self.ensure(&current);
        }
        self.save();
        ctx.request_repaint();
    }

    pub fn play_route(&mut self, ctx: &mut Context, r: Route) {
        if self.audio.is_context_active(r.uri()) && self.audio.error.is_none() {
            self.toggle();
            return;
        }
        self.v.restore = None;
        self.v.pending_play = Some(r.clone());
        if self.errors.contains_key(&r) {
            self.reload(r.clone())
        } else {
            self.ensure(&r)
        }
        self.resolve(ctx)
    }
    pub fn toggle(&mut self) {
        if self.audio.now_playing.is_some() {
            self.player.toggle_pause()
        } else if let Some(p) = self.pages.get(&Route::item(LIKED)).cloned() {
            if let Page::List(l) = p.as_ref() {
                let ts = self.playlist_tracks_ordered(l);
                self.start(&l.title, &l.uri, &ts, 0)
            } else if let Some((l, u, ts)) = p.playback() {
                self.start(l, u, ts, 0)
            }
        }
    }
    fn resolve(&mut self, ctx: &mut Context) {
        if self.v.restore.is_some() && self.player.snapshot().now_playing.is_some() {
            self.v.restore = None;
        }
        let restore = self.v.restore.is_some() && !self.v.started;
        let Some(r) = self
            .v
            .pending_play
            .clone()
            .or_else(|| self.v.restore.clone())
        else {
            return;
        };
        if self.loading.contains_key(&r) {
            return;
        }
        self.v.pending_play = None;
        self.v.restore = None;
        let p = self.pages.get(&r).cloned();
        let data = match p.as_deref() {
            Some(Page::List(l)) => Some((
                l.title.clone(),
                l.uri.clone(),
                self.playlist_tracks_ordered(l),
            )),
            Some(other) => other
                .playback()
                .map(|(l, u, ts)| (l.to_string(), u.to_string(), ts.to_vec())),
            None => None,
        };
        if restore {
            if let Some((_, _, ts)) = data.as_ref() {
                if let Some(idx) = ts.iter().position(|t| t.uri == self.prefs.last_track_uri) {
                    let position_ms = self.prefs.last_position_ms.min(ts[idx].duration_ms);
                    let (label, uri, ts) = data.expect("checked above");
                    self.player.send(PlayerCommand::Restore {
                        label,
                        uri,
                        tracks: ts,
                        index: idx,
                        position_ms,
                        volume: self.prefs.volume,
                    });
                    return;
                }
            }
            if let Some(other) = Route::link(&self.prefs.last_track_uri).filter(|k| *k != r) {
                self.ensure(&other);
                self.v.restore = Some(other)
            }
        } else if let Some((l, u, ts)) = data.filter(|x| !x.2.is_empty()) {
            self.start(&l, &u, &ts, 0)
        } else {
            ctx.toast(
                Some(Icon::Info),
                self.errors
                    .get(&r)
                    .copied()
                    .unwrap_or(tr("No audio available for this item")),
            )
        }
    }
    pub fn tick(&mut self, ctx: &mut Context) {
        #[cfg(windows)]
        setup::handoff(ctx, &mut self.setup_child);
        if self.v.loading_since.is_none() && self.loading.contains_key(&self.route) {
            self.v.loading_since = Some(ctx.time);
        }
        let state = self.player.snapshot();
        if state.now_playing.as_ref().map(|t| &t.uri) != self.audio.now_playing.as_ref().map(|t| &t.uri) {
            self.v.seek = None
        }
        if state.now_playing.as_ref().map(|t| &t.uri) != self.audio.now_playing.as_ref().map(|t| &t.uri) {
            // The library puts what plays at the front of the history, which these two show.
            self.pages.remove(&Route::Recents(0));
        }
        self.audio = state;
        self.touch_library();
        self.accounts_tick(ctx.input.focused);
        self.sleep_poll(Some(ctx));
        self.party_tick(ctx);
        self.screens_tick(ctx);
        ctx.quality = if self.extra.eco {
            Quality::Low
        } else {
            Quality::Reduced
        };
        ctx.theme.reduce_motion = self.extra.reduce;
        css::set_base(self.extra.theme.meta().base(self.extra.solid));
        for _ in 0..10 {
            let Ok(evt) = self.rx.try_recv() else { break };
            match evt {
                Event::Outputs(list) => self.v.outputs = Some(list),
                Event::SearchMore(r, group, token, result) => {
                    let key = (r, group);
                    self.v.search_loading.remove(&key);
                    match result {
                        Ok(more) => {
                            // Skip a reply for a page that was loaded again since.
                            if let Some(page) = self.pages.get_mut(&key.0).filter(|p| {
                                matches!(p.as_ref(), Page::Search(s)
                                    if s.next.get(&group) == Some(&token))
                            }) {
                                let page = Arc::make_mut(page);
                                if let Page::Search(s) = page {
                                    s.extend(group, more);
                                    if group == SearchGroup::Playlists && !self.extra.playlist_covers.is_empty() {
                                        apply_playlist_covers(page, &self.extra.playlist_covers);
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            self.v.search_errors.insert(key, e);
                        }
                    }
                    ctx.request_repaint();
                }
                Event::Translated(r, words) => {
                    // Another source may have been picked since.
                    let same = |p: &Page| matches!(p, Page::Lyrics(l) if l.source == words.source) && !self.extra.no_translation;
                    if let Some(page) = self.pages.get_mut(&r).filter(|p| same(p)) {
                        *page = Arc::new(Page::Lyrics(words))
                    }
                }
                Event::Page(r, id, result) => {
                    if self.loading.get(&r) != Some(&id) {
                        continue;
                    }
                    self.loading.remove(&r);
                    match result {
                        Ok(p) => {
                            if r == self.route && self.pages.contains_key(&r) && matches!(r, Route::Home(_)) {
                                self.v.loading_since = None;
                                continue;
                            }
                            if matches!(p.as_ref(), Page::Artist(_) | Page::Album(_)) {
                                self.check_saved(r.uri())
                            }
                            if let Page::List(l) = p.as_ref() {
                                if l.owner != "You" && l.uri != LIKED {
                                    self.check_saved(&l.uri)
                                }
                            }
                            if r.uri() == LIKED {
                                if let Page::List(l) = p.as_ref() {
                                    self.likes = l.tracks.iter().map(|t| t.uri.clone()).collect()
                                }
                            }
                            if self.pages.len() > 48 {
                                self.pages.retain(|k, _| {
                                    *k == self.route
                                        || matches!(k, Route::Home(_) | Route::Library(_))
                                        || k.uri() == LIKED
                                        || (matches!(k, Route::Search(_))
                                            && (self.v.past.contains(k)
                                                || self.v.forward.contains(k)))
                                        || Some(k) == self.v.restore.as_ref()
                                        || Some(k) == self.v.pending_play.as_ref()
                                });
                            }
                            if self.v.edit_when_ready.as_deref() == Some(r.uri()) && self.route == r
                            {
                                if let Page::List(l) = p.as_ref() {
                                    if l.owner == "You" {
                                        self.popup(
                                            ctx,
                                            menus::Menu::Edit {
                                                uri: l.uri.clone(),
                                                name: l.title.clone(),
                                                desc: l.description.clone(),
                                            },
                                        );
                                    }
                                }
                                self.v.edit_when_ready = None;
                            }
                            if r == self.route {
                                if !self.pages.contains_key(&r) {
                                    let out = self.v.loading_since.map_or(0., |t| {
                                        let v = ((ctx.time - t) / SPINNER_FADE).clamp(0., 1.) as f32;
                                        1. - (1. - v).powi(3)
                                    });
                                    self.v.entered = ctx.time;
                                    self.v.page_in_at = ctx.time;
                                    self.v.loading_done = Some(ctx.time);
                                    self.v.loading_out_from = out;
                                }
                                self.v.loading_since = None;
                            }
                            let mut p = p;
                            if !self.extra.playlist_covers.is_empty() {
                                apply_playlist_covers(Arc::make_mut(&mut p), &self.extra.playlist_covers);
                            }
                            let library = r == Route::library();
                            self.pages.insert(r, p);
                            if library {
                                self.v.found = Default::default();
                                self.mark_played()
                            }
                        }
                        Err(e) => {
                            if self.v.edit_when_ready.as_deref() == Some(r.uri()) {
                                self.v.edit_when_ready = None;
                            }
                            if self.pages.contains_key(&r) {
                                ctx.toast(
                                    Some(Icon::Warning),
                                    tr("Couldn’t refresh. Showing the previous result."),
                                )
                            }
                            if r == self.route {
                                let out = self.v.loading_since.map_or(0., |t| {
                                    let v = ((ctx.time - t) / SPINNER_FADE).clamp(0., 1.) as f32;
                                    1. - (1. - v).powi(3)
                                });
                                self.v.loading_since = None;
                                self.v.loading_done = Some(ctx.time);
                                self.v.loading_out_from = out;
                            }
                            if !self.pages.contains_key(&r) {
                                self.errors.insert(r, e);
                            }
                        }
                    }
                }
                Event::Art(u, img) => self.art.insert(ctx, u, img),
                Event::Changed(result) => self.finish_change(ctx, result),
                Event::Import(id, news) => self.import_news(ctx, id, news),
                Event::Account(news) => self.account_news(ctx, news),
                Event::Party(news) => self.party_news(ctx, news),
                Event::OlderGone(done) => {
                    let said = done.err().unwrap_or_else(|| tr("The older Wavly was removed.").into());
                    ctx.toast(Some(Icon::Info), said)
                }
                Event::Clip(key, clip) => self.clip_found(key, clip),
                Event::CardArt(uri, picture) => self.card_art(ctx, &uri, picture),
                Event::Card(done) => self.card_done(ctx, done),
                Event::Offers(q, offers) => {
                    if q == self.v.offered {
                        self.v.offers = offers
                    }
                }
                Event::Picked(Some(path)) => self.add_folder(path),
                Event::Picked(None) => (),
                Event::Scanned(ok) => {
                    self.v.scanning = false;
                    if std::mem::take(&mut self.v.rescan) {
                        self.scan()
                    } else if ok {
                        self.reload(Route::Files);
                        ctx.toast(Some(Icon::Check), tr("Local files updated"))
                    } else {
                        ctx.toast(
                            Some(Icon::Warning),
                            tr("Scan failed. Check your music folders."),
                        )
                    }
                }
                Event::Cache(b) => {
                    self.v.cache_bytes = b;
                    if b.is_none() {
                        ctx.toast(Some(Icon::Warning), tr("Couldn’t access the audio cache"))
                    }
                }
                Event::Radio(label, context, request, result) => {
                    if request != self.v.radio_seq {
                        continue;
                    }
                    match result {
                    Ok(tracks) => {
                        let tracks: Vec<Track> = tracks
                            .into_iter()
                            .filter(|t| !self.track_blocked(t))
                            .collect();
                        if tracks.is_empty() {
                            ctx.toast(
                                Some(Icon::Warning),
                                tr("No playable tracks for this radio."),
                            );
                        } else {
                            self.start(&label, &context, &tracks, 0);
                        }
                    }
                    Err(msg) => ctx.toast(Some(Icon::Warning), msg),
                    }
                }
                Event::DownloadProgress(uri, title, done, total) => {
                    self.download_progress(ctx, &uri, &title, done, total);
                }
                Event::Kept(track, ok) => self.kept(ctx, *track, ok),
                Event::DownloadDone(uri, outcome) => {
                    self.download_done(ctx, &uri, outcome);
                }
            }
        }
        self.art.trim(ctx);
        self.resolve(ctx);
        if self.audio.error_serial != self.v.error_serial {
            self.v.error_serial = self.audio.error_serial;
            ctx.toast(
                Some(Icon::Warning),
                friendly(self.audio.error.as_deref().unwrap_or_default()),
            );
        }
        if self.audio.finished_serial != self.v.finished {
            self.v.finished = self.audio.finished_serial;
            self.v.seek = None
        }
        self.sync_discord();
        self.sync_tray();
        if ctx.time > 0.5 {
            self.v.snapshot_ready = true
        }
        if ctx.time - self.v.saved_at > 6. && self.audio.is_playing() {
            self.save();
            self.v.saved_at = ctx.time
        }
        let busy = !self.loading.is_empty()
            || !self.v.search_loading.is_empty()
            || self.pending.is_some()
            || !self.art.idle()
            || self.v.pending_play.is_some()
            || self.audio.audio_loading;
        let delay = if !ctx.input.keys.is_empty() || ctx.input.released {
            20
        } else if busy {
            35
        } else if self.audio.is_playing() {
            125
        } else {
            420
        };
        ctx.request_repaint_after(Duration::from_millis(delay))
    }
    pub fn windows(&mut self, win: Option<&Window>) {
        let Some(w) = win else { return };
        #[cfg(windows)]
        {
            let song = self.audio.now_playing.as_ref();
            taskbar::update(w, taskbar::State {
                song: song.is_some(),
                playing: self.audio.is_playing(),
                liked: song.is_some_and(|t| self.saved(&t.uri)),
            });
        }
        if self.extra.no_keys {
            self.media = None;
            self.v.media_tried = false
        } else if !self.v.media_tried {
            self.v.media_tried = true;
            self.media = media::Media::start(w, &self.player)
        }
        if let Some(m) = &mut self.media {
            self.v.media_error = m.sync(&self.audio).is_err()
        }
        if self.v.fullscreen != w.fullscreen().is_some() {
            chrome::cover_screen(w, self.v.fullscreen, &mut self.v.was_maximized)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{iso, seek_target};

    #[test]
    fn times_are_iso_8601() {
        for (ms, text) in [(0, "1970-01-01T00:00:00Z"), (946_684_799_000, "1999-12-31T23:59:59Z"), (1_709_164_800_000, "2024-02-29T00:00:00Z"), (1_797_966_000_000, "2026-12-22T19:00:00Z"), (4_107_542_400_000, "2100-03-01T00:00:00Z")] {
            assert_eq!(iso(ms), text);
        }
    }
    #[test]
    fn seeking_stays_inside_the_song() {
        assert_eq!(seek_target(74_000, 5000, 197_000), 79_000);
        assert_eq!(seek_target(3000, -5000, 197_000), 0);
        assert_eq!(seek_target(194_000, 5000, 197_000), 196_000);
        assert_eq!(seek_target(0, 5000, 400), 0);
    }
}
