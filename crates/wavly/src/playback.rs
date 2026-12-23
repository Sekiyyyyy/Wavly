use super::*;
use menus::Menu;
use wavly_player::{UpcomingItem, UpcomingSource};
use std::hash::{Hash, Hasher};
struct QueueEntry {
    snapshot: usize,
    key: String,
    item: UpcomingItem,
}
impl Hash for QueueEntry {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}
pub fn localized_format(label: &str) -> String {
    let (base, rate) = match label.split_once(" · ") {
        Some((base, rate)) => (base, Some(rate)),
        None => (label, None),
    };
    let base = tr(base);
    match rate {
        Some(rate) => format!("{base} · {rate}"),
        None => base.to_owned(),
    }
}
/// The bit rate, for formats that name one.
pub fn stream_badge(format_label: &str) -> Option<&str> {
    let format = format_label.split(" · ").next()?;
    format.strip_prefix("AAC ")
}
pub fn active_line(l: &lyrics::Lyrics, ms: u64) -> Option<usize> {
    if l.sync_type == "UNSYNCED" {
        return None;
    }
    l.lines.partition_point(|x| x.start_ms <= ms).checked_sub(1)
}
impl Desk {
    pub fn mute(&mut self) {
        let volume = self.extra.toggle_mute(self.audio.volume);
        self.set_volume_active(volume);
    }
    pub fn ab_available(&self) -> bool {
        self.audio.ab_repeat_available && !self.audio.audio_loading && (self.audio.playing || self.audio.paused)
    }

    pub fn ab_action(&mut self, action: wavly_player::AbRepeatAction) {
        if self.ab_available() {
            self.player.send(PlayerCommand::SetAbRepeat { generation: self.audio.playback_generation, action });
        }
    }

