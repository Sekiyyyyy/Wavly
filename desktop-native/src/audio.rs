use crate::innertube;
use crate::storage::audio_cache_dir;
use futures_util::StreamExt;
use rodio::{Decoder, OutputStream, Sink};
use std::fs::{self, File};
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum AudioStatus {
    Idle,
    Loading(String),
    Playing { video_id: String, duration_sec: f64 },
    Paused { video_id: String, duration_sec: f64 },
    Ended(String),
    Error(String),
}

enum EngineCmd {
    PlayFile {
        video_id: String,
        path: PathBuf,
        duration_sec: f64,
    },
    Pause,
    Resume,
    Seek(f64),
    SetVolume(f32),
    Stop,
}

#[derive(Clone)]
pub struct AudioEngine {
    cmd_tx: mpsc::Sender<EngineCmd>,
    status: Arc<Mutex<AudioStatus>>,
    position_ms: Arc<AtomicU64>,
    duration_ms: Arc<AtomicU64>,
    is_playing: Arc<AtomicBool>,
    volume: Arc<Mutex<f32>>,
    load_seq: Arc<AtomicU64>,
}

impl AudioEngine {
    pub fn new() -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<EngineCmd>();
        let status = Arc::new(Mutex::new(AudioStatus::Idle));
        let position_ms = Arc::new(AtomicU64::new(0));
        let duration_ms = Arc::new(AtomicU64::new(0));
        let is_playing = Arc::new(AtomicBool::new(false));
        let volume = Arc::new(Mutex::new(0.85f32));
        let load_seq = Arc::new(AtomicU64::new(0));

        let status_bg = status.clone();
        let pos_bg = position_ms.clone();
        let dur_bg = duration_ms.clone();
        let playing_bg = is_playing.clone();
        let vol_bg = volume.clone();

