import {
  AudioLines,
  ChevronRight,
  Disc3,
  HardDriveDownload,
  Languages,
  Maximize2,
  Music2,
  Play,
  Share2,
  X,
} from 'lucide-react';
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { PrefetchLink } from '@/components/PrefetchLink';
import { Artwork } from '@/components/music/Artwork';
import { FavoriteButton } from '@/components/music/FavoriteButton';
import { MotionArtwork } from '@/components/music/MotionArtwork';
import { OfflineDownloadButton } from '@/components/music/OfflineDownloadButton';
import { TrackMenu } from '@/components/music/TrackMenu';
import { albumHref } from '@/components/music/links';
import { useTrackMotion } from '@/data/apple/motionArt';
import { sizedArtwork } from '@/lib/artwork';
import { useArtworkColor } from '@/lib/artworkColor';
import { useLyricsSettings } from '@/lyrics/settings';
import { ttmlTime } from '@/lyrics/parse';
import { translateTtmlToIndonesian, type TranslationOutcome } from '@/lyrics/translate';
import { useLyrics } from '@/lyrics/useLyrics';
import { useLocalLibrary } from '@/state/localLibrary';
import { useOfflineLibrary } from '@/state/offlineLibrary';
import { getPlayhead, usePlayer } from '@/state/player';
import { useUi } from '@/state/ui';
import { Credits, PageLink, pageLink } from './Lcd';
import { albumPageFor } from './nowPlayingLinks';

interface MiniLyricLine {
  text: string;
  startMs: number | null;
  translation?: string;
}

/** Timestamped TTML parser for the right-dock live synced Lyrics card (reuses ttmlTime, ~0 overhead). */
function parseSyncedMiniLyrics(ttml: string | null | undefined): MiniLyricLine[] {
  if (!ttml) return [];
  try {
    const doc = new DOMParser().parseFromString(ttml, 'application/xml');
    if (doc.getElementsByTagName('parsererror').length > 0) return [];
    const translations = new Map<string, string>();
    for (const el of Array.from(doc.getElementsByTagName('*'))) {
      if (el.localName === 'text' && el.parentElement?.localName === 'translation') {
        const k = el.getAttribute('for');
        if (k && el.textContent) translations.set(k, el.textContent.trim());
      }
    }
    const out: MiniLyricLine[] = [];
    for (const p of Array.from(doc.getElementsByTagName('p'))) {
      // Skip translation nodes embedded inline
      if (p.parentElement?.localName === 'translation') continue;
      const text = (p.textContent ?? '').replace(/\s+/g, ' ').trim();
      if (!text) continue;
      const startMs = ttmlTime(p.getAttribute('begin'));
      const key =
        p.getAttributeNS('http://lrc.red/lyric-ttml-internal', 'key') ||
        p.getAttribute('itunes:key') ||
        p.getAttributeNS('http://music.apple.com/lyric-ttml-internal', 'key');
      const tr = key ? translations.get(key) : undefined;
      out.push({ text, startMs, ...(tr && tr !== text ? { translation: tr } : {}) });
    }
    return out;
  } catch {
    return [];
  }
}

function formatLyricTs(ms: number | null): string | null {
  if (ms === null || !Number.isFinite(ms) || ms < 0) return null;
  const totalSec = Math.floor(ms / 1000);
  return `${Math.floor(totalSec / 60)}:${String(totalSec % 60).padStart(2, '0')}`;
}

/**
 * Characterful Right Now-Playing Dock:
 * - Full-height dynamic cover wash (with tasteful saturation floor on monochrome covers)
 * - Scroll-reactive sticky mini-header when track title scrolls out of view
 * - One signature cover-tinted Live Lyrics hero card (hover shows seek timestamp)
 * - Clean borderless Next in queue (breaks stacked-card monotony)
 * - Upgraded Track Info footer with codec badge + Share Aesthetic Card action
 */
