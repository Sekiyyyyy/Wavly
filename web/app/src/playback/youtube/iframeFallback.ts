/**
 * Hidden YouTube IFrame Player fallback for public Web deployments (e.g. Vercel).
 *
 * Cloud datacenter IPs are routinely rejected by YouTube's `/youtubei/v1/player` with
 * "Sign in to confirm you're not a bot". Falling back to the official YouTube IFrame Player
 * runs audio playback directly through the listener's own browser & residential IP with zero
 * extension and zero login required, while keeping Wavly's full player UI, queue, and lyrics synced.
 */

interface YTPlayerInstance {
  loadVideoById(opts: { videoId: string; startSeconds?: number }): void;
  cueVideoById(opts: { videoId: string; startSeconds?: number }): void;
  playVideo(): void;
  pauseVideo(): void;
  stopVideo(): void;
  seekTo(seconds: number, allowSeekAhead?: boolean): void;
  setVolume(vol0to100: number): void;
  mute(): void;
  unMute(): void;
  getCurrentTime(): number;
  getDuration(): number;
  getPlayerState(): number;
  getVideoData?: () => { title?: string; author?: string; video_id?: string };
  destroy(): void;
}

interface YTGlobal {
  Player: new (
    el: HTMLElement | string,
    opts: {
      height?: string | number;
      width?: string | number;
      videoId?: string;
      playerVars?: Record<string, string | number>;
      events?: {
        onReady?: (e: { target: YTPlayerInstance }) => void;
        onStateChange?: (e: { data: number; target: YTPlayerInstance }) => void;
        onError?: (e: { data: number }) => void;
      };
    },
  ) => YTPlayerInstance;
  PlayerState: {
    UNSTARTED: -1;
    ENDED: 0;
    PLAYING: 1;
    PAUSED: 2;
    BUFFERING: 3;
    CUED: 5;
  };
}

declare global {
  interface Window {
    YT?: YTGlobal;
    onYouTubeIframeAPIReady?: () => void;
  }
}

export interface IframeCallbacks {
  onPlaying: () => void;
  onPaused: () => void;
  onBuffering: () => void;
  onEnded: () => void;
  onDuration?: (sec: number) => void;
  onError: (message: string) => void;
}

let apiPromise: Promise<YTGlobal> | null = null;

function loadIframeApi(): Promise<YTGlobal> {
  if (typeof window === 'undefined') return Promise.reject(new Error('No window'));
  if (window.YT?.Player) return Promise.resolve(window.YT);
  apiPromise ??= new Promise<YTGlobal>((resolve, reject) => {
    const prev = window.onYouTubeIframeAPIReady;
    const timeout = window.setTimeout(() => {
      apiPromise = null;
      reject(new Error('YouTube IFrame API timed out'));
    }, 15_000);

    window.onYouTubeIframeAPIReady = () => {
      window.clearTimeout(timeout);
      prev?.();
      if (window.YT?.Player) resolve(window.YT);
      else reject(new Error('YouTube IFrame API failed to initialize'));
    };

    if (!document.querySelector('script[src="https://www.youtube.com/iframe_api"]')) {
      const script = document.createElement('script');
      script.src = 'https://www.youtube.com/iframe_api';
      script.async = true;
      script.onerror = () => {
        window.clearTimeout(timeout);
        apiPromise = null;
        reject(new Error('Failed to load YouTube IFrame API'));
      };
      document.head.appendChild(script);
    }
  });
  return apiPromise;
}

function errorLabel(code: number): string {
  switch (code) {
    case 2:
      return 'Invalid YouTube track ID.';
    case 5:
      return 'Browser cannot play this HTML5 audio stream.';
    case 100:
      return 'Track was removed or is private on YouTube.';
    case 101:
    case 150:
      return 'The owner of this track disabled web embed playback. Use Wavly Desktop (.exe) or Android/iOS app for unrestricted Direct Stream.';
    default:
      return `YouTube web player error (${code}).`;
  }
}

