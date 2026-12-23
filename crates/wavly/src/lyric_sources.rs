//! Where lyrics come from: which source for one song, the order for all of them, and whether they
//! are translated.
use super::*;
use wavly_core::lyrics::{Source, Want};

/// What the jobs that load lyrics go by.
#[derive(Default)]
pub struct Choice {
    pub want: Want,
    /// Songs the listener picked one source for.
    pub picked: HashMap<String, Source>,
}
impl Choice {
    pub fn of(&self, uri: &str) -> Want {
        match self.picked.get(uri) {
            Some(only) => Want { sources: vec![*only], ..self.want.clone() },
            None => self.want.clone(),
        }
    }
}
/// The saved order, and after it what came with a newer version.
fn order(extra: &Extras) -> Vec<Source> {
    let new = Source::ALL.into_iter().filter(|s| !extra.lyric_order.contains(s));
    extra.lyric_order.iter().copied().chain(new).collect()
}
pub fn want(extra: &Extras) -> Want {
    Want { sources: order(extra).into_iter().filter(|s| !extra.lyric_off.contains(s)).collect(), words_first: !extra.lyric_order_only }
}

impl Desk {
    fn picked(&self, uri: &str) -> Option<Source> {
        self.jobs.lyrics.lock().unwrap_or_else(|e| e.into_inner()).picked.get(uri).copied()
    }
    /// Loads lyrics once more, those of one song or all.
    fn lyrics_again(&mut self, uri: Option<&str>) {
        let gone = |r: &Route| matches!(r, Route::Lyrics(u) if uri.is_none_or(|uri| u == uri));
        self.pages.retain(|r, _| !gone(r));
        self.errors.retain(|r, _| !gone(r));
        self.loading.retain(|r, _| !gone(r));
    }
    fn lyrics_changed(&mut self) {
        self.jobs.lyrics.lock().unwrap_or_else(|e| e.into_inner()).want = want(&self.extra);
        self.lyrics_again(None);
        self.save()
    }
    pub fn flip_translation(&mut self) {
        self.extra.no_translation ^= true;
        self.jobs.translate.store(!self.extra.no_translation, Ordering::Relaxed);
        self.lyrics_again(None);
        self.save()
    }
    /// What to say when a song has no lyrics.
    pub fn no_lyrics(&self, uri: &str) -> String {
        self.picked(uri).map_or_else(|| tr("Lyrics unavailable").into(), |s| tf("Not on {name}", &[("name", s.name())]))
    }

    /// Which source the lyrics of a song are from, to pick another, and the switch for the
    /// translation.
    pub fn lyric_tools(&mut self, ui: &mut Ui, a: Rect, song: &Track) {
        if !song.uri.starts_with("wavly:track:") {
            return;
        }
        let now = match self.pages.get(&Route::Lyrics(song.uri.clone())).map(AsRef::as_ref) {
            Some(Page::Lyrics(l)) => l.source,
            _ => None,
        };
        let sources = want(&self.extra).sources;
        let picked = self.picked(&song.uri);
        let best = now.filter(|_| picked.is_none()).map_or_else(|| tr("Best available").to_owned(), |s| tf("Best: {name}", &[("name", s.name())]));
        let labels: Vec<&str> = std::iter::once(best.as_str()).chain(sources.iter().map(|s| s.name())).collect();
        let mut n = picked.and_then(|p| sources.iter().position(|s| *s == p)).map_or(0, |n| n + 1);
        let w = a.width() - 46.;
        if ui.in_rect("lyric-source", sub(a, 0., (a.height() - 30.) * 0.5, w, 30.), |ui| ComboBox::new(&mut n, &labels).width(w).max_height(340.).show(ui)) {
            {
                let mut choice = self.jobs.lyrics.lock().unwrap_or_else(|e| e.into_inner());
                match n { 0 => choice.picked.remove(&song.uri), n => choice.picked.insert(song.uri.clone(), sources[n - 1]) };
            }
            self.lyrics_again(Some(&song.uri))
        }
        let b = sub(a, a.width() - 38., (a.height() - 28.) * 0.5, 38., 28.);
        let on = !self.extra.no_translation;
        if chip(ui, "lyric-translation", b, "ID", 12., on) {
            self.flip_translation()
        }
        let id = ui.make_id("lyric-translation");
        if ui.ctx.input.pointer.is_some_and(|p| b.contains(p)) {
            tooltip(ui.ctx, id, b, if on { tr("Indonesian translation is on") } else { tr("Indonesian translation is off") })
        }
    }