export function NowPlayingDock() {
  const rightDockOpen = useUi((s) => s.rightDockOpen);
  const setRightDockOpen = useUi((s) => s.setRightDockOpen);
  const sidePanel = useUi((s) => s.sidePanel);
  const toggleSidePanel = useUi((s) => s.toggleSidePanel);
  const fullScreen = useUi((s) => s.fullScreen);
  const setFullScreen = useUi((s) => s.setFullScreen);
  const openShareMusicModal = useUi((s) => s.openShareMusicModal);

  const dockScrollRef = useRef<HTMLDivElement>(null);
  const dockTitleRef = useRef<HTMLDivElement>(null);
  const [showMiniHeader, setShowMiniHeader] = useState(false);

  const nowPlaying = usePlayer((s) => s.nowPlaying);
  const playing = usePlayer((s) => s.status === 'playing' || s.status === 'buffering');
  const queue = usePlayer((s) => s.queue);
  const index = usePlayer((s) => s.index);
  const { jumpTo, playTracks, seek } = usePlayer.getState();

  const history = useLocalLibrary((s) => s.history);
  const offlineItems = useOfflineLibrary((s) => s.items);
  const autoTranslateId = useLyricsSettings((s) => s.autoTranslateId);
  const setAutoTranslateId = useLyricsSettings((s) => s.setAutoTranslateId);

  const currentEntry = index >= 0 ? queue[index] : null;
  const track = currentEntry && currentEntry.track.videoId === nowPlaying?.videoId ? currentEntry.track : null;
  const motion = useTrackMotion(nowPlaying?.title, nowPlaying?.artist, track?.album?.name);
  const tint = useArtworkColor(nowPlaying?.artworkUrl);
  const lyrics = useLyrics();

  const [trState, setTrState] = useState<{ src: string; out: TranslationOutcome } | null>(null);
  const rawTtml = lyrics.data?.ttml ?? null;

  useEffect(() => {
    if (!rightDockOpen || !rawTtml || !autoTranslateId) return;
    let live = true;
    translateTtmlToIndonesian(rawTtml)
      .then((out) => {
        if (live) setTrState({ src: rawTtml, out });
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [rightDockOpen, rawTtml, autoTranslateId]);

  const effectiveTtml =
    autoTranslateId && rawTtml && trState?.src === rawTtml && trState.out.translated ? trState.out.ttml : rawTtml;
  const allLines = useMemo(() => parseSyncedMiniLyrics(effectiveTtml), [effectiveTtml]);
  const hasSync = useMemo(() => allLines.some((l) => l.startMs !== null), [allLines]);

  const [activeIdx, setActiveIdx] = useState(0);
  const lyricsTrackRef = useRef<HTMLDivElement>(null);
  const activeLineRef = useRef<HTMLButtonElement | null>(null);
  const [lyricsOffset, setLyricsOffset] = useState(0);

  useEffect(() => {
    setActiveIdx(0);
    setLyricsOffset(0);
  }, [nowPlaying?.videoId, allLines.length]);

  useEffect(() => {
    if (!rightDockOpen || !hasSync || allLines.length === 0 || fullScreen || sidePanel !== null) return;
    const sync = () => {
      const sec = getPlayhead()?.sec ?? 0;
      const ms = sec * 1000 + 200;
      let idx = 0;
      for (let i = 0; i < allLines.length; i++) {
        const s = allLines[i]?.startMs;
        if (s !== null && s !== undefined && s <= ms) idx = i;
        else if (s !== null && s !== undefined && s > ms) break;
      }
      setActiveIdx((prev) => (prev === idx ? prev : idx));
    };
    sync();
    const id = window.setInterval(sync, 250);
    return () => window.clearInterval(id);
  }, [rightDockOpen, hasSync, allLines, fullScreen, sidePanel]);

  useLayoutEffect(() => {
    const activeEl = activeLineRef.current;
    if (!activeEl || !hasSync) {
      setLyricsOffset(0);
      return;
    }
    // Keep active line smoothly positioned near the focal upper-middle slot of the viewport.
    const focalY = 44;
    setLyricsOffset(Math.max(0, activeEl.offsetTop - focalY));
  }, [activeIdx, allLines, hasSync, autoTranslateId]);

  const upcoming = useMemo(
    () => queue.map((entry, at) => ({ entry, at })).filter(({ at }) => at > index).slice(0, 3),
    [queue, index],
  );
  const recentQuick = useMemo(() => history.slice(0, 4), [history]);

  // Don't compete with FullScreenPlayer or the temporary Up Next / Lyrics SidePanel.
  if (!rightDockOpen || fullScreen || sidePanel !== null) return null;

  const sourceTitle = currentEntry?.source?.title || 'Now Playing';
  const album = track?.album ?? null;

  const handleDockScroll = () => {
    const scroller = dockScrollRef.current;
    const titleEl = dockTitleRef.current;
    if (!scroller) return;
    if (titleEl) {
      const sRect = scroller.getBoundingClientRect();
      const tRect = titleEl.getBoundingClientRect();
      setShowMiniHeader(tRect.bottom <= sRect.top + 8);
    } else {
      setShowMiniHeader(scroller.scrollTop > 180);
    }
  };

  const handleShareCurrent = () => {
    const target =
      track ??
      (nowPlaying
        ? {
            videoId: nowPlaying.videoId,
            title: nowPlaying.title,
            artists: nowPlaying.artist ? [{ name: nowPlaying.artist, id: null }] : [],
            album: null,
            durationSec: nowPlaying.durationSec || null,
            explicit: false,
            thumbnail: nowPlaying.artworkUrl,
            index: null,
            plays: null,
          }
        : null);
    if (target) openShareMusicModal(target);
  };

  return (
    <aside
      className="wavly-dock-wash absolute inset-y-(--shell-gap) right-(--shell-gap) z-[calc(var(--z-web-chrome)-2)] flex w-(--right-dock-width) flex-col overflow-hidden rounded-(--panel-radius) border border-(--panel-stroke) bg-(--side-bg) [box-shadow:var(--glass-edge)] transition-[background-color,border-color] duration-300 max-lg:hidden"
      aria-label="Now Playing"
    >
      {/* Scroll-reactive sticky top dock header */}
      <div
        className={`relative z-2 flex h-[54px] flex-none items-center justify-between gap-2 px-4 transition-[background-color,border-color] duration-200 ${
          showMiniHeader && nowPlaying
            ? 'border-b border-divider bg-header-material [backdrop-filter:saturate(150%)_blur(16px)]'
            : 'border-b border-transparent'
        }`}
      >
        {showMiniHeader && nowPlaying ? (
          <div className="flex min-w-0 flex-1 items-center gap-2.5 animate-fade-in">
            {nowPlaying.artworkUrl && (
              <img
                src={sizedArtwork(nowPlaying.artworkUrl, 96)}
                alt=""
                className="size-8 flex-none rounded-[6px] object-cover"
                referrerPolicy="no-referrer"
              />
            )}
            <div className="min-w-0 flex-1">
              <p className="truncate type-callout-emphasized leading-tight text-primary">{nowPlaying.title}</p>
              <p className="truncate type-caption-2 text-secondary">{nowPlaying.artist || sourceTitle}</p>
            </div>
          </div>
        ) : (
          <span className="truncate type-body-emphasized text-primary">{sourceTitle}</span>
        )}
        <div className="flex flex-none items-center gap-1">
          {nowPlaying && (
            <button
              type="button"
              onClick={handleShareCurrent}
              className="grid size-7 place-items-center rounded-full text-secondary transition-colors hover:bg-quinary hover:text-primary"
              aria-label="Share this song"
              title="Share this song"
            >
              <Share2 size={14} />
            </button>
          )}
          {nowPlaying && (
            <button
              type="button"
              onClick={() => setFullScreen(true)}
              className="grid size-7 place-items-center rounded-full text-secondary transition-colors hover:bg-quinary hover:text-primary"
              aria-label="Open Full Screen Player"
              title="Open Full Screen Player"
            >
              <Maximize2 size={14} />
            </button>
          )}
          <button
            type="button"
            onClick={() => setRightDockOpen(false)}
            className="grid size-7 place-items-center rounded-full text-secondary transition-colors hover:bg-quinary hover:text-primary"
            aria-label="Close Now Playing panel"
            title="Close panel"
          >
            <X size={15} />
          </button>
        </div>
      </div>

      {/* Scrollable card stack */}
      <div
        ref={dockScrollRef}
        onScroll={handleDockScroll}
        className="min-h-0 flex-1 space-y-4 overflow-y-auto overscroll-none px-4 pt-1 pb-6 [scrollbar-width:none]"
      >
        {nowPlaying ? (
          <>
            {/* 1. Artwork Hero Card */}
            <div className="group/art relative mx-auto max-w-[258px] overflow-hidden rounded-[12px] bg-quinary shadow-[0_16px_36px_var(--glassMaterialShadowColor)]">
              <button
                type="button"
                onClick={() => setFullScreen(true)}
                className="relative block aspect-square w-full overflow-hidden text-left"
                aria-label="Expand Now Playing to Full Screen"
              >
                {nowPlaying.artworkUrl ? (
                  <img
                    src={sizedArtwork(nowPlaying.artworkUrl, 544)}
                    alt={nowPlaying.title}
                    className="size-full object-cover transition-transform duration-500 group-hover/art:scale-[1.03]"
                    referrerPolicy="no-referrer"
                    decoding="async"
                  />
                ) : (
                  <div className="grid size-full place-items-center text-tertiary">
                    <Music2 size={44} />
                  </div>
                )}
                {motion && (
                  <MotionArtwork
                    key={motion.url}
                    motion={motion}
                    playing={playing}
                    className="absolute inset-0 size-full object-cover opacity-0 transition-opacity duration-500 data-ready:opacity-100"
                  />
                )}
                <div className="pointer-events-none absolute inset-x-0 bottom-0 h-20 bg-[linear-gradient(to_top,rgba(9,9,13,0.65),transparent)]" />
              </button>
            </div>

            {/* 2. Title + Actions */}
            <div ref={dockTitleRef} className="flex items-start justify-between gap-2.5">
              <div className="min-w-0 flex-1">
                <PageLink
                  className={`block truncate type-title-2-emphasized text-primary ${pageLink}`}
                  href={albumHref(album?.id ?? null)}
                  resolve={() => albumPageFor(nowPlaying.videoId, album, [nowPlaying.title, nowPlaying.artist].filter(Boolean).join(' '))}
                >
                  {nowPlaying.title}
                </PageLink>
                <p className="mt-0.5 truncate type-body text-secondary">
                  {nowPlaying.artist ? (
                    <Credits videoId={nowPlaying.videoId} line={nowPlaying.artist} artists={track?.artists ?? []} className={pageLink} />
                  ) : (
                    'Unknown Artist'
                  )}
                </p>
              </div>
              <div className="flex flex-none items-center gap-1">
                <FavoriteButton
                  videoId={nowPlaying.videoId}
                  track={track}
                  className="grid size-8 place-items-center rounded-full bg-quinary text-secondary transition-colors hover:bg-quaternary hover:text-primary"
                  size={16}
                />
                <OfflineDownloadButton track={track} size={15} />
                {track && (
                  <TrackMenu
                    track={track}
                    className="grid size-8 place-items-center rounded-full bg-quinary text-secondary transition-colors hover:bg-quaternary hover:text-primary"
                    placement="below-end"
                  />
                )}
              </div>
            </div>

            {/* 3. Single Signature Hero Card: Live Synced Lyrics */}
            <section
              className="overflow-hidden rounded-[15px] border border-(--panel-stroke) p-3.5 shadow-[inset_0_1px_0_rgba(255,255,255,0.12),0_10px_28px_rgba(0,0,0,0.2)] transition-[background] duration-500"
              style={{
                background: tint?.rgb
                  ? `linear-gradient(160deg, rgba(${tint.rgb[0]}, ${tint.rgb[1]}, ${tint.rgb[2]}, calc(var(--dock-wash) * 1.45 + 0.08)) 0%, rgba(${tint.rgb[0]}, ${tint.rgb[1]}, ${tint.rgb[2]}, calc(var(--dock-wash) * 0.55 + 0.04)) 100%)`
                  : 'var(--systemQuinary)',
              }}
              aria-label="Live lyrics preview"
            >
              <div className="flex items-center justify-between gap-2">
                <h3 className="type-body-emphasized text-primary">Lyrics</h3>
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => setAutoTranslateId(!autoTranslateId)}
                    className={`inline-flex h-6 items-center gap-1 rounded-pill px-2 type-caption-2 font-semibold transition-colors ${
                      autoTranslateId
                        ? 'bg-quaternary text-primary'
                        : 'bg-quinary text-secondary hover:text-primary'
                    }`}
                    title="Auto-translate lyrics to Indonesian"
                    aria-pressed={autoTranslateId}
                  >
                    <Languages size={11} />
                    <span>ID</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => toggleSidePanel('lyrics')}
                    className="inline-flex h-6 items-center gap-0.5 rounded-pill bg-quinary px-2.5 type-caption-2 font-semibold text-primary transition-colors hover:bg-quaternary"
                  >
                    <span>Expand</span>
                    <ChevronRight size={11} />
                  </button>
                </div>
              </div>

              {allLines.length > 0 ? (
                <div
                  className="relative mt-2.5 h-[204px] overflow-hidden"
                  style={{
                    maskImage: 'linear-gradient(180deg, transparent 0%, #000 16%, #000 80%, transparent 100%)',
                    WebkitMaskImage: 'linear-gradient(180deg, transparent 0%, #000 16%, #000 80%, transparent 100%)',
                  }}
                >
                  <div
                    ref={lyricsTrackRef}
                    className="flex flex-col gap-1.5 py-2 will-change-transform"
                    style={{
                      transform: `translate3d(0, -${lyricsOffset}px, 0)`,
                      transition: 'transform 460ms cubic-bezier(0.22, 1, 0.36, 1)',
                    }}
                  >
                    {allLines.map((l, idx) => {
                      const isActive = hasSync ? idx === activeIdx : idx === 0;
                      const isPast = hasSync && idx < activeIdx;
                      const clickable = l.startMs !== null;
                      const ts = formatLyricTs(l.startMs);
                      return (
                        <button
                          key={`${idx}-${l.text.slice(0, 12)}`}
                          ref={isActive ? activeLineRef : null}
                          type="button"
                          disabled={!clickable}
                          onClick={() => {
                            if (l.startMs !== null) seek(l.startMs / 1000);
                          }}
                          className={`group/ly flex w-full origin-left items-start justify-between gap-2 rounded-[8px] px-1.5 py-1 text-left transition-[background-color,opacity,transform] duration-350 ease-out ${
                            clickable ? 'cursor-pointer hover:bg-quinary' : 'cursor-default'
                          } ${isActive ? 'opacity-100 scale-100' : isPast ? 'opacity-45 scale-[0.985]' : 'opacity-60 scale-[0.985]'}`}
                        >
                          <div className="min-w-0 flex-1">
                            <p
                              className={`leading-snug transition-colors duration-350 ${
                                isActive
                                  ? 'type-body-emphasized text-[14.5px] text-primary'
                                  : 'type-body text-secondary group-hover/ly:text-primary'
                              }`}
                            >
                              {l.text}
                            </p>
                            {l.translation && (
                              <p
                                className={`mt-0.5 type-caption-2 transition-colors duration-350 ${
                                  isActive ? 'text-secondary' : 'text-tertiary'
                                }`}
                              >
                                {l.translation}
                              </p>
                            )}
                          </div>
                          {ts && (
                            <span className="flex-none pt-0.5 tabular-nums type-caption-2 text-secondary opacity-0 transition-opacity duration-150 group-hover/ly:opacity-100">
                              {ts}
                            </span>
                          )}
                        </button>
                      );
                    })}
                  </div>
                </div>
              ) : (
                <p className="mt-2.5 type-callout text-secondary">
                  {lyrics.isPending ? 'Loading synced lyrics…' : 'Open full lyrics or try another provider.'}
                </p>
              )}
            </section>

            {/* 4. Clean Borderless Next in Queue (breaks stacked-card monotony) */}
            {upcoming.length > 0 && (
              <section className="px-0.5" aria-label="Next in queue">
                <div className="mb-1.5 flex items-center justify-between px-1">
                  <h3 className="type-body-emphasized text-primary">Next in queue</h3>
                  <button
                    type="button"
                    onClick={() => toggleSidePanel('up-next')}
                    className="type-callout font-medium text-secondary transition-colors hover:text-primary"
                  >
                    Open queue
                  </button>
                </div>
                <ul className="divide-y divide-divider/60">
                  {upcoming.map(({ entry, at }) => (
                    <li key={entry.entryId}>
                      <button
                        type="button"
                        onClick={() => jumpTo(at)}
                        className="group/q flex w-full items-center gap-2.5 rounded-[9px] px-1.5 py-2 text-left transition-colors hover:bg-quinary"
                      >
                        <div className="w-[38px] flex-none">
                          <Artwork src={entry.track.thumbnail} displayWidth={38} radius="var(--radius-artwork-small)" />
                        </div>
                        <div className="min-w-0 flex-1">
                          <p className="truncate type-body font-medium text-primary">{entry.track.title}</p>
                          <p className="truncate type-caption-2 text-secondary">
                            {entry.track.artists.map((a) => a.name).join(', ')}
                          </p>
                        </div>
                      </button>
                    </li>
                  ))}
                </ul>
              </section>
            )}

            {/* 5. Upgraded Track Info Footer (Codec badge + Share Aesthetic Card) */}
            <section className="space-y-2.5 border-t border-divider pt-3.5" aria-label="Track details">
              <div className="flex items-center justify-between gap-2">
                <span className="inline-flex h-[22px] items-center gap-1.5 rounded-[6px] border border-(--panel-stroke) bg-quinary px-2 type-caption-2 font-semibold uppercase tracking-[0.03em] text-secondary">
                  <AudioLines size={11} />
                  {nowPlaying.stream?.mode === 'offline'
                    ? 'Offline'
                    : nowPlaying.stream?.codec
                      ? `${nowPlaying.stream.codec}${nowPlaying.stream.bitrateKbps ? ` · ${nowPlaying.stream.bitrateKbps} kbps` : ''}`
                      : 'Direct Stream'}
                </span>
                <span className="type-caption-2 text-tertiary">
                  {nowPlaying.stream?.mode === 'offline' ? 'Saved on device' : 'Direct'}
                </span>
              </div>
              {album?.name && (
                <p className="truncate type-callout text-secondary">
                  From <span className="font-semibold text-primary">{album.name}</span>
                </p>
              )}
              <button
                type="button"
                onClick={handleShareCurrent}
                className="flex h-[34px] w-full cursor-pointer items-center justify-center gap-2 rounded-[9px] border border-(--panel-stroke) bg-quinary type-callout-medium text-primary transition-colors hover:bg-quaternary"
              >
                <Share2 size={13} />
                <span>Share Aesthetic Card</span>
              </button>
            </section>
          </>
        ) : (
          /* Idle state: sleek quick-access cards when no song is playing yet */
          <div className="space-y-4">
            <div className="rounded-[16px] border border-divider bg-quinary p-5 text-center">
              <div className="mx-auto grid size-12 place-items-center rounded-full bg-quaternary text-secondary">
                <Disc3 size={24} />
              </div>
              <p className="mt-3 type-body-emphasized text-primary">Nothing playing yet</p>
              <p className="mt-1 type-callout text-secondary">
                Pick any song to see live artwork, synced Indonesian lyrics, and queue controls here.
              </p>
            </div>

            {offlineItems.length > 0 && (
              <section className="rounded-[16px] border border-divider bg-quinary p-3.5">
                <div className="mb-2 flex items-center justify-between">
                  <h3 className="inline-flex items-center gap-1.5 type-body-emphasized text-primary">
                    <HardDriveDownload size={14} className="text-green" />
                    <span>Offline Ready</span>
                  </h3>
                  <PrefetchLink to="/library/downloads" className="type-callout-emphasized text-secondary hover:text-primary">
                    View all
                  </PrefetchLink>
                </div>
                <ul className="space-y-1">
                  {offlineItems.slice(0, 3).map((item, i) => (
                    <li key={item.videoId}>
                      <button
                        type="button"
                        onClick={() =>
                          playTracks(
                            offlineItems.map((x) => x.track),
                            i,
                            { title: 'Offline Downloads', type: 'library', id: 'downloads' },
                          )
                        }
                        className="flex w-full items-center gap-2.5 rounded-[10px] p-1.5 text-left hover:bg-quaternary"
                      >
                        <div className="w-9 flex-none">
                          <Artwork src={item.track.thumbnail} displayWidth={36} radius="var(--radius-artwork-small)" />
                        </div>
                        <div className="min-w-0 flex-1">
                          <p className="truncate type-body text-primary">{item.track.title}</p>
                          <p className="truncate type-callout text-secondary">
                            {item.track.artists.map((a) => a.name).join(', ')}
                          </p>
                        </div>
                        <Play size={13} className="flex-none text-secondary" />
                      </button>
                    </li>
                  ))}
                </ul>
              </section>
            )}

            {recentQuick.length > 0 && (
              <section className="rounded-[16px] border border-divider bg-quinary p-3.5">
                <div className="mb-2 flex items-center justify-between">
                  <h3 className="type-body-emphasized text-primary">Jump back in</h3>
                  <PrefetchLink to="/library/recent" className="type-callout-emphasized text-secondary hover:text-primary">
                    History
                  </PrefetchLink>
                </div>
                <ul className="space-y-1">
                  {recentQuick.map((t, i) => (
                    <li key={t.videoId}>
                      <button
                        type="button"
                        onClick={() => playTracks(recentQuick, i, { title: 'Recently Played', type: 'library', id: 'recent' })}
                        className="flex w-full items-center gap-2.5 rounded-[10px] p-1.5 text-left hover:bg-quaternary"
                      >
                        <div className="w-9 flex-none">
                          <Artwork src={t.thumbnail} displayWidth={36} radius="var(--radius-artwork-small)" />
                        </div>
                        <div className="min-w-0 flex-1">
                          <p className="truncate type-body text-primary">{t.title}</p>
                          <p className="truncate type-callout text-secondary">{t.artists.map((a) => a.name).join(', ')}</p>
                        </div>
                      </button>
                    </li>
                  ))}
                </ul>
              </section>
            )}
          </div>
        )}
      </div>
    </aside>
  );
}