class YouTubeIframeController {
  private player: YTPlayerInstance | null = null;
  private readyPromise: Promise<YTPlayerInstance> | null = null;
  private active = false;
  private paused = true;
  private volume = 1;
  private muted = false;
  private lastDuration = 0;
  private lastKnownTime = 0;
  private callbacks: IframeCallbacks | null = null;
  private pendingLoad: {
    videoId: string;
    autoplay: boolean;
    resolve: (meta: { durationSec: number; title: string; author: string }) => void;
    reject: (err: Error) => void;
    timer: number;
  } | null = null;

  setCallbacks(callbacks: IframeCallbacks) {
    this.callbacks = callbacks;
  }

  private async ensurePlayer(): Promise<YTPlayerInstance> {
    if (this.player) return this.player;
    if (this.readyPromise) return this.readyPromise;

    this.readyPromise = (async () => {
      const YT = await loadIframeApi();
      let host = document.getElementById('wavly-yt-iframe-host');
      if (!host) {
        host = document.createElement('div');
        host.id = 'wavly-yt-iframe-host';
        host.setAttribute('aria-hidden', 'true');
        Object.assign(host.style, {
          position: 'fixed',
          left: '-9999px',
          top: '0px',
          width: '240px',
          height: '135px',
          opacity: '0.001',
          pointerEvents: 'none',
          overflow: 'hidden',
        });
        const target = document.createElement('div');
        host.appendChild(target);
        document.body.appendChild(host);
      }

      return await new Promise<YTPlayerInstance>((resolve, reject) => {
        const timeout = window.setTimeout(() => {
          this.readyPromise = null;
          reject(new Error('YouTube IFrame player ready timeout'));
        }, 15_000);

        const targetEl = host!.firstElementChild as HTMLElement;
        new YT.Player(targetEl, {
          height: 135,
          width: 240,
          playerVars: {
            autoplay: 0,
            controls: 0,
            disablekb: 1,
            fs: 0,
            iv_load_policy: 3,
            modestbranding: 1,
            playsinline: 1,
            rel: 0,
            origin: window.location.origin,
          },
          events: {
            onReady: (e) => {
              window.clearTimeout(timeout);
              this.player = e.target;
              this.applyVolumeNow();
              resolve(e.target);
            },
            onStateChange: (e) => this.handleStateChange(e.data, e.target),
            onError: (e) => this.handleError(e.data),
          },
        });
      });
    })();

    return this.readyPromise;
  }

  private settlePendingSuccess(p: YTPlayerInstance) {
    if (!this.pendingLoad) return;
    const pending = this.pendingLoad;
    this.pendingLoad = null;
    window.clearTimeout(pending.timer);
    const dur = p.getDuration();
    if (Number.isFinite(dur) && dur > 0) this.lastDuration = dur;
    const data = p.getVideoData?.();
    pending.resolve({
      durationSec: Math.round(this.lastDuration || 0),
      title: data?.title || '',
      author: data?.author || '',
    });
  }

  private handleStateChange(state: number, p: YTPlayerInstance) {
    if (!this.active) return;
    const dur = p.getDuration();
    if (Number.isFinite(dur) && dur > 0 && Math.abs(dur - this.lastDuration) > 0.5) {
      this.lastDuration = dur;
      this.callbacks?.onDuration?.(dur);
    }

    if (state === 1) {
      // PLAYING
      this.paused = false;
      this.settlePendingSuccess(p);
      this.callbacks?.onPlaying();
    } else if (state === 2) {
      // PAUSED
      this.paused = true;
      if (this.pendingLoad && !this.pendingLoad.autoplay) {
        this.settlePendingSuccess(p);
      }
      this.callbacks?.onPaused();
    } else if (state === 3) {
      // BUFFERING
      this.callbacks?.onBuffering();
    } else if (state === 5) {
      // CUED
      if (this.pendingLoad && !this.pendingLoad.autoplay) {
        this.paused = true;
        this.settlePendingSuccess(p);
      }
    } else if (state === 0) {
      // ENDED
      this.paused = true;
      this.callbacks?.onEnded();
    }
  }