        std::thread::Builder::new()
            .name("wavly-audio".to_string())
            .spawn(move || {
                let output = OutputStream::try_default().ok();
                let mut sink: Option<Sink> = None;
                let mut current_vid: Option<String> = None;
                let mut current_dur: f64 = 0.0;
                let mut current_paused = false;

                loop {
                    while let Ok(cmd) = cmd_rx.try_recv() {
                        match cmd {
                            EngineCmd::PlayFile {
                                video_id,
                                path,
                                duration_sec,
                            } => {
                                if let Some(s) = sink.take() {
                                    s.stop();
                                }
                                let Some((_, ref handle)) = output else {
                                    *status_bg.lock().unwrap() =
                                        AudioStatus::Error("No audio output device available".into());
                                    playing_bg.store(false, Ordering::Relaxed);
                                    continue;
                                };
                                match File::open(&path)
                                    .map_err(|e| e.to_string())
                                    .and_then(|f| Decoder::new(BufReader::new(f)).map_err(|e| e.to_string()))
                                {
                                    Ok(source) => {
                                        let vol = *vol_bg.lock().unwrap();
                                        match Sink::try_new(handle) {
                                            Ok(new_sink) => {
                                                new_sink.set_volume(vol);
                                                new_sink.append(source);
                                                new_sink.play();
                                                current_vid = Some(video_id.clone());
                                                current_dur = duration_sec;
                                                current_paused = false;
                                                pos_bg.store(0, Ordering::Relaxed);
                                                dur_bg.store((duration_sec * 1000.0) as u64, Ordering::Relaxed);
                                                playing_bg.store(true, Ordering::Relaxed);
                                                *status_bg.lock().unwrap() = AudioStatus::Playing {
                                                    video_id,
                                                    duration_sec,
                                                };
                                                sink = Some(new_sink);
                                            }
                                            Err(e) => {
                                                *status_bg.lock().unwrap() =
                                                    AudioStatus::Error(format!("Audio sink error: {e}"));
                                                playing_bg.store(false, Ordering::Relaxed);
                                            }
                                        }
                                    }
                                    Err(e) => {
                                        *status_bg.lock().unwrap() =
                                            AudioStatus::Error(format!("Audio decode error: {e}"));
                                        playing_bg.store(false, Ordering::Relaxed);
                                    }
                                }
                            }
                            EngineCmd::Pause => {
                                if let Some(ref s) = sink {
                                    s.pause();
                                    current_paused = true;
                                    playing_bg.store(false, Ordering::Relaxed);
                                    if let Some(ref vid) = current_vid {
                                        *status_bg.lock().unwrap() = AudioStatus::Paused {
                                            video_id: vid.clone(),
                                            duration_sec: current_dur,
                                        };
                                    }
                                }
                            }
                            EngineCmd::Resume => {
                                if let Some(ref s) = sink {
                                    s.play();
                                    current_paused = false;
                                    playing_bg.store(true, Ordering::Relaxed);
                                    if let Some(ref vid) = current_vid {
                                        *status_bg.lock().unwrap() = AudioStatus::Playing {
                                            video_id: vid.clone(),
                                            duration_sec: current_dur,
                                        };
                                    }
                                }
                            }
                            EngineCmd::Seek(secs) => {
                                if let Some(ref s) = sink {
                                    let target = Duration::from_secs_f64(secs.max(0.0));
                                    if s.try_seek(target).is_ok() {
                                        pos_bg.store(target.as_millis() as u64, Ordering::Relaxed);
                                    }
                                }
                            }
                            EngineCmd::SetVolume(v) => {
                                let clamped = v.clamp(0.0, 1.0);
                                *vol_bg.lock().unwrap() = clamped;
                                if let Some(ref s) = sink {
                                    s.set_volume(clamped);
                                }
                            }
                            EngineCmd::Stop => {
                                if let Some(s) = sink.take() {
                                    s.stop();
                                }
                                current_vid = None;
                                current_paused = false;
                                pos_bg.store(0, Ordering::Relaxed);
                                playing_bg.store(false, Ordering::Relaxed);
                                *status_bg.lock().unwrap() = AudioStatus::Idle;
                            }
                        }
                    }

                    if let Some(ref s) = sink {
                        if s.empty() {
                            if let Some(finished_vid) = current_vid.take() {
                                playing_bg.store(false, Ordering::Relaxed);
                                *status_bg.lock().unwrap() = AudioStatus::Ended(finished_vid);
                            }
                            sink = None;
                        } else if !current_paused {
                            let ms = s.get_pos().as_millis() as u64;
                            pos_bg.store(ms, Ordering::Relaxed);
                        }
                    }

                    std::thread::sleep(Duration::from_millis(80));
                }
            })
            .expect("failed to spawn wavly audio thread");

