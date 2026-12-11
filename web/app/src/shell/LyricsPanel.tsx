// Registers <am-lyrics>.
import '@uimaxbai/am-lyrics/am-lyrics.js';
import { ArrowDown, Check, ChevronDown, Languages, Loader2, Minus, Settings2 } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { useCanvas } from '@/data/spotify/canvas';
import { Menu, MenuHeader, MenuItem, MenuSeparator } from '@/components/Menu';
import { LyricClock } from '@/lyrics/clock';
import type { SourceState } from '@/lyrics/repository';
import { enabledSources, useLyricsSettings } from '@/lyrics/settings';
import { sourceById, type LyricsSourceId } from '@/lyrics/sources';
import { translateTtmlToIndonesian, type TranslationOutcome } from '@/lyrics/translate';
import { useLyrics, useLyricsUi } from '@/lyrics/useLyrics';
import { getAudio, getPlayhead, isIframePlayback, usePlayer } from '@/state/player';
import { LyricsSettings } from './LyricsSettings';

type AmLyricsElement = HTMLElement & {
  currentTime: number;
  ttml?: string;
  showTranslation?: boolean;
  noAutoAlternates?: boolean;
  interpolate: boolean;
  autoScroll: boolean;
  highlightColor: string;
  fontFamily?: string;
  updateComplete?: Promise<unknown>;
  isUserScrolling?: boolean;
  isProgrammaticScroll?: boolean;
  userScrollTimeoutId?: number;
  setUserScrolling?: (value: boolean) => void;
  _handleActiveLineScroll?: (forceScroll?: boolean) => void;
  fetchLyrics?: () => Promise<void> | void;
  _onTimeChanged?: (oldTime: number, newTime: number) => void;
};

const AUTO_RETURN_IDLE_MS = 3200;

/**
 * am-lyrics' own footer offers to fetch from its own providers; ours decide.
 * We also hide am-lyrics' internal English-only translation toggle because Wavly
 * provides automatic Indonesian translation controlled directly from the header.
 */
const HIDE_FOOTER =
  '.lyrics-footer { visibility: hidden !important; pointer-events: none !important; }' +
  ' button[aria-label="Toggle translation"] { display: none !important; }';

/** Make Indonesian translation subtitles crisp and readable beneath every lyric line. */
const TRANSLATION_STYLE =
  '.lyrics-translation-container { opacity: 0.72; font-weight: 500; letter-spacing: -0.005em; margin-top: 3px; }';

/** The phone's lyric typeface (@font-face in styles/global.css), then the app's. */
const LYRIC_FONT = "'Wavly SF Pro Display', 'DM Sans', system-ui, sans-serif";

let lyricFont: Promise<void> | null = null;
let lyricFontLoaded = false;

function loadLyricFont(): Promise<void> {
  lyricFont ??= Promise.race([
    Promise.all([document.fonts.load(`700 28px ${LYRIC_FONT}`), document.fonts.load(`400 28px ${LYRIC_FONT}`)]),
    new Promise((resolve) => setTimeout(resolve, 1500)),
  ])
    .catch(() => undefined)
    .then(() => {
      lyricFontLoaded = true;
    });
  return lyricFont;
}

function useLyricFont(): boolean {
  const [ready, setReady] = useState(lyricFontLoaded);
  useEffect(() => {
    if (!ready) void loadLyricFont().then(() => setReady(true));
  }, [ready]);
  return ready;
}

const FAR_LINES =
  '.lyrics-line:not(.active):not(.pre-active):not(.lyrics-activest):not(.post-active-line):not(.next-active-line)' +
  ':not(.prev-2):not(.prev-3):not(.next-2):not(.next-3):not(.lyrics-gap) { opacity: 0.46; }';

const FULL_SIZE =
  ':host([data-full]) .lyrics-container { --lyplus-font-size-base: var(--wavly-lyric-size, 34px);' +
  ' --am-lyrics-line-height: 1.2; --am-lyrics-line-spacing: calc(var(--wavly-lyric-size, 34px) * 0.7);' +
  ' --lyrics-scroll-padding-top: 30%; --am-lyrics-inline-padding: 0px; }';