  private handleError(code: number) {
    if (!this.active) return;
    const msg = errorLabel(code);
    if (this.pendingLoad) {
      const pending = this.pendingLoad;
      this.pendingLoad = null;
      window.clearTimeout(pending.timer);
      pending.reject(new Error(msg));
      return;
    }
    this.paused = true;
    this.callbacks?.onError(msg);
  }

  private applyVolumeNow() {
    if (!this.player) return;
    try {
      if (this.muted || this.volume <= 0) {
        this.player.mute();
      } else {
        this.player.unMute();
        this.player.setVolume(Math.round(Math.min(1, Math.max(0, this.volume)) * 100));
      }
    } catch {
      // Ignore while initializing
    }
  }

  async load(
    videoId: string,
    { startSec = 0, autoplay = true } = {},
  ): Promise<{ durationSec: number; title: string; author: string }> {
    const p = await this.ensurePlayer();
    if (this.pendingLoad) {
      window.clearTimeout(this.pendingLoad.timer);
      this.pendingLoad = null;
    }

    this.active = true;
    this.paused = !autoplay;
    this.lastDuration = 0;
    this.lastKnownTime = startSec;
    this.applyVolumeNow();

    return await new Promise((resolve, reject) => {
      const timer = window.setTimeout(() => {
        if (!this.pendingLoad) return;
        this.pendingLoad = null;
        // Even if browser autoplay blocked initial start, resolve paused so user can press Play.
        const dur = p.getDuration();
        if (Number.isFinite(dur) && dur > 0) this.lastDuration = dur;
        this.paused = true;
        resolve({ durationSec: Math.round(this.lastDuration || 0), title: '', author: '' });
      }, 12_000);

      this.pendingLoad = { videoId, autoplay, resolve, reject, timer };
      if (autoplay) {
        p.loadVideoById({ videoId, startSeconds: startSec });
      } else {
        p.cueVideoById({ videoId, startSeconds: startSec });
      }
    });
  }

  play() {
    if (!this.active || !this.player) return;
    this.paused = false;
    this.applyVolumeNow();
    try {
      this.player.playVideo();
    } catch {
      // Ignore
    }
  }

  pause() {
    if (!this.active || !this.player) return;
    this.paused = true;
    try {
      this.player.pauseVideo();
    } catch {
      // Ignore
    }
  }

  stop() {
    if (this.pendingLoad) {
      window.clearTimeout(this.pendingLoad.timer);
      this.pendingLoad = null;
    }
    this.active = false;
    this.paused = true;
    this.lastDuration = 0;
    this.lastKnownTime = 0;
    try {
      this.player?.stopVideo();
    } catch {
      // Ignore
    }
  }

  seek(seconds: number) {
    if (!this.active || !this.player) return;
    const clamped = Math.max(0, this.lastDuration > 0 ? Math.min(seconds, this.lastDuration) : seconds);
    this.lastKnownTime = clamped;
    try {
      this.player.seekTo(clamped, true);
    } catch {
      // Ignore
    }
  }

  setVolume(volume: number, muted: boolean) {
    this.volume = volume;
    this.muted = muted;
    this.applyVolumeNow();
  }

  getCurrentTime(): number {
    if (!this.active || !this.player) return 0;
    try {
      const t = this.player.getCurrentTime();
      if (Number.isFinite(t) && t >= 0) {
        this.lastKnownTime = t;
        return t;
      }
    } catch {
      // Ignore
    }
    return this.lastKnownTime;
  }

  getDuration(): number {
    if (!this.active || !this.player) return 0;
    try {
      const d = this.player.getDuration();
      if (Number.isFinite(d) && d > 0) {
        this.lastDuration = d;
        return d;
      }
    } catch {
      // Ignore
    }
    return this.lastDuration;
  }

  isPaused(): boolean {
    return !this.active || this.paused;
  }

  isActive(): boolean {
    return this.active;
  }
}

export const youtubeIframe = new YouTubeIframeController();
