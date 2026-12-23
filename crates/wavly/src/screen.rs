//! Moving pictures: the video of a song in the full screen player, and covers that move. The sound
//! is the clock, the pictures follow it. A thread for each decodes a few of them ahead, and it
//! rests as soon as nobody looks.
use super::*;
use std::collections::VecDeque;
use std::sync::{Condvar, Mutex};
use wavly_core::film::{self, Film};

/// Pictures decoded ahead, about a fifth of a second.
const AHEAD: usize = 6;

/// What a [`Reel`] plays.
pub enum Source {
    /// The video of this track, and how high it may be.
    Track(String, u32),
    /// The clip at this address, over and over, about this large.
    Clip(String, u32),
}
struct Frame {
    at_ms: i64,
    pitch: u32,
    rows: u32,
    data: Arc<Vec<u8>>,
}
#[derive(Default)]
struct Inner {
    /// Where the sound was at a moment, and whether it goes on.
    clock: Option<(f64, Instant, bool)>,
    frames: VecDeque<Frame>,
    /// Width, height and the heights there are.
    about: Option<(u32, u32, Vec<u32>)>,
    failed: bool,
    stop: bool,
}
impl Inner {
    fn now(&self) -> f64 {
        self.clock.map_or(0., |(ms, at, runs)| ms + if runs { at.elapsed().as_secs_f64() * 1000. } else { 0. })
    }
}
#[derive(Default)]
struct Shared {
    inner: Mutex<Inner>,
    wake: Condvar,
}
impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Plays one film. Dropping it stops it, its pictures are given back with [`Reel::close`].
pub struct Reel {
    shared: Arc<Shared>,
    /// Two, taken in turns: what is drawn anew is only where the picture is.
    images: [Option<ImageId>; 2],
    turn: usize,
    /// Size of what is shown, and since when.
    shown: Option<((u32, u32), f64)>,
    /// When it was drawn last.
    seen: f64,
    clip: bool,
}
impl Drop for Reel {
    fn drop(&mut self) {
        self.shared.lock().stop = true;
        self.shared.wake.notify_one()
    }
}
impl Reel {
    pub fn new(api: ApiClient, source: Source, time: f64) -> Self {
        let shared = Arc::new(Shared::default());
        let (mine, rt) = (shared.clone(), tokio::runtime::Handle::current());
        let clip = matches!(source, Source::Clip(..));
        std::thread::spawn(move || {
            if play(&mine, &api, &rt, source).is_none() {
                mine.lock().failed = true
            }
        });
        Self { shared, images: [None; 2], turn: 0, shown: None, seen: time, clip }
    }
    pub fn close(self, ctx: &mut Context) {
        self.images.iter().flatten().for_each(|i| ctx.remove_image(*i))
    }
    pub fn failed(&self) -> bool {
        self.shared.lock().failed
    }
    /// Height of the film, and those it can be had in.
    pub fn heights(&self) -> Option<(u32, Vec<u32>)> {
        self.shared.lock().about.as_ref().map(|a| (a.1, a.2.clone()))
    }
    /// The picture for this moment of the sound, its size and how long the first has been there.
    /// Call it in every frame that shows it.
    pub fn picture(&mut self, ctx: &mut Context, ms: u64, runs: bool) -> Option<(ImageId, (u32, u32), f64)> {
        self.seen = ctx.time;
        let mut s = self.shared.lock();
        let here = s.now();
        let ms = if self.clip { here } else {
            // The player tells its position in steps. Small steps are evened out.
            let off = ms as f64 - here;
            if off.abs() > 150. { ms as f64 } else { here + off * 0.1 }
        };
        s.clock = Some((ms, Instant::now(), runs));
        let mut next = None;
        while s.frames.front().is_some_and(|f| f.at_ms as f64 <= ms) {
            next = s.frames.pop_front()
        }
        // The first one is shown at once.
        if next.is_none() && self.shown.is_none() {
            next = s.frames.pop_front()
        }
        let wait = s.frames.front().map_or(30., |f| (f.at_ms as f64 - ms).clamp(4., 60.));
        let size = s.about.as_ref().map(|a| (a.0, a.1));
        drop(s);
        self.shared.wake.notify_one();
        if let (Some(f), Some(size)) = (next, size) {
            self.turn ^= 1;
            let id = ctx.upload_nv12(self.images[self.turn], f.pitch, f.rows, f.data);
            if id.is_some() {
                self.images[self.turn] = id;
                self.shown = Some((size, self.shown.map_or(ctx.time, |s| s.1)))
            }
        }
        if runs || self.shown.is_none() {
            ctx.request_repaint_after(Duration::from_secs_f64(wait / 1000.))
        }
        let (size, since) = self.shown?;
        Some((self.images[self.turn]?, size, ctx.time - since))
    }
}

