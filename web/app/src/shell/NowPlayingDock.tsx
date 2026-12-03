import {
  ChevronRight,
  Disc3,
  HardDriveDownload,
  Languages,
  Maximize2,
  Music2,
  Play,
  X,
} from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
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
import { translateTtmlToIndonesian, type TranslationOutcome } from '@/lyrics/translate';
import { useLyrics } from '@/lyrics/useLyrics';
import { useLocalLibrary } from '@/state/localLibrary';
import { useOfflineLibrary } from '@/state/offlineLibrary';
import { usePlayer } from '@/state/player';
import { useUi } from '@/state/ui';
import { Credits, PageLink, pageLink } from './Lcd';
import { albumPageFor } from './nowPlayingLinks';

interface MiniLyricLine {
  text: string;
  translation?: string;
}

/** Lightweight TTML snippet parser for the right-dock Lyrics card (no heavy WebComponent overhead). */
function parseMiniLyrics(ttml: string | null | undefined): MiniLyricLine[] {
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
      const text = (p.textContent ?? '').replace(/\s+/g, ' ').trim();
      if (!text) continue;
      const key =
        p.getAttributeNS('http://lrc.red/lyric-ttml-internal', 'key') ||
        p.getAttribute('itunes:key') ||
        p.getAttributeNS('http://music.apple.com/lyric-ttml-internal', 'key');
      const tr = key ? translations.get(key) : undefined;
      out.push({ text, ...(tr && tr !== text ? { translation: tr } : {}) });
      if (out.length >= 4) break;
    }
    return out;
  } catch {
    return [];
  }
}

/**
 * Spotify-inspired Right Now-Playing Dock:
 * Artwork hero card, tactile actions (Like / Save Offline / Full Screen),
 * compact Lyrics + Indonesian translation card, Up Next preview, and Track Info.
 */