/**
 * am-lyrics fed our TTML (optionally enriched with Indonesian `<translation>` nodes)
 * and a steered clock.
 */
function LyricsView({ ttml, showTranslation, full }: { ttml: string; showTranslation: boolean; full: boolean }) {
  const host = useRef<HTMLDivElement>(null);
  const element = useRef<AmLyricsElement | null>(null);
  const scrollerRef = useRef<HTMLElement | null>(null);
  const returnTimerRef = useRef<number | null>(null);
  const pointerInteractingRef = useRef(false);
  const programmaticGuardUntilRef = useRef(0);
  const [userScrolledAway, setUserScrolledAway] = useState(false);

  const deck = usePlayer((s) => s.deck);
  const mixing = usePlayer((s) => s.mixing);
  const videoId = usePlayer((s) => s.nowPlaying?.videoId);

  const returnToActiveLine = useCallback(() => {
    if (returnTimerRef.current !== null) {
      window.clearTimeout(returnTimerRef.current);
      returnTimerRef.current = null;
    }
    setUserScrolledAway(false);

    const el = element.current;
    const scroller = scrollerRef.current;
    if (!el) return;

    programmaticGuardUntilRef.current = performance.now() + 900;
    if (el.userScrollTimeoutId) {
      window.clearTimeout(el.userScrollTimeoutId);
      el.userScrollTimeoutId = undefined;
    }
    el.setUserScrolling?.(false);

    const prevTop = scroller?.scrollTop ?? 0;
    el._handleActiveLineScroll?.(true);

    // Fallback: if `<am-lyrics>` is between lines (gap) or paused so `_handleActiveLineScroll(true)`
    // didn't move the viewport back to the active line, smoothly scroll the active line into view.
    if (scroller) {
      window.requestAnimationFrame(() => {
        if (!scrollerRef.current) return;
        const activeLine = scroller.querySelector<HTMLElement>(
          '.lyrics-line.lyrics-activest, .lyrics-line.active, .lyrics-line.pre-active',
        );
        if (!activeLine) return;
        const desiredTop = Math.max(0, activeLine.offsetTop - Math.round(scroller.clientHeight * 0.3));
        const moved = Math.abs(scroller.scrollTop - prevTop) > 4;
        if (!moved && Math.abs(scroller.scrollTop - desiredTop) > 24) {
          programmaticGuardUntilRef.current = performance.now() + 750;
          scroller.scrollTo({ top: desiredTop, behavior: 'smooth' });
        }
      });
    }
  }, []);

  useEffect(() => {
    const el = document.createElement('am-lyrics') as AmLyricsElement;
    el.ttml = ttml;
    el.showTranslation = showTranslation;
    el.noAutoAlternates = true;
    el.interpolate = true;
    el.autoScroll = true;
    el.highlightColor = '#ffffff';
    el.fontFamily = LYRIC_FONT;
    el.className = 'block min-h-0 flex-1 overflow-hidden [--am-lyrics-highlight-color:#fff]';
    el.toggleAttribute('data-full', full);
    const onLineClick = (event: Event) => {
      const timestamp = (event as CustomEvent<{ timestamp: number }>).detail?.timestamp;
      if (typeof timestamp === 'number') {
        if (returnTimerRef.current !== null) {
          window.clearTimeout(returnTimerRef.current);
          returnTimerRef.current = null;
        }
        setUserScrolledAway(false);
        programmaticGuardUntilRef.current = performance.now() + 900;
        usePlayer.getState().seek(timestamp / 1000);
      }
    };
    el.addEventListener('line-click', onLineClick);
    host.current?.append(el);
    element.current = el;
    const unmounted = new AbortController();

    const scheduleAutoReturn = () => {
      if (unmounted.signal.aborted) return;
      if (performance.now() < programmaticGuardUntilRef.current) return;
      setUserScrolledAway(true);
      if (returnTimerRef.current !== null) {
        window.clearTimeout(returnTimerRef.current);
      }
      returnTimerRef.current = window.setTimeout(() => {
        returnTimerRef.current = null;
        if (!unmounted.signal.aborted) {
          returnToActiveLine();
        }
      }, AUTO_RETURN_IDLE_MS);
    };

    void Promise.resolve(el.updateComplete).then(() => {
      const root = el.shadowRoot;
      if (!root) return;
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(HIDE_FOOTER + TRANSLATION_STYLE + FAR_LINES + FULL_SIZE);
      root.adoptedStyleSheets = [...root.adoptedStyleSheets, sheet];
      const scroller = root.querySelector<HTMLElement>('.lyrics-container');
      scrollerRef.current = scroller;
      const target = host.current;
      if (!scroller) return;

      const onManualGesture = () => {
        scheduleAutoReturn();
      };
      const onPointerDown = () => {
        pointerInteractingRef.current = true;
      };
      const onPointerUp = () => {
        pointerInteractingRef.current = false;
      };
      const onScroll = () => {
        if (full && target) {
          target.style.setProperty('--lyrics-top-fade', `${Math.min(scroller.scrollTop, 80)}px`);
        }
        // Catch scrollbar drags & keyboard scroll that don't fire wheel/touchmove.
        if (
          pointerInteractingRef.current ||
          (!el.isProgrammaticScroll && performance.now() >= programmaticGuardUntilRef.current && el.isUserScrolling)
        ) {
          scheduleAutoReturn();
        }
      };

      if (full && target) {
        target.style.setProperty('--lyrics-top-fade', `${Math.min(scroller.scrollTop, 80)}px`);
      }
      scroller.addEventListener('wheel', onManualGesture, { passive: true, signal: unmounted.signal });
      scroller.addEventListener('touchmove', onManualGesture, { passive: true, signal: unmounted.signal });
      scroller.addEventListener('pointerdown', onPointerDown, { passive: true, signal: unmounted.signal });
      window.addEventListener('pointerup', onPointerUp, { passive: true, signal: unmounted.signal });
      scroller.addEventListener('scroll', onScroll, { passive: true, signal: unmounted.signal });
    });
    return () => {
      unmounted.abort();
      if (returnTimerRef.current !== null) {
        window.clearTimeout(returnTimerRef.current);
        returnTimerRef.current = null;
      }
      el.removeEventListener('line-click', onLineClick);
      el.remove();
      element.current = null;
      scrollerRef.current = null;
    };
    // Mounted once; updates to TTML and translation toggle are synced below.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    setUserScrolledAway(false);
    if (returnTimerRef.current !== null) {
      window.clearTimeout(returnTimerRef.current);
      returnTimerRef.current = null;
    }
  }, [videoId]);

  useEffect(() => {
    const el = element.current;
    if (!el) return;
    const ttmlChanged = el.ttml !== ttml;
    if (ttmlChanged) {
      el.ttml = ttml;
    }
    el.showTranslation = showTranslation;
    el.noAutoAlternates = true;
    // CRITICAL: `@uimaxbai/am-lyrics` skips `this.fetchLyrics()` inside `updated()` whenever
    // `currentTime` changes in the same animation frame! Explicitly re-parse TTML whenever
    // `ttml` changes (e.g., when async Google Translate finishes injecting Indonesian subtitles).
    if (ttmlChanged) {
      programmaticGuardUntilRef.current = performance.now() + 900;
      void Promise.resolve(el.fetchLyrics?.()).then(() => {
        if (element.current === el) {
          el.showTranslation = showTranslation;
          const t = el.currentTime;
          el._onTimeChanged?.(t, t);
          el._handleActiveLineScroll?.(true);
        }
      });
    }
  }, [ttml, showTranslation]);

  useEffect(() => {
    const audio = getAudio();
    const iframeMode = isIframePlayback();
    const el = element.current;
    if ((!audio && !iframeMode) || !el) return;
    if (mixing || iframeMode) {
      const start = getPlayhead()?.sec ?? audio?.currentTime ?? 0;
      const clock = new LyricClock(start * 1000);
      let discontinuity = 0;
      let last = start;
      let frame = 0;
      const tick = () => {
        frame = 0;
        if (document.hidden) return;
        const now = performance.now();
        const head = getPlayhead();
        const sec = head?.sec ?? last;
        if (sec < last - 0.15 || sec > last + 1) discontinuity++;
        last = sec;
        if (head?.paused) {
          clock.hold(Math.trunc(sec * 1000), now);
          el.currentTime = Math.trunc(sec * 1000);
        } else {
          el.currentTime = clock.frame(now, Math.trunc(sec * 1000), now, discontinuity);
        }
        frame = requestAnimationFrame(tick);
      };
      const onVis = () => {
        if (document.hidden) {
          cancelAnimationFrame(frame);
          frame = 0;
        } else if (!frame) {
          clock.restart();
          frame = requestAnimationFrame(tick);
        }
      };
      document.addEventListener('visibilitychange', onVis);
      if (!document.hidden) frame = requestAnimationFrame(tick);
      return () => {
        cancelAnimationFrame(frame);
        document.removeEventListener('visibilitychange', onVis);
      };
    }
    if (!audio) return;
    const clock = new LyricClock(audio.currentTime * 1000);
    let discontinuity = 0;
    let frame = 0;
    const tick = () => {
      frame = 0;
      if (document.hidden) return;
      const now = performance.now();
      el.currentTime = clock.frame(now, Math.trunc(audio.currentTime * 1000), now, discontinuity);
      frame = requestAnimationFrame(tick);
    };
    const hold = () => {
      cancelAnimationFrame(frame);
      frame = 0;
      const ms = audio.currentTime * 1000;
      clock.hold(ms, performance.now());
      el.currentTime = ms;
    };
    const resume = () => {
      cancelAnimationFrame(frame);
      frame = 0;
      clock.restart();
      if (!document.hidden) frame = requestAnimationFrame(tick);
    };
    const onSeeking = () => {
      discontinuity++;
      if (audio.paused) hold();
    };
    const onVis = () => {
      if (document.hidden) {
        cancelAnimationFrame(frame);
        frame = 0;
      } else if (!audio.paused) {
        resume();
      }
    };
    document.addEventListener('visibilitychange', onVis);
    audio.addEventListener('seeking', onSeeking);
    audio.addEventListener('seeked', onSeeking);
    audio.addEventListener('pause', hold);
    audio.addEventListener('play', resume);
    if (audio.paused) hold();
    else resume();
    return () => {
      cancelAnimationFrame(frame);
      document.removeEventListener('visibilitychange', onVis);
      audio.removeEventListener('seeking', onSeeking);
      audio.removeEventListener('seeked', onSeeking);
      audio.removeEventListener('pause', hold);
      audio.removeEventListener('play', resume);
    };
  }, [deck, videoId, ttml, mixing]);

  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      <div
        ref={host}
        className={
          full
            ? 'flex min-h-0 flex-1 [mask-image:linear-gradient(180deg,transparent,#000_var(--lyrics-top-fade,0px),#000_50%,transparent)]'
            : 'flex min-h-0 flex-1'
        }
      />
      {userScrolledAway && (
        <div className="pointer-events-none absolute inset-x-0 bottom-5 z-20 flex justify-center">
          <button
            type="button"
            onClick={returnToActiveLine}
            className="pointer-events-auto inline-flex items-center gap-1.5 rounded-pill border border-white/15 bg-black/65 px-3.5 py-1.5 type-caption-1 font-semibold text-white shadow-[0_8px_28px_rgba(0,0,0,0.45)] backdrop-blur-xl transition-transform hover:scale-[1.03] hover:bg-black/80 active:scale-[0.98]"
          >
            <ArrowDown size={13} className="text-tint" />
            <span>Kembali ke lirik aktif</span>
          </button>
        </div>
      )}
    </div>
  );
}

