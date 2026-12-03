import { PrefetchLink } from '@/components/PrefetchLink';
import { usePlayer } from '@/state/player';

const QUICK_MOODS = [
  { label: 'Chill', query: 'midnight chill lofi beats' },
  { label: 'Focus', query: 'deep focus ambient instrumental' },
  { label: 'Electronic', query: 'melodic electronic synthwave' },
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

/**
 * Compact editorial header for Home — clean greeting and single scrollable mood strip.
 * Search & Listen Together live in the sticky global TopBar above.
 */
export function WavlyHomeHero() {
  const nowPlaying = usePlayer((s) => s.nowPlaying);

  return (
    <header className="px-(--body-gutter) pt-5 pb-2" aria-label="Home header">
      <div className="min-w-0">
        <h1
          className="font-[800] text-[28px] leading-[1.15] tracking-[-0.03em] text-primary max-sm:text-[23px]"
          style={{ fontFamily: 'var(--font-display)' }}
        >
          {getGreeting()}
        </h1>
        {nowPlaying && (
          <p className="mt-1 truncate type-callout text-secondary">
            Now playing · <span className="text-primary">{nowPlaying.title}</span>
            {nowPlaying.artist ? ` — ${nowPlaying.artist}` : ''}
          </p>
        )}
      </div>

      <nav
        className="mt-3.5 flex items-center gap-2 overflow-x-auto pb-1 [scrollbar-width:none]"
        aria-label="Quick moods"
      >
        {QUICK_MOODS.map((mood) => (
          <PrefetchLink
            key={mood.label}
            to={`/search?q=${encodeURIComponent(mood.query)}`}
            className="inline-flex h-8 flex-none items-center rounded-pill border border-divider bg-quinary px-3.5 type-callout-medium text-secondary transition-colors duration-150 hover:border-white/20 hover:bg-quaternary hover:text-primary"
          >
            {mood.label}
          </PrefetchLink>
        ))}
      </nav>
    </header>
  );
}
