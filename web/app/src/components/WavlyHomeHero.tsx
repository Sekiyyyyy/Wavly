import { Heart, Play } from 'lucide-react';
import { useMemo } from 'react';
import { useNavigate } from 'react-router';
import { Artwork } from '@/components/music/Artwork';
import { PlaylistCover } from '@/components/PlaylistCover';
import { PrefetchLink } from '@/components/PrefetchLink';
import { SonicEqualizerBars } from '@/components/SonicWaveVisualizer';
import { useLocalLibrary } from '@/state/localLibrary';
import { usePlayer } from '@/state/player';
import { useRecentContexts } from '@/state/recentContexts';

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

interface QuickTile {
  key: string;
  title: string;
  subtitle: string;
  playing?: boolean;
  onClick: () => void;
  art: React.ReactNode;
}

/**
 * Clean, calm Home Hero:
 * - Greeting + mood chips (themes stay exclusively in Settings)
 * - Compact Quick Access grid showing ONLY recently played Playlists & Albums (plus Liked Songs)
 * - No redundant Now Playing banner (the right dock & bottom PlayerBar already carry it)
 */
export function WavlyHomeHero() {
  const navigate = useNavigate();
  const playlists = useLocalLibrary((s) => s.playlists);
  const liked = useLocalLibrary((s) => s.liked);
  const recentContexts = useRecentContexts((s) => s.items);

  const status = usePlayer((s) => s.status);
  const queue = usePlayer((s) => s.queue);
  const queueIndex = usePlayer((s) => s.index);
  const isPlaying = status === 'playing' || status === 'buffering';
  const currentSource = queue[queueIndex]?.source ?? null;

  const quickTiles = useMemo<QuickTile[]>(() => {
    const items: QuickTile[] = [];
    const seen = new Set<string>();

    // 1. Recently played Playlists & Albums first (never single tracks!)
    for (const ctx of recentContexts) {
      if (items.length >= 6) break;
      if (seen.has(ctx.key)) continue;
      seen.add(ctx.key);
      const localPl =
        ctx.kind === 'playlist' ? playlists.find((p) => p.id === ctx.id) : undefined;
      const isCurrent =
        currentSource?.id === ctx.id && currentSource.type === ctx.kind && isPlaying;
      items.push({
        key: ctx.key,
        title: localPl?.name || ctx.title,
        subtitle: localPl ? `Playlist · ${localPl.tracks.length} songs` : ctx.subtitle,
        playing: isCurrent,
        onClick: () => navigate(ctx.href),
        art: localPl ? (
          <PlaylistCover
            coverImage={localPl.coverImage}
            tracks={localPl.tracks}
            iconSize={20}
            className="size-[58px] flex-none rounded-none"
          />
        ) : (
          <div className="size-[58px] flex-none overflow-hidden bg-quaternary">
            <Artwork src={ctx.artworkUrl} displayWidth={58} radius="0px" />
          </div>
        ),
      });
    }

    // 2. Saved user playlists not yet in recentContexts
    for (const pl of playlists) {
      if (items.length >= 6) break;
      const key = `playlist:${pl.id}`;
      if (seen.has(key)) continue;
      seen.add(key);
      const isCurrent = currentSource?.id === pl.id && currentSource.type === 'playlist' && isPlaying;
      items.push({
        key,
        title: pl.name,
        subtitle: `Playlist · ${pl.tracks.length} songs`,
        playing: isCurrent,
        onClick: () => navigate(`/library/playlist/${encodeURIComponent(pl.id)}`),
        art: (
          <PlaylistCover
            coverImage={pl.coverImage}
            tracks={pl.tracks}
            iconSize={20}
            className="size-[58px] flex-none rounded-none"
          />
        ),
      });
    }

    // 3. Liked Songs tile (cohesive Wavly plum-rose mark)
    if (items.length < 6 && liked.length > 0) {
      items.push({
        key: 'liked',
        title: 'Liked Songs',
        subtitle: `Playlist · ${liked.length} songs`,
        playing: currentSource?.id === 'liked' && isPlaying,
        onClick: () => navigate('/library/songs'),
        art: (
          <span
            className="grid size-[58px] flex-none place-items-center text-white"
            style={{ background: 'linear-gradient(135deg, #4D253E 0%, #9E3E5E 100%)' }}
          >
            <Heart size={20} fill="currentColor" strokeWidth={1.8} />
          </span>
        ),
      });
    }

    return items.slice(0, 6);
  }, [recentContexts, playlists, liked, currentSource?.id, currentSource?.type, isPlaying, navigate]);

  return (
    <header className="px-(--body-gutter) pt-5 pb-2" aria-label="Home header">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div className="min-w-0">
          <h1
            className="font-[800] text-[28px] leading-[1.12] tracking-[-0.03em] text-primary max-sm:text-[23px]"
            style={{ fontFamily: 'var(--font-display)' }}
          >
            {getGreeting()}
          </h1>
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

      {/* Quick Access Grid: Playlists & Albums ONLY (zero single songs) */}
      {quickTiles.length > 0 && (
        <div className="mt-4 grid grid-cols-3 gap-2.5 max-lg:grid-cols-2 max-sm:grid-cols-1">
          {quickTiles.map((tile) => (
            <button
              key={tile.key}
              type="button"
              onClick={tile.onClick}
              className={`group relative flex h-[58px] items-center gap-3 overflow-hidden rounded-[9px] border border-(--panel-stroke) pr-3.5 text-left transition-[background-color,padding] duration-150 hover:bg-quaternary hover:pr-12 ${
                tile.playing ? 'bg-nav-selected pr-10' : 'bg-quinary'
              }`}
            >
              {tile.art}
              <div className="min-w-0 flex-1">
                <p className="truncate type-body-emphasized text-primary">{tile.title}</p>
                <p className="truncate type-caption-2 text-secondary">{tile.subtitle}</p>
              </div>
              {tile.playing ? (
                <span className="absolute right-3 flex-none">
                  <SonicEqualizerBars active />
                </span>
              ) : (
                <span className="absolute right-2.5 grid size-8 flex-none translate-y-0.5 place-items-center rounded-full bg-pill-bg text-pill opacity-0 shadow-[0_6px_16px_rgba(0,0,0,0.3)] transition-[opacity,transform] duration-150 group-hover:translate-y-0 group-hover:opacity-100">
                  <Play size={13} fill="currentColor" className="translate-x-[0.5px]" />
                </span>
              )}
            </button>
          ))}
        </div>
      )}
    </header>
  );
}