const NO_STATES: Partial<Record<LyricsSourceId, SourceState>> = {};

/** Header bar: provider picker, Indonesian translation toggle, and lyric settings. */
function ProviderPicker({
  current,
  full,
  translating,
  translationState,
}: {
  current: LyricsSourceId | null;
  full: boolean;
  translating: boolean;
  translationState: TranslationOutcome | null;
}) {
  const videoId = usePlayer((s) => s.nowPlaying?.videoId ?? '');
  const states = useLyricsUi((s) => s.states[videoId]) ?? NO_STATES;
  const picked = useLyricsUi((s) => s.picked[videoId]);
  const pick = useLyricsUi((s) => s.pick);
  const autoTranslateId = useLyricsSettings((s) => s.autoTranslateId);
  const setAutoTranslateId = useLyricsSettings((s) => s.setAutoTranslateId);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const [settings, setSettings] = useState(false);
  const close = useCallback(() => setAnchor(null), []);
  const label = current ? sourceById(current)?.label : 'Lyrics';

  const langTag =
    translationState?.translated && translationState.detectedLanguage
      ? `${translationState.detectedLanguage.toUpperCase()} → ID`
      : translationState?.isIndonesian
        ? 'ID'
        : 'ID';

  return (
    <div
      className={
        full
          ? 'flex items-center justify-between pb-1 opacity-75 transition-opacity duration-200 group-hover/panel:opacity-100 focus-within:opacity-100'
          : 'flex items-center justify-between px-4 pt-4 pb-1'
      }
    >
      <button
        className="inline-flex items-center gap-1 rounded-[8px] px-2 py-1 type-callout-emphasized text-secondary hover:bg-quinary"
        aria-haspopup="menu"
        onClick={(e) => setAnchor(e.currentTarget)}
      >
        <span>{label}</span>
        <ChevronDown size={14} />
      </button>

      <div className="flex items-center gap-1">
        <button
          type="button"
          className={`inline-flex h-7 items-center gap-1.5 rounded-pill px-2.5 type-caption-1 font-semibold transition-colors ${
            autoTranslateId
              ? 'bg-quaternary text-primary'
              : 'text-secondary hover:bg-quinary hover:text-primary'
          }`}
          aria-pressed={autoTranslateId}
          aria-label={autoTranslateId ? 'Disable Indonesian lyric translation' : 'Translate lyrics to Indonesian'}
          title={
            translationState?.isIndonesian
              ? 'Lyrics are already in Indonesian'
              : autoTranslateId
                ? 'Auto-translate to Indonesian (ON)'
                : 'Auto-translate to Indonesian (OFF)'
          }
          onClick={() => setAutoTranslateId(!autoTranslateId)}
        >
          {translating ? <Loader2 size={13} className="animate-spin" /> : <Languages size={13} />}
          <span>{langTag}</span>
        </button>

        <button
          className="grid size-7 place-items-center rounded-[8px] text-secondary hover:bg-quinary"
          aria-label="Lyric settings"
          onClick={() => setSettings(true)}
        >
          <Settings2 size={16} />
        </button>
      </div>

      {anchor && (
        <Menu anchor={anchor} placement="below-end" onClose={close} label="Lyrics provider">
          <MenuItem checked={!picked} onSelect={() => (close(), pick(videoId, null))}>
            Best available
          </MenuItem>
          <MenuSeparator />
          <MenuHeader>Providers</MenuHeader>
          {enabledSources().map((id) => {
            const state = states[id];
            return (
              <MenuItem
                key={id}
                checked={picked === id}
                trailing={
                  state === 'pending' ? (
                    <Loader2 size={13} className="animate-spin" />
                  ) : state === 'found' ? (
                    <Check size={13} />
                  ) : state === 'missing' ? (
                    <Minus size={13} />
                  ) : undefined
                }
                onSelect={() => (close(), pick(videoId, id))}
              >
                {sourceById(id)?.label}
              </MenuItem>
            );
          })}
          <MenuSeparator />
          <MenuItem onSelect={() => (close(), setSettings(true))}>Lyric Settings…</MenuItem>
        </Menu>
      )}
      {settings && <LyricsSettings onClose={() => setSettings(false)} />}
    </div>
  );
}