/// Decodes until it is stopped. `None` if that is not possible.
fn play(shared: &Shared, api: &ApiClient, rt: &tokio::runtime::Handle, source: Source) -> Option<()> {
    let clip = matches!(source, Source::Clip(..));
    let film = rt.block_on(async {
        let open = async {
            match &source {
                Source::Track(uri, most) => Film::of_track(api, uri, *most).await,
                Source::Clip(url, side) => Film::of_cover(api, url, *side).await,
            }
        };
        tokio::time::timeout(Duration::from_secs(20), open).await
    }).ok()?.ok()?;
    let film = Arc::new(film);
    let mut decoder = decode::Decoder::new(film.width, film.height)?;
    shared.lock().about = Some((film.width, film.height, film.heights.clone()));
    let length = film.length_ms().max(1) as i64;
    // Clips are short and come round again, so they are kept.
    let mut kept: HashMap<usize, Arc<Vec<film::Picture>>> = HashMap::new();
    let load = |n: usize| {
        let (film, api) = (film.clone(), api.clone());
        rt.spawn(async move { film.load(&api, n).await.ok() })
    };
    let mut soon: Option<(usize, tokio::task::JoinHandle<Option<Vec<film::Picture>>>)> = None;
    // The next piece and the time its lap started at, how far it got, and what is left of a piece.
    let (mut next, mut lap, mut reached) = (None::<usize>, 0i64, i64::MIN);
    let (mut piece, mut at): (Arc<Vec<film::Picture>>, usize) = Default::default();
    // Some clips do not start to count at 0.
    let mut shift = 0i64;
    loop {
        let (now, jumped) = {
            let mut s = shared.lock();
            loop {
                if s.stop {
                    return Some(());
                }
                if s.clock.is_none() {
                    s = shared.wake.wait_timeout(s, Duration::from_millis(400)).unwrap_or_else(|e| e.into_inner()).0;
                    continue;
                }
                let now = s.now() as i64;
                let first = s.frames.front().map_or(reached, |f| f.at_ms);
                if next.is_none() || now > reached + 1500 || now < first - 1000 {
                    s.frames.clear();
                    break (now, true);
                }
                let over = at >= piece.len() && !clip && next.is_some_and(|n| n >= film.pieces.len());
                if s.frames.len() < AHEAD && !over {
                    break (now, false);
                }
                s = shared.wake.wait_timeout(s, Duration::from_millis(400)).unwrap_or_else(|e| e.into_inner()).0
            }
        };
        if jumped {
            decoder.flush();
            lap = if clip { now.div_euclid(length) * length } else { 0 };
            let n = film.piece_at((now - lap).max(0) as u64);
            (next, at, piece) = (Some(n), 0, Default::default());
            // Whatever comes first now is near enough.
            reached = now
        }
        if at >= piece.len() {
            let mut n = next?;
            if n >= film.pieces.len() {
                if !clip {
                    continue;
                }
                n = 0;
                lap += length
            }
            piece = match kept.get(&n) {
                Some(p) => p.clone(),
                None => {
                    let mut got = None;
                    for _ in 0..3 {
                        let task = soon.take().filter(|s| s.0 == n).map_or_else(|| load(n), |s| s.1);
                        got = rt.block_on(task).ok().flatten().filter(|p| !p.is_empty());
                        if got.is_some() || shared.lock().stop {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(500))
                    }
                    Arc::new(got?)
                }
            };
            if clip {
                kept.insert(n, piece.clone());
            }
            if clip {
                shift = piece[0].at / 10_000 - film.pieces[n].start_ms as i64
            }
            (at, next) = (0, Some(n + 1));
            if n + 1 < film.pieces.len() && !kept.contains_key(&(n + 1)) {
                soon = Some((n + 1, load(n + 1)))
            }
        }
        let p = &piece[at];
        at += 1;
        let mut out = Vec::new();
        decoder.feed(p, now - lap + shift - 60, &mut out)?;
        if out.is_empty() {
            // What is only decoded because later ones build on it counts as well.
            reached = reached.max((p.at / 10_000 - shift + lap).min(now + 1000));
            continue;
        }
        let mut s = shared.lock();
        for mut f in out {
            f.at_ms += lap - shift;
            reached = reached.max(f.at_ms);
            s.frames.push_back(f)
        }
    }
}