    pub fn volume(&mut self, ui: &mut Ui, a: Rect) {
        let mut v = self.audio.volume;
        let (speaker, label) = if v == 0.0 {
            (Icon::VolumeX, tr("Unmute  ·  M"))
        } else if v < 0.5 {
            (Icon::VolumeLow, tr("Mute  ·  M"))
        } else {
            (Icon::Volume, tr("Mute  ·  M"))
        };
        if icon(ui, "mute", sub(a, 0., 0., 34., 34.), speaker, label, false) {
            self.mute()
        }
        if a.width() <= 60. {
            return;
        }
        let b = sub(a, 36., 1., a.width() - 36., 32.);
        let changed = ui.in_rect("volume", b, |ui| {
            let r = ui.add(Slider::new(&mut v, 0.0..=1.0).scale(0.59).width(b.width()).tint(text_color()).track_color(Color::white(0.18)));
            ui.ctx.access_label(r.id, tr("Volume"));
            let wheel = ui.scroll_wheel(ui.make_id("volume-wheel"), b, false, true);
            let next = (v + (wheel.y / 100.).clamp(-1., 1.) * 0.05).clamp(0.0, 1.0);
            let turned = wheel.y != 0.0 && next != v;
            if turned {
                v = next
            }
            r.changed() || turned
        });
        if changed {
            self.set_volume_active(v)
        }
    }
    /// Opens the full screen player, or closes it.
    pub fn expand_player(&mut self) {
        self.v.expanded ^= true;
        self.v.fullscreen &= self.v.expanded;
        self.v.screen.picked = false
    }
    /// Cover of the current track.
    pub fn now_cover(&mut self, ui: &mut Ui, a: Rect) {
        let art = self.audio.now_playing.as_ref().map(|t| t.art.clone()).unwrap_or_default();
        self.cover(ui, a, &art, false, Icon::Music);
        if let Some(t) = self.audio.now_playing.clone().filter(|t| t.album.is_some()) {
            let album = t.album.as_ref().map_or("", |a| &a.name);
            // Songs of one album mostly share their clip, but not always.
            self.moving_cover(ui, a, t.uri.clone(), [&t.title, &t.artist_names, album])
        }
    }
    /// Opens `pane` over the dock, or goes back to it.
    pub fn flip(&mut self, pane: Pane) {
        self.v.pane = if self.v.pane == pane { Pane::None } else { pane };
        match self.v.pane {
            Pane::AudioOutput if self.v.outputs.is_none() => self.jobs.outputs(),
            _ => (),
        }
    }
    /// The menu of what is playing.
    pub fn song_menu(&mut self, ctx: &mut Context) {
        if let Some(t) = self.audio.now_playing.clone() {
            self.popup(ctx, Menu::track(t, None))
        }
    }
    /// Where the music comes from, as a line of its own.
    pub fn source_line(&self) -> String {
        tf("From {label}", &[("label", item_title(&self.audio.context_uri, &self.audio.context_label))])
    }
    pub fn more_id() -> Id {
        Id::new("player-menu")
    }
    /// What the player has no button for.
    pub fn more_menu(&mut self, ctx: &mut Context) {
        let id = Self::more_id();
        let (mut close, mut song) = (false, false);
        rust_glass::widgets::popup::popup(ctx, id, self.v.more, 232., |ui| {
            if self.audio.now_playing.is_some() && ui.add(MenuItem::new(tr("Song options")).icon(Icon::Music)).clicked() {
                (close, song) = (true, true)
            }
            if ui.add(MenuItem::new(tr("Audio output")).icon(Icon::Devices).checked(self.v.pane == Pane::AudioOutput)).clicked() {
                self.v.expanded = false;
                self.flip(Pane::AudioOutput);
                close = true
            }
            if self.can_mini_player() && ui.add(MenuItem::new(tr("Mini player")).icon(Icon::ArrowsIn).shortcut("Ctrl+Shift+M")).clicked() {
                self.v.mini_requested = true;
                close = true
            }
            let label = if self.v.fullscreen { tr("Leave full screen") } else { tr("Full screen") };
            if ui.add(MenuItem::new(label).icon(Icon::ArrowsOut).shortcut("F11")).clicked() {
                self.full_screen();
                close = true
            }
        });
        if close {
            ctx.set_popup(id, false)
        }
        if song {
            self.song_menu(ctx)
        }
    }
    pub fn full_screen(&mut self) {
        self.v.fullscreen ^= true;
        if self.v.fullscreen {
            self.v.searching = false;
            self.v.search_history_open = false;
            self.v.pane = Pane::None;
            self.v.expanded = true
        }
    }
    fn queue_group(
        &mut self,
        ui: &mut Ui,
        id: &'static str,
        label: &str,
        entries: &mut Vec<QueueEntry>,
        clear: bool,
    ) {
        let b = row(ui, 32.);
        if b.intersects(&ui.clip) {
            text(
                ui,
                sub(b, 4., 2., b.width() - 82., 26.),
                label,
                13.,
                Weight::Semibold,
                muted_color(),
            );
            if clear
                && pill(
                    ui,
                    "clear",
                    sub(b, b.width() - 64., 0., 64., 28.),
                    tr("Clear"),
                    None,
                    false,
                )
            {
                self.player.send(PlayerCommand::ClearQueue)
            }
        }
        if entries.is_empty() {
            return;
        }
        let before: Vec<usize> = entries.iter().map(|e| e.snapshot).collect();
        let old_keys: Vec<String> = entries.iter().map(|e| e.key.clone()).collect();
        let (changed, responses) = ui.reorder_with_responses(id, entries, |ui, entry| {
            let b = row(ui, 48.);
            if !b.intersects(&ui.clip) {
                return;
            }
            let t = &entry.item.track;
            let hovered = ui
                .ctx
                .input
                .pointer
                .is_some_and(|p| b.contains(p) && ui.clip.contains(p));
            let h = ui
                .ctx
                .animate_bool(ui.make_id((id, &entry.key, "hover")), hovered, Tuning::SNAP);
            ui.painter().fill(b, 12., Color::white(0.085 * h));
            self.cover(ui, sub(b, 4., 5., 38., 38.), &t.art, false, Icon::Music);
            text(
                ui,
                sub(b, 54., 4., b.width() - 108., 22.),
                if t.title.is_empty() {
                    tr("Untitled")
                } else {
                    item_title(&t.uri, &t.title)
                },
                13.,
                Weight::Semibold,
                text_color(),
            );
            let artist_x = if t.explicit {
                54. + explicit_badge(ui, sub(b, 54., 25., 17., 18.))
            } else {
                54.
            };
            text(
                ui,
                sub(b, artist_x, 25., (b.width() - artist_x - 52.).max(10.), 18.),
                i18n::label(&t.artist_names),
                12.5,
                Weight::Regular,
                muted_color(),
            );
            right(
                ui,
                sub(b, b.width() - 52., 0., 46., 48.),
                &format_ms(t.duration_ms),
                12.5,
                Weight::Regular,
                muted_color(),
            );
        });
        if changed {
            let mut from_local = 0usize;
            let mut to_local = 0usize;
            let mut best = 0usize;
            for (old_i, key) in old_keys.iter().enumerate() {
                if let Some(new_i) = entries.iter().position(|e| &e.key == key) {
                    let d = new_i.abs_diff(old_i);
                    if d > best {
                        best = d;
                        from_local = old_i;
                        to_local = new_i;
                    }
                }
            }
            if best > 0 {
                if let (Some(from), Some(to)) = (
                    before.get(from_local).copied(),
                    before.get(to_local).copied(),
                ) {
                    if from != to {
                        self.player.move_upcoming(from, to);
                    }
                }
            }
            return;
        }
        for (entry, r) in entries.iter().zip(responses.iter()) {
            let t = &entry.item.track;
            if r.rect.intersects(&ui.clip) {
                self.v
                    .right_targets
                    .push((r.rect, Menu::track(t.clone(), None)));
            }
            if r.clicked() {
                self.player.play_upcoming(entry.snapshot)
            }
            if r.secondary_clicked {
                self.popup(ui.ctx, Menu::track(t.clone(), None))
            }
        }
    }
    /// What comes next. The current track stays out, the player already shows it.
    pub fn queue(&mut self, ui: &mut Ui) {
        let audio = self.audio.clone();
        if audio.upcoming.is_empty() {
            state(ui, Icon::Queue, tr("Nothing up next"), tr("Right-click a song to queue it"), None);
            return;
        }
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut entries = Vec::with_capacity(audio.upcoming.len());
        for (n, item) in audio.upcoming.iter().enumerate() {
            let count = counts.entry(item.track.uri.clone()).or_default();
            let key = format!("{}#{}", item.track.uri, *count);
            *count += 1;
            entries.push(QueueEntry {
                snapshot: n,
                key,
                item: item.clone(),
            });
        }
        let mut user = Vec::new();
        let mut context = Vec::new();
        let mut autoplay = Vec::new();
        for entry in entries {
            match entry.item.source {
                UpcomingSource::UserQueue(_) => user.push(entry),
                UpcomingSource::Context(_) => context.push(entry),
                UpcomingSource::Autoplay(_) => autoplay.push(entry),
            }
        }
        ScrollArea::new().id("next").fade(6., 28.).show(ui, |ui| {
            ui.spacing = 2.;
            if !user.is_empty() {
                self.queue_group(ui, "queue-user", tr("Added by you"), &mut user, true);
            }
            if !context.is_empty() {
                let label = self.source_line();
                self.queue_group(ui, "queue-context", &label, &mut context, false);
            }
            if !autoplay.is_empty() {
                self.queue_group(ui, "queue-autoplay", tr("Similar songs"), &mut autoplay, false);
            }
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lyric_boundaries() {
        let mut l = lyrics::Lyrics::default();
        l.lines = vec![
            lyrics::LyricLine {
                start_ms: 600,
                ..Default::default()
            },
            lyrics::LyricLine {
                start_ms: 1400,
                ..Default::default()
            },
        ];
        assert_eq!(active_line(&l, 501), None);
        assert_eq!(active_line(&l, 600), Some(0));
        assert_eq!(active_line(&l, 1400), Some(1));
        l.sync_type = "UNSYNCED".into();
        assert_eq!(active_line(&l, 1400), None)
    }
}
