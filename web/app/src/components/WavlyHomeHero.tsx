import { Heart, Pause, Play } from 'lucide-react';
import { useMemo } from 'react';
import { useNavigate } from 'react-router';
import { Artwork } from '@/components/music/Artwork';
import { PlaylistCover } from '@/components/PlaylistCover';
import { PrefetchLink } from '@/components/PrefetchLink';
import { SonicEqualizerBars } from '@/components/SonicWaveVisualizer';
import type { Track } from '@/data/music/types';
import { useLocalLibrary } from '@/state/localLibrary';
import { usePlayer } from '@/state/player';

const QUICK_MOODS = [
  { label: 'Chill', query: 'midnight chill lofi beats' },
  { label: 'Focus', query: 'deep focus ambient instrumental' },
  { label: 'Indie', query: 'indie alternative bedroom pop' },
  { label: 'Acoustic', query: 'acoustic indie unplugged' },
  { label: 'R&B', query: 'late night r&b soul' },
  { label: 'Trending', query: 'top global music hits' },
];

function getGreeting(): string {
  const hour = new Date().getHours();
  if (hour < 5) return 'Late night';
  if (hour < 12) return 'Good morning';
  if (hour < 18) return 'Good afternoon';
  return 'Good evening';
}

function formatDuration(sec: number | null | undefined): string | null {
  if (!sec || !Number.isFinite(sec) || sec <= 0) return null;
  const total = Math.round(sec);
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, '0')}`;
}

interface QuickTile {
  key: string;
  title: string;
  subtitle: string;
  playing?: boolean;
  onClick: () => void;
  art: React.ReactNode;
}

/**
 * Characterful Home Hero:
 * - Editorial greeting & calm mood strip (no theme pills here — themes live in Settings)
 * - Compact 2x3 Quick Access grid built from real playlists, Liked Songs, and recent tracks
 * - Restrained cover-tinted Featured Spotlight strip
 */
export function WavlyHomeHero() {
  const navigate = useNavigate();
  const playlists = useLocalLibrary((s) => s.playlists);
  const liked = useLocalLibrary((s) => s.liked);
  const history = useLocalLibrary((s) => s.history);

  const nowPlaying = usePlayer((s) => s.nowPlaying);
  const status = usePlayer((s) => s.status);
  const queue = usePlayer((s) => s.queue);
  const queueIndex = usePlayer((s) => s.index);
  const { playTracks, togglePlay } = usePlayer.getState();

  const isPlaying = status === 'playing' || status === 'buffering';

  const quickTiles = useMemo<QuickTile[]>(() => {
    const items: QuickTile[] = [];

    // 1. Up to 2 user playlists first
    for (const pl of playlists.slice(0, 2)) {
      const isCurrentPl = queue[queueIndex]?.source?.id === pl.id;
      items.push({
        key: `pl-${pl.id}`,
        title: pl.name,
        subtitle: `${pl.tracks.length} songs`,
        playing: isCurrentPl && isPlaying,
        onClick: () => navigate(`/library/playlist/${encodeURIComponent(pl.id)}`),
        art: (
          <PlaylistCover
            coverImage={pl.coverImage}
            tracks={pl.tracks}
            iconSize={20}
            className="size-14 flex-none rounded-none"
          />
        ),
      });
    }

    // 2. Liked Songs tile with cohesive Wavly plum-rose mark
    if (liked.length > 0) {
      items.push({
        key: 'liked',
        title: 'Liked Songs',
        subtitle: `${liked.length} songs`,
        playing: queue[queueIndex]?.source?.id === 'liked' && isPlaying,
        onClick: () => navigate('/library/songs'),
        art: (
          <span
            className="grid size-14 flex-none place-items-center text-white"
            style={{ background: 'linear-gradient(135deg, #4D253E 0%, #9E3E5E 100%)' }}
          >
            <Heart size={20} fill="currentColor" strokeWidth={1.8} />
          </span>
        ),
      });
    }

    // 3. Fill remaining slots up to 6 with distinct recently played tracks
    const seen = new Set<string>();
    for (const t of history) {
      if (items.length >= 6) break;
      if (!t.videoId || seen.has(t.videoId)) continue;
      seen.add(t.videoId);
      const isThis = nowPlaying?.videoId === t.videoId;
      items.push({
        key: `tr-${t.videoId}`,
        title: t.title,
        subtitle: t.artists.map((a) => a.name).join(', ') || 'Single',
        playing: isThis && isPlaying,
        onClick: () => {
          if (isThis) togglePlay();
          else playTracks(history.slice(0, 20), history.indexOf(t), { title: 'Recently Played', type: 'home' });
        },
        art: (
          <div className="size-14 flex-none overflow-hidden">
            <Artwork src={t.thumbnail} displayWidth={56} radius="0px" />
          </div>
        ),
      });
    }

    return items.slice(0, 6);
  }, [playlists, liked, history, nowPlaying?.videoId, isPlaying, queue, queueIndex, navigate, playTracks, togglePlay]);

  // Featured Spotlight: active playing track, or latest played track
  const spotlightTrack: Track | null = useMemo(() => {
    const activeEntry = queue[queueIndex]?.track;
    if (nowPlaying && activeEntry && activeEntry.videoId === nowPlaying.videoId) return activeEntry;
    if (nowPlaying) {
      return {
        videoId: nowPlaying.videoId,
        title: nowPlaying.title,
        artists: nowPlaying.artist ? [{ name: nowPlaying.artist, id: null }] : [],
        album: null,
        durationSec: nowPlaying.durationSec || null,
        explicit: false,
        thumbnail: nowPlaying.artworkUrl,
        index: null,
        plays: null,
      };
    }
    return history[0] ?? liked[0] ?? null;
  }, [nowPlaying, queue, queueIndex, history, liked]);

  const isSpotlightCurrent = Boolean(spotlightTrack && nowPlaying?.videoId === spotlightTrack.videoId);
  const spotlightMeta = spotlightTrack
    ? [
        spotlightTrack.artists.map((a) => a.name).join(', '),
        spotlightTrack.album?.name,
        formatDuration(spotlightTrack.durationSec),
      ]
        .filter(Boolean)
        .join(' · ')
    : '';

  return (
    <header className="px-(--body-gutter) pt-5 pb-3" aria-label="Home header">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div className="min-w-0">
          <h1
            className="font-[800] text-[28px] leading-[1.12] tracking-[-0.03em] text-primary max-sm:text-[23px]"
            style={{ fontFamily: 'var(--font-display)' }}
          >
            {getGreeting()}
          </h1>
          <p className="mt-1 type-callout text-secondary">
            {nowPlaying
              ? `Playing ${nowPlaying.title}${nowPlaying.artist ? ` · ${nowPlaying.artist}` : ''}`
              : 'Pick up where you left off across Desktop, Web, and Mobile.'}
          </p>
        </div>

        <nav className="flex items-center gap-1.5 overflow-x-auto pb-0.5 [scrollbar-width:none]" aria-label="Quick moods">
          {QUICK_MOODS.map((mood) => (
            <PrefetchLink
              key={mood.label}
              to={`/search?q=${encodeURIComponent(mood.query)}`}
              className="inline-flex h-7 flex-none items-center rounded-pill border border-(--panel-stroke) bg-quinary px-3 type-callout-medium text-secondary transition-colors duration-150 hover:bg-quaternary hover:text-primary"
            >
              {mood.label}
            </PrefetchLink>
          ))}
        </nav>
      </div>

      {/* Compact 2x3 Quick Access Grid */}
      {quickTiles.length > 0 && (
        <div className="mt-4 grid grid-cols-3 gap-2.5 max-lg:grid-cols-2 max-sm:grid-cols-1">
          {quickTiles.map((tile) => (
            <button
              key={tile.key}
              type="button"
              onClick={tile.onClick}
              className={`group flex h-14 items-center gap-3 overflow-hidden rounded-[9px] border border-(--panel-stroke) pr-3 text-left transition-colors duration-150 hover:bg-quaternary ${
                tile.playing ? 'bg-nav-selected' : 'bg-quinary'
              }`}
            >
              {tile.art}
              <div className="min-w-0 flex-1">
                <p className="truncate type-body-emphasized text-primary">{tile.title}</p>
                <p className="truncate type-caption-2 text-secondary">{tile.subtitle}</p>
              </div>
              {tile.playing ? (
                <SonicEqualizerBars active />
              ) : (
                <span className="grid size-8 flex-none translate-y-0.5 place-items-center rounded-full bg-pill-bg text-pill opacity-0 shadow-[0_6px_16px_rgba(0,0,0,0.3)] transition-[opacity,transform] duration-150 group-hover:translate-y-0 group-hover:opacity-100">
                  <Play size={13} fill="currentColor" className="translate-x-[0.5px]" />
                </span>
              )}
            </button>
          ))}
        </div>
      )}

      {/* Restrained Editorial Spotlight Strip */}
      {spotlightTrack && (
        <div
          className="mt-5 flex items-center gap-5 rounded-[14px] border border-(--panel-stroke) p-4 transition-[background] duration-500 max-sm:gap-3.5 max-sm:p-3.5"
          style={{
            background:
              'linear-gradient(120deg, rgba(var(--cover-r), var(--cover-g), var(--cover-b), calc(var(--wash-strength) * 0.56)) 0%, var(--systemQuinary) 74%)',
          }}
        >
          <div className="size-[104px] flex-none overflow-hidden rounded-[10px] shadow-[0_12px_28px_var(--glassMaterialShadowColor)] max-sm:size-[76px]">
            <Artwork src={spotlightTrack.thumbnail} displayWidth={112} radius="10px" />
          </div>
          <div className="min-w-0 flex-1">
            <p className="type-caption-2 font-semibold uppercase tracking-[0.08em] text-secondary">
              {isSpotlightCurrent ? 'Now Playing' : 'Jump Back In'}
            </p>
            <h2
              className="mt-1 truncate font-[800] text-[22px] leading-[1.15] tracking-[-0.025em] text-primary max-sm:text-[18px]"
              style={{ fontFamily: 'var(--font-display)' }}
            >
              {spotlightTrack.title}
            </h2>
            {spotlightMeta && <p className="mt-1 truncate type-callout text-secondary">{spotlightMeta}</p>}
            <div className="mt-3 flex items-center gap-2">
              <button
                type="button"
                onClick={() => {
                  if (isSpotlightCurrent) togglePlay();
                  else playTracks([spotlightTrack, ...history.filter((x) => x.videoId !== spotlightTrack.videoId).slice(0, 19)], 0, { title: 'Jump Back In', type: 'home' });
                }}
                className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-pill bg-pill-bg px-4 type-callout-emphasized text-pill transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98]"
              >
                {isSpotlightCurrent && isPlaying ? (
                  <>
                    <Pause size={12} fill="currentColor" />
                    <span>Pause</span>
                  </>
                ) : (
                  <>
                    <Play size={12} fill="currentColor" />
                    <span>{isSpotlightCurrent ? 'Resume' : 'Play'}</span>
                  </>
                )}
              </button>
              <PrefetchLink
                to="/replay"
                className="inline-flex h-8 items-center rounded-pill border border-(--panel-stroke) bg-quinary px-3.5 type-callout-medium text-primary transition-colors hover:bg-quaternary"
              >
                View Replay
              </PrefetchLink>
            </div>
          </div>
        </div>
      )}
    </header>
  );
}