function CanvasBackdrop({ url }: { url: string }) {
  const video = useRef<HTMLVideoElement>(null);
  const [ready, setReady] = useState(false);
  const playing = usePlayer((s) => s.status === 'playing' || s.status === 'buffering');
  useEffect(() => setReady(false), [url]);
  useEffect(() => {
    const el = video.current;
    if (!el || !ready) return;
    if (playing) void el.play().catch(() => undefined);
    else el.pause();
  }, [playing, ready]);
  return (
    <video
      ref={video}
      key={url}
      className="absolute top-[-5%] left-[-5%] -z-1 size-[27.5%] origin-[0_0] scale-400 object-cover opacity-0 blur-[3px] transition-opacity duration-600 [mask-image:linear-gradient(to_bottom,rgb(0_0_0/1),rgb(0_0_0/0.85))] data-ready:opacity-85"
      data-ready={ready || undefined}
      src={url}
      muted
      loop
      playsInline
      preload="auto"
      aria-hidden="true"
      onCanPlay={() => setReady(true)}
      onError={() => setReady(false)}
    />
  );
}

const panel = 'group/panel relative isolate flex min-h-0 flex-1 flex-col overflow-hidden';
const fullSizes =
  '[--wavly-lyric-size:26px] min-[980px]:[--wavly-lyric-size:30px] min-[1320px]:[--wavly-lyric-size:36px] min-[1680px]:[--wavly-lyric-size:42px]';