#[cfg(windows)]
mod decode {
    //! The H.264 decoder every Windows has.
    use super::Frame;
    use std::mem::ManuallyDrop;
    use std::sync::Arc;
    use wavly_core::film::Picture;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};

    pub struct Decoder {
        mft: IMFTransform,
        /// Bytes in a row and rows of the pictures, which are a bit larger than what is seen.
        size: (u32, u32),
        room: u32,
    }
    impl Decoder {
        pub fn new(width: u32, height: u32) -> Option<Self> {
            // SAFETY: plain COM calls. The thread is this decoder's own, and stays in its apartment.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                MFStartup(MF_VERSION, MFSTARTUP_LITE).ok()?;
                let mft: IMFTransform = CoCreateInstance(&CMSH264DecoderMFT, None, CLSCTX_INPROC_SERVER).ok()?;
                let kind = MFCreateMediaType().ok()?;
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).ok()?;
                kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264).ok()?;
                kind.SetUINT64(&MF_MT_FRAME_SIZE, (width as u64) << 32 | height as u64).ok()?;
                mft.SetInputType(0, &kind, 0).ok()?;
                let mut me = Self { mft, size: (0, 0), room: 0 };
                me.choose()?;
                me.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0).ok()?;
                Some(me)
            }
        }
        /// Asks for NV12. The decoder has the size only after the first picture.
        unsafe fn choose(&mut self) -> Option<()> {
            for n in 0.. {
                let kind = self.mft.GetOutputAvailableType(0, n).ok()?;
                if kind.GetGUID(&MF_MT_SUBTYPE).ok()? != MFVideoFormat_NV12 {
                    continue;
                }
                self.mft.SetOutputType(0, &kind, 0).ok()?;
                let size = kind.GetUINT64(&MF_MT_FRAME_SIZE).ok()?;
                self.size = ((size >> 32) as u32, size as u32);
                self.room = self.mft.GetOutputStreamInfo(0).ok()?.cbSize;
                return Some(());
            }
            None
        }
        pub fn flush(&mut self) {
            // SAFETY: a call without arguments to keep alive.
            let _ = unsafe { self.mft.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0) };
        }
        /// Decodes a picture. Those that come out and end after `from`, in milliseconds, are kept.
        pub fn feed(&mut self, p: &Picture, from: i64, out: &mut Vec<Frame>) -> Option<()> {
            // SAFETY: buffers are locked while they are written or read, and only as far as they go.
            unsafe {
                let buffer = MFCreateMemoryBuffer(p.data.len() as u32).ok()?;
                let mut to = std::ptr::null_mut();
                buffer.Lock(&mut to, None, None).ok()?;
                std::ptr::copy_nonoverlapping(p.data.as_ptr(), to, p.data.len());
                buffer.Unlock().ok()?;
                buffer.SetCurrentLength(p.data.len() as u32).ok()?;
                let sample = MFCreateSample().ok()?;
                sample.AddBuffer(&buffer).ok()?;
                sample.SetSampleTime(p.at).ok()?;
                sample.SetSampleDuration(p.long).ok()?;
                if self.mft.ProcessInput(0, &sample, 0).is_err() {
                    self.drain(from, out)?;
                    // A damaged picture is left out.
                    let _ = self.mft.ProcessInput(0, &sample, 0);
                }
                self.drain(from, out)
            }
        }
        unsafe fn drain(&mut self, from: i64, out: &mut Vec<Frame>) -> Option<()> {
            loop {
                let buffer = MFCreateMemoryBuffer(self.room.max(1)).ok()?;
                let sample = MFCreateSample().ok()?;
                sample.AddBuffer(&buffer).ok()?;
                let mut slot = [MFT_OUTPUT_DATA_BUFFER { pSample: ManuallyDrop::new(Some(sample.clone())), ..Default::default() }];
                let mut status = 0;
                let done = self.mft.ProcessOutput(0, &mut slot, &mut status);
                let [MFT_OUTPUT_DATA_BUFFER { pSample, pEvents, .. }] = slot;
                drop((ManuallyDrop::into_inner(pSample), ManuallyDrop::into_inner(pEvents)));
                match done {
                    Ok(()) => (),
                    Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                        self.choose()?;
                        continue;
                    }
                    // It wants more, or could not make sense of something.
                    Err(_) => return Some(()),
                }
                let (at, long) = (sample.GetSampleTime().unwrap_or(0), sample.GetSampleDuration().unwrap_or(0));
                if (at + long) / 10_000 < from {
                    continue;
                }
                let (mut data, mut len) = (std::ptr::null_mut(), 0);
                buffer.Lock(&mut data, None, Some(&mut len)).ok()?;
                let bytes = std::slice::from_raw_parts(data, len as usize).to_vec();
                buffer.Unlock().ok()?;
                let (pitch, rows) = self.size;
                if bytes.len() >= (pitch * rows * 3 / 2) as usize {
                    out.push(Frame { at_ms: at / 10_000, pitch, rows, data: Arc::new(bytes) })
                }
            }
        }
    }
}
#[cfg(not(windows))]
mod decode {
    use super::Frame;
    pub struct Decoder;
    impl Decoder {
        pub fn new(_: u32, _: u32) -> Option<Self> {
            None
        }
        pub fn flush(&mut self) {}
        pub fn feed(&mut self, _: &wavly_core::film::Picture, _: i64, _: &mut Vec<Frame>) -> Option<()> {
            None
        }
    }
}