    pub fn lyric_settings(&mut self, ui: &mut Ui) {
        if self.setting_switch(ui, tr("Indonesian translation"), !self.extra.no_translation) {
            self.flip_translation()
        }
        let first = want(&self.extra).sources.first().map_or(tr("None"), |s| s.name());
        let b = self.setting(ui, tr("Lyric sources"));
        if pill(ui, "lyric-sources", b, &tf("{name} first", &[("name", first)]), Some(Icon::Sort), false) {
            self.v.lyric_sheet = true
        }
    }
    /// The sources in their order, which can be changed, and turned off one by one.
    pub fn lyric_sheet(&mut self, ctx: &mut Context) {
        if !self.v.lyric_sheet {
            return;
        }
        self.v.editing = true;
        let list = order(&self.extra);
        let (mut up, mut flip, mut reset) = (None, None, false);
        let ((), close) = over(ctx, "lyric-sources", vec2(480., 600.), tr("Lyric sources"), false, |ui| {
            ui.spacing = 0.;
            let l = clamp(ui, tr("All are asked at once, and the first one in this list that knows the song is taken. One song can have another source: pick it above its lyrics."), 12.5, Weight::Regular, ui.available_width(), 3);
            let a = row(ui, l.size.y + 12.);
            ui.painter().text(a.min, &l, muted_color());
            let h = ui.available_height() - 46.;
            ScrollArea::new().id("sources").height(h).show(ui, |ui| {
                ui.spacing = 0.;
                for (n, s) in list.iter().enumerate() {
                    let on = !self.extra.lyric_off.contains(s);
                    let a = row(ui, 50.);
                    if n > 0 { ui.painter().fill(sub(a, 0., 0., a.width(), 1.), 0., Color::white(0.06)) }
                    let k = if on { 1. } else { 0.45 };
                    center(ui, sub(a, 0., 0., 24., 50.), &(n + 1).to_string(), 12., Weight::Semibold, faint_color());
                    text(ui, sub(a, 34., 7., a.width() - 140., 19.), s.name(), 13.5, Weight::Medium, text_color().fade(k));
                    text(ui, sub(a, 34., 26., a.width() - 140., 17.), tr(s.detail()), 11.5, Weight::Regular, muted_color().fade(k));
                    if n > 0 && frame::ghost(ui, ("up", n), sub(a, a.width() - 94., 9., 32., 32.), Icon::ArrowUp, 15., tr("Move up"), false) { up = Some(n) }
                    let mut v = on;
                    let r = ui.in_rect(("on", n), sub(a, a.width() - 54., 9., 52., 32.), |ui| ui.add(Toggle::new(&mut v).scale(0.8).tint(accent_color())));
                    ui.ctx.access_label(r.id, s.name());
                    if r.changed() { flip = Some(*s) }
                }
            });
            ui.space(12.);
            let a = row(ui, 34.);
            let mut words = !self.extra.lyric_order_only;
            text(ui, sub(a, 2., 0., a.width() - 200., 34.), tr("Prefer word by word"), 13., Weight::Medium, text_color());
            let r = ui.in_rect("words", sub(a, a.width() - 54., 1., 52., 32.), |ui| ui.add(Toggle::new(&mut words).scale(0.8).tint(accent_color())));
            ui.ctx.access_label(r.id, tr("Prefer word by word"));
            if r.changed() { self.extra.lyric_order_only = !words; self.lyrics_changed() }
            reset = chip(ui, "reset", sub(a, a.width() - 160., 3., 92., 28.), tr("Defaults"), 12., false);
        });
        if let Some(n) = up {
            let mut list = list;
            list.swap(n, n - 1);
            self.extra.lyric_order = list;
            self.lyrics_changed()
        }
        if let Some(s) = flip {
            let off = &mut self.extra.lyric_off;
            if off.contains(&s) { off.retain(|x| *x != s) } else { off.push(s) }
            self.lyrics_changed()
        }
        if reset {
            (self.extra.lyric_order, self.extra.lyric_off, self.extra.lyric_order_only) = Default::default();
            self.lyrics_changed()
        }
        if close {
            self.v.lyric_sheet = false;
            self.v.editing = false;
            ctx.set_focus(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_order_of_the_listener_counts() {
        let mut extra = Extras::default();
        assert_eq!(want(&extra).sources, Source::ALL);
        extra.lyric_order = vec![Source::Lrclib, Source::LrcRed];
        extra.lyric_off = vec![Source::Bini];
        let w = want(&extra).sources;
        assert_eq!((&w[..3], w.len()), (&[Source::Lrclib, Source::LrcRed, Source::BetterLyrics][..], 9));
        let choice = Choice { want: want(&extra), picked: [("a".to_owned(), Source::KuGou)].into() };
        assert_eq!((choice.of("a").sources, choice.of("b").sources.len()), (vec![Source::KuGou], 9));
    }
}