/**
 * The lyrics panel (side panel + full-screen cinema view) with automatic Indonesian
 * translation for any non-Indonesian song.
 */
export function LyricsPanel({ variant = 'panel' }: { variant?: 'panel' | 'full' }) {
  const lyrics = useLyrics();
  const hasTrack = usePlayer((s) => s.nowPlaying !== null);
  const videoId = usePlayer((s) => s.nowPlaying?.videoId ?? '');
  const picked = useLyricsUi((s) => s.picked[videoId]);
  const autoTranslateId = useLyricsSettings((s) => s.autoTranslateId);
  const canvas = useCanvas();
  const fontReady = useLyricFont();
  const result = lyrics.data;
  const full = variant === 'full';

  const [translationState, setTranslationState] = useState<{
    sourceTtml: string;
    outcome: TranslationOutcome;
  } | null>(null);
  const [translating, setTranslating] = useState(false);

  const rawTtml = result?.ttml ?? null;

  useEffect(() => {
    if (!rawTtml || !autoTranslateId) {
      setTranslating(false);
      return;
    }
    let active = true;
    setTranslating(true);
    translateTtmlToIndonesian(rawTtml)
      .then((outcome) => {
        if (!active) return;
        setTranslationState({ sourceTtml: rawTtml, outcome });
      })
      .catch(() => {
        if (!active) return;
        setTranslationState(null);
      })
      .finally(() => {
        if (active) setTranslating(false);
      });
    return () => {
      active = false;
    };
  }, [rawTtml, autoTranslateId]);

  const activeOutcome =
    rawTtml && translationState && translationState.sourceTtml === rawTtml ? translationState.outcome : null;
  const displayTtml = autoTranslateId && activeOutcome?.translated ? activeOutcome.ttml : rawTtml ?? '';
  const showTranslation = Boolean(autoTranslateId && activeOutcome?.translated);

  const empty = full
    ? 'flex flex-1 flex-col items-center justify-center gap-2 px-6 text-center type-title-3 text-secondary'
    : 'flex flex-1 flex-col items-center justify-center gap-2 px-6 pb-20 text-center type-[400_12px/16px] text-secondary';
  const emptyTitle = full ? 'type-title-1-emphasized text-primary' : 'type-[600_12px/16px]';

  return (
    <div className={full ? `${panel} ${fullSizes}` : panel}>
      {canvas && variant === 'panel' && <CanvasBackdrop url={canvas} />}
      <ProviderPicker
        current={result?.source ?? null}
        full={full}
        translating={translating}
        translationState={activeOutcome}
      />
      {!hasTrack ? (
        <div className={empty}>
          <p className={emptyTitle}>No lyrics available</p>
          <p>Play a song to see its lyrics here.</p>
        </div>
      ) : (lyrics.isPending && lyrics.fetchStatus !== 'idle') || (result && !fontReady) ? (
        <div className={empty}>
          <Loader2 size={20} className="animate-spin" />
        </div>
      ) : result ? (
        <LyricsView ttml={displayTtml} showTranslation={showTranslation} full={full} />
      ) : picked ? (
        <div className={empty}>
          <p className={emptyTitle}>Not on {sourceById(picked)?.label ?? 'this provider'}</p>
          <p>This provider hasn’t got this song. Pick another, or Best available, in the list above.</p>
        </div>
      ) : (
        <div className={empty}>
          <p className={emptyTitle}>No lyrics available</p>
          <p>None of the lyric providers has this song. Try another in the list above.</p>
        </div>
      )}
    </div>
  );
}