// ----- where they are shown -----

#[derive(Default)]
pub struct State {
    /// The video of the song that plays, and the cover that moves: of a song or of a page.
    video: Option<(String, Reel)>,
    covers: HashMap<String, Reel>,
    /// Addresses of the clips, by what they are for. `None` if there is no clip.
    clips: HashMap<String, Option<String>>,
    asked: HashSet<String>,
    /// The listener chose what stands next to the cover, so a video does not take it away.
    pub picked: bool,
    /// Since when the pointer has not moved over a video.
    still: Option<(Vec2, f64)>,
    /// The button for how high a video is, and what there is to choose.
    pub heights: (Rect, Vec<u32>),
}
impl State {
    pub fn shows_video(&self) -> bool {
        self.video.as_ref().is_some_and(|v| v.1.shown.is_some())
    }
    #[cfg(test)]
    pub fn moves(&self) -> bool {
        self.covers.values().any(|r| r.shown.is_some())
    }
}
pub fn menu_id() -> Id {
    Id::new("video-heights")
}
pub fn height_name(h: u32) -> String {
    match h {
        1080.. => "FullHD".into(),
        720.. => "HD".into(),
        _ => format!("{h}p"),
    }
}

impl Desk {
    /// Stops what is not looked at any more.
    pub fn screens_tick(&mut self, ctx: &mut Context) {
        let now = ctx.time;
        let gone = |r: &Reel| now - r.seen > 1.;
        if self.v.screen.video.as_ref().is_some_and(|v| gone(&v.1)) {
            if let Some((_, r)) = self.v.screen.video.take() { r.close(ctx) }
        }
        let old: Vec<String> = self.v.screen.covers.iter().filter(|c| gone(c.1)).map(|c| c.0.clone()).collect();
        for key in old {
            if let Some(r) = self.v.screen.covers.remove(&key) { r.close(ctx) }
        }
    }
    pub fn clip_found(&mut self, key: String, address: Option<String>) {
        self.v.screen.asked.remove(&key);
        self.v.screen.clips.insert(key, address);
    }
    /// The video of the song that plays, once there is one to show.
    pub fn video(&mut self, ctx: &mut Context, song: &Track, screen: f32) -> Option<(ImageId, (u32, u32), f64)> {
        // What has an album is the recording, whose video is only its cover.
        if self.extra.no_video || song.album.is_some() || !song.uri.starts_with("wavly:track:") || ctx.quality == Quality::Low {
            return None;
        }
        let most = match self.extra.video_height { 0 if screen > 900. => 1080, 0 => 720, h => h };
        let key = format!("{} {most}", song.uri);
        if self.v.screen.video.as_ref().is_none_or(|v| v.0 != key) {
            // The old picture stays until the new one is there would need two decoders at a time.
            if let Some((_, r)) = self.v.screen.video.take() { r.close(ctx) }
            self.v.screen.video = Some((key, Reel::new(self.jobs.api.clone(), Source::Track(song.uri.clone(), most), ctx.time)))
        }
        let (ms, runs) = (self.audio.position_ms, self.audio.is_playing());
        self.v.screen.video.as_mut()?.1.picture(ctx, ms, runs)
    }
    pub fn video_heights(&self) -> Option<(u32, Vec<u32>)> {
        self.v.screen.video.as_ref()?.1.heights()
    }
    /// How high videos are: as fits the window, or one that was chosen.
    pub fn video_menu(&mut self, ctx: &mut Context) {
        let (at, all) = self.v.screen.heights.clone();
        let mut picked = None;
        rust_glass::widgets::popup::popup(ctx, menu_id(), at, 168., |ui| {
            if ui.add(MenuItem::new(tr("Automatic")).checked(self.extra.video_height == 0)).clicked() { picked = Some(0) }
            for h in &all {
                if ui.add(MenuItem::new(&format!("{h}p")).checked(self.extra.video_height == *h)).clicked() { picked = Some(*h) }
            }
        });
        if let Some(h) = picked {
            self.extra.video_height = h;
            self.save();
            ctx.set_popup(menu_id(), false)
        }
    }
    /// Lets a cover move, if Apple Music has a clip for it. `key` tells covers apart.
    pub fn moving_cover(&mut self, ui: &mut Ui, a: Rect, key: String, about: [&str; 3]) {
        let still = self.extra.still_covers || ui.ctx.theme.reduce_motion || ui.ctx.quality == Quality::Low;
        if still || a.width() < 120. || !ui.clip.intersects(&a) || cfg!(test) && std::env::var_os("WAVLY_SHOTS").is_none() {
            return;
        }
        let st = &mut self.v.screen;
        let Some(found) = st.clips.get(&key) else {
            let [title, artist, album] = about.map(str::to_owned);
            if !artist.is_empty() && st.asked.insert(key.clone()) {
                let j = self.jobs.clone();
                tokio::spawn(async move {
                    let clip = if title.is_empty() { film::moving_album(&j.api, &album, &artist).await } else { film::moving_cover(&j.api, &title, &artist, Some(&*album).filter(|a| !a.is_empty())).await };
                    j.send(Event::Clip(key, clip))
                });
            }
            return;
        };
        let Some(address) = found.clone() else { return };
        let side = (a.width() * ui.ctx.pixels_per_point) as u32;
        let (api, time) = (self.jobs.api.clone(), ui.ctx.time);
        let runs = self.audio.is_playing() || about[0].is_empty();
        let reel = st.covers.entry(key.clone()).or_insert_with(|| Reel::new(api, Source::Clip(address, side.min(720)), time));
        if reel.failed() {
            // Not again before Wavly starts anew.
            st.clips.insert(key, None);
            return;
        }
        let Some((id, size, since)) = reel.picture(ui.ctx, 0, runs) else { return };
        let old = ui.opacity;
        ui.opacity *= (since * 2.5).min(1.) as f32;
        if since < 0.4 { ui.ctx.request_repaint() }
        film_in(ui, a, cover_radius(a.width()), id, size, true);
        ui.opacity = old;
        ui.painter().stroke(a, cover_radius(a.width()), 1., Color::white(0.12))
    }
    /// Whether what lies over a video can go: it plays, and the pointer has not moved for a while.
    pub fn undisturbed(&mut self, ctx: &mut Context) -> bool {
        let at = ctx.input.pointer.unwrap_or_default();
        let (time, busy) = (ctx.time, ctx.input.down || !ctx.input.keys.is_empty() || !self.audio.is_playing());
        let still = self.v.screen.still.get_or_insert((at, time));
        if still.0 != at || busy {
            *still = (at, time)
        }
        let since = time - still.1;
        if since < 3. {
            ctx.request_repaint_after(Duration::from_secs_f64(3.02 - since))
        }
        since >= 3.
    }
}
/// Draws a picture into `a`: all of it, or as much as fills `a`.
pub fn film_in(ui: &mut Ui, a: Rect, radius: f32, id: ImageId, (w, h): (u32, u32), fill: bool) {
    let (kx, ky) = (a.width() / w.max(1) as f32, a.height() / h.max(1) as f32);
    let k = if fill { kx.max(ky) } else { kx.min(ky) };
    let b = Rect::from_center_size(a.center(), vec2(w as f32 * k, h as f32 * k));
    let mask = ui.painter().add_mask(a, radius, false, Default::default());
    ui.painter().with_mask(mask, |p| p.video_nv12(b, id, w, h))
}