export function NowPlayingDock() {
  const rightDockOpen = useUi((s) => s.rightDockOpen);
  const setRightDockOpen = useUi((s) => s.setRightDockOpen);
  const sidePanel = useUi((s) => s.sidePanel);
  const toggleSidePanel = useUi((s) => s.toggleSidePanel);
  const fullScreen = useUi((s) => s.fullScreen);
  const setFullScreen = useUi((s) => s.setFullScreen);

  const nowPlaying = usePlayer((s) => s.nowPlaying);
  const playing = usePlayer((s) => s.status === 'playing' || s.status === 'buffering');
  const queue = usePlayer((s) => s.queue);
  const index = usePlayer((s) => s.index);
  const { jumpTo, playTracks } = usePlayer.getState();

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
  const miniLines = useMemo(() => parseMiniLyrics(effectiveTtml), [effectiveTtml]);
  const upcoming = useMemo(
    () => queue.map((entry, at) => ({ entry, at })).filter(({ at }) => at > index).slice(0, 3),
    [queue, index],
  );
  const recentQuick = useMemo(() => history.slice(0, 4), [history]);

  // Don't compete with FullScreenPlayer or the temporary Up Next / Lyrics SidePanel.
  if (!rightDockOpen || fullScreen || sidePanel !== null) return null;

  const sourceTitle = currentEntry?.source?.title || 'Now Playing';
  const album = track?.album ?? null;

  return (
    <aside
      className="absolute inset-y-0 right-0 z-[calc(var(--z-web-chrome)-2)] flex w-(--right-dock-width) flex-col border-l border-divider bg-glass [backdrop-filter:var(--glassMaterialBackdropFilter)] max-lg:hidden"
      aria-label="Now Playing"
    >
      {/* Top dock header */}
      <div className="flex h-[60px] flex-none items-center justify-between gap-2 border-b border-divider/70 px-4">
        <span className="truncate type-body-emphasized text-primary">{sourceTitle}</span>
        <div className="flex items-center gap-1">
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
      <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-4 pt-4 pb-[calc(var(--player-pill-height)+var(--player-bottom-offset)+36px)]">
        {nowPlaying ? (
          <>
            {/* 1. Artwork Hero Card */}
            <div className="group/art relative overflow-hidden rounded-[16px] bg-quinary shadow-glass">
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
                <div className="pointer-events-none absolute inset-x-0 bottom-0 h-20 bg-[linear-gradient(to_top,rgba(9,9,13,0.75),transparent)]" />
              </button>
            </div>

            {/* 2. Title + Actions */}
            <div className="flex items-start justify-between gap-2.5">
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

            {/* 3. Lyrics Preview Card (tinted subtly by album art) */}
            <section
              className="overflow-hidden rounded-[16px] border border-divider p-4"
              style={
                tint?.background
                  ? {
                      background: `linear-gradient(160deg, color-mix(in srgb, ${tint.background} 58%, #101018) 0%, rgba(16,16,24,0.88) 100%)`,
                    }
                  : { background: 'var(--systemQuinary)' }
              }
              aria-label="Lyrics preview"
            >
              <div className="flex items-center justify-between gap-2">
                <h3 className="type-body-emphasized text-primary">Lyrics</h3>
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => setAutoTranslateId(!autoTranslateId)}
                    className={`inline-flex h-6 items-center gap-1 rounded-pill px-2 type-caption-2 font-semibold transition-colors ${
                      autoTranslateId ? 'bg-white/20 text-white' : 'bg-white/8 text-secondary hover:text-primary'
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
                    className="inline-flex h-6 items-center gap-0.5 rounded-pill bg-white/10 px-2.5 type-caption-2 font-semibold text-primary transition-colors hover:bg-white/20"
                  >
                    <span>Expand</span>
                    <ChevronRight size={11} />
                  </button>
                </div>
              </div>

              {miniLines.length > 0 ? (
                <div className="mt-3 space-y-2.5">
                  {miniLines.slice(0, 4).map((l, idx) => (
                    <div key={idx} className={idx === 0 ? 'text-primary' : 'text-secondary'}>
                      <p className="type-body-emphasized leading-snug">{l.text}</p>
                      {l.translation && <p className="mt-0.5 type-callout text-secondary/85">{l.translation}</p>}
                    </div>
                  ))}
                </div>
              ) : (
                <p className="mt-2.5 type-callout text-secondary">
                  {lyrics.isPending ? 'Loading synced lyrics…' : 'Open full lyrics or try another provider.'}
                </p>
              )}
            </section>

            {/* 4. Next in Queue Card */}
            {upcoming.length > 0 && (
              <section className="rounded-[16px] border border-divider bg-quinary p-3.5" aria-label="Next in queue">
                <div className="mb-2.5 flex items-center justify-between">
                  <h3 className="type-body-emphasized text-primary">Next in queue</h3>
                  <button
                    type="button"
                    onClick={() => toggleSidePanel('up-next')}
                    className="type-callout-emphasized text-secondary transition-colors hover:text-primary"
                  >
                    Open queue
                  </button>
                </div>
                <ul className="space-y-1.5">
                  {upcoming.map(({ entry, at }) => (
                    <li key={entry.entryId}>
                      <button
                        type="button"
                        onClick={() => jumpTo(at)}
                        className="group/q flex w-full items-center gap-2.5 rounded-[10px] p-1.5 text-left transition-colors hover:bg-quaternary"
                      >
                        <div className="w-10 flex-none">
                          <Artwork src={entry.track.thumbnail} displayWidth={40} radius="var(--radius-artwork-small)" />
                        </div>
                        <div className="min-w-0 flex-1">
                          <p className="truncate type-body text-primary">{entry.track.title}</p>
                          <p className="truncate type-callout text-secondary">
                            {entry.track.artists.map((a) => a.name).join(', ')}
                          </p>
                        </div>
                      </button>
                    </li>
                  ))}
                </ul>
              </section>
            )}

            {/* 5. Track Info / Audio Engine Card */}
            <section className="rounded-[16px] border border-divider bg-quinary p-3.5" aria-label="Track details">
              <h3 className="type-body-emphasized text-primary">Track Info</h3>
              <dl className="mt-2.5 space-y-2 type-callout">
                {album?.name && (
                  <div className="flex items-center justify-between gap-2">
                    <dt className="text-secondary">Album</dt>
                    <dd className="truncate font-medium text-primary">{album.name}</dd>
                  </div>
                )}
                <div className="flex items-center justify-between gap-2">
                  <dt className="text-secondary">Stream</dt>
                  <dd className="truncate font-medium text-primary">
                    {nowPlaying.stream?.mode === 'offline'
                      ? 'Offline (Saved on device)'
                      : nowPlaying.stream?.codec
                        ? `${nowPlaying.stream.codec}${nowPlaying.stream.bitrateKbps ? ` · ${nowPlaying.stream.bitrateKbps} kbps` : ''}`
                        : 'Direct Stream'}
                  </dd>
                </div>
              </dl>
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