        Self {
            cmd_tx,
            status,
            position_ms,
            duration_ms,
            is_playing,
            volume,
            load_seq,
        }
    }

    pub fn play_video(
        &self,
        rt: &tokio::runtime::Handle,
        http: reqwest::Client,
        video_id: String,
        hint_duration: Option<f64>,
        repaint_ctx: egui::Context,
    ) {
        let seq = self.load_seq.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.cmd_tx.send(EngineCmd::Stop);
        *self.status.lock().unwrap() = AudioStatus::Loading(video_id.clone());
        self.position_ms.store(0, Ordering::Relaxed);
        self.duration_ms
            .store((hint_duration.unwrap_or(0.0) * 1000.0) as u64, Ordering::Relaxed);
        self.is_playing.store(false, Ordering::Relaxed);
        repaint_ctx.request_repaint();

        let engine = self.clone();
        rt.spawn(async move {
            let cache_path = audio_cache_dir().join(format!("{video_id}.m4a"));

            // Reuse warm temp track file if already downloaded during this session.
            let existing_ok = fs::metadata(&cache_path)
                .map(|m| m.len() > 32_768)
                .unwrap_or(false);

            let resolved_dur = if existing_ok {
                hint_duration.unwrap_or(0.0)
            } else {
                let resolved = match innertube::resolve_audio_stream(&http, &video_id).await {
                    Ok(r) => r,
                    Err(err) => {
                        if engine.load_seq.load(Ordering::SeqCst) == seq {
                            *engine.status.lock().unwrap() = AudioStatus::Error(err);
                            repaint_ctx.request_repaint();
                        }
                        return;
                    }
                };
                if engine.load_seq.load(Ordering::SeqCst) != seq {
                    return;
                }

                // Stream directly to disk temp file in small chunks (0 MB RAM audio buffer!).
                let tmp_path = cache_path.with_extension("m4a.part");
                let download_res: Result<(), String> = async {
                    let res = http
                        .get(&resolved.url)
                        .header("user-agent", &resolved.user_agent)
                        .header("range", "bytes=0-")
                        .send()
                        .await
                        .map_err(|e| format!("Stream download error: {e}"))?;
                    if !res.status().is_success() {
                        return Err(format!("Stream HTTP {}", res.status().as_u16()));
                    }
                    let mut file = tokio::fs::File::create(&tmp_path)
                        .await
                        .map_err(|e| e.to_string())?;
                    let mut stream = res.bytes_stream();
                    while let Some(chunk) = stream.next().await {
                        if engine.load_seq.load(Ordering::SeqCst) != seq {
                            let _ = tokio::fs::remove_file(&tmp_path).await;
                            return Err("cancelled".into());
                        }
                        let bytes = chunk.map_err(|e| e.to_string())?;
                        file.write_all(&bytes).await.map_err(|e| e.to_string())?;
                    }
                    file.flush().await.map_err(|e| e.to_string())?;
                    drop(file);
                    let _ = tokio::fs::rename(&tmp_path, &cache_path).await;
                    prune_temp_audio_cache(&cache_path);
                    Ok(())
                }
                .await;

                if let Err(err) = download_res {
                    if err != "cancelled" && engine.load_seq.load(Ordering::SeqCst) == seq {
                        *engine.status.lock().unwrap() = AudioStatus::Error(err);
                        repaint_ctx.request_repaint();
                    }
                    return;
                }
                resolved.duration_sec.or(hint_duration).unwrap_or(0.0)
            };

            if engine.load_seq.load(Ordering::SeqCst) != seq {
                return;
            }
            let _ = engine.cmd_tx.send(EngineCmd::PlayFile {
                video_id,
                path: cache_path,
                duration_sec: resolved_dur,
            });
            repaint_ctx.request_repaint();
        });
    }

    pub fn pause(&self) {
        let _ = self.cmd_tx.send(EngineCmd::Pause);
    }

    pub fn resume(&self) {
        let _ = self.cmd_tx.send(EngineCmd::Resume);
    }

    pub fn seek(&self, secs: f64) {
        let _ = self.cmd_tx.send(EngineCmd::Seek(secs));
    }

    pub fn set_volume(&self, v: f32) {
        let _ = self.cmd_tx.send(EngineCmd::SetVolume(v));
    }

    pub fn stop(&self) {
        self.load_seq.fetch_add(1, Ordering::SeqCst);
        let _ = self.cmd_tx.send(EngineCmd::Stop);
    }

    pub fn status(&self) -> AudioStatus {
        self.status.lock().unwrap().clone()
    }

    pub fn position_sec(&self) -> f64 {
        self.position_ms.load(Ordering::Relaxed) as f64 / 1000.0
    }

    pub fn duration_sec(&self) -> f64 {
        self.duration_ms.load(Ordering::Relaxed) as f64 / 1000.0
    }

    pub fn is_playing(&self) -> bool {
        self.is_playing.load(Ordering::Relaxed)
    }

    pub fn volume(&self) -> f32 {
        *self.volume.lock().unwrap()
    }
}

/// Keep at most 4 recent temp audio files (~12 MB disk) so temp storage never grows unbounded.
fn prune_temp_audio_cache(keep: &PathBuf) {
    let Ok(entries) = fs::read_dir(audio_cache_dir()) else {
        return;
    };
    let mut files: Vec<(PathBuf, std::time::SystemTime)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p == *keep {
                return None;
            }
            let m = e.metadata().ok()?.modified().ok()?;
            Some((p, m))
        })
        .collect();
    files.sort_by(|a, b| b.1.cmp(&a.1));
    for (old, _) in files.into_iter().skip(3) {
        let _ = fs::remove_file(old);
    }
}
