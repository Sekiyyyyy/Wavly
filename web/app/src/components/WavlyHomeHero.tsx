import { Compass, Radio, Search, Sparkles, Waves } from 'lucide-react';
import { PrefetchLink } from '@/components/PrefetchLink';
import { LogoMark } from '@/components/icons/LogoMark';
import { SonicEqualizerBars, SonicWaveVisualizer } from '@/components/SonicWaveVisualizer';
import { useDirectProxy } from '@/lib/directProxy';
import { usePlayer } from '@/state/player';

const SONIC_VIBES = [
  { label: 'Midnight Chill', query: 'midnight chill lofi beats' },
  { label: 'Focus Flow', query: 'deep focus ambient instrumental' },
  { label: 'Electronic Pulse', query: 'melodic electronic synthwave' },
  { label: 'Acoustic Sessions', query: 'acoustic indie unplugged' },
  { label: 'Late Night R&B', query: 'late night r&b soul' },
  { label: 'Trending Hits', query: 'top global music hits' },
];

function getGreeting(): string {
  const hour = new Date().getHours();
  if (hour < 5) return 'Late night waves';
  if (hour < 12) return 'Good morning';
  if (hour < 18) return 'Good afternoon';
  return 'Good evening';
}

/**
 * Signature Wavly Obsidian & Sonic Glass studio hero banner on the Home page.
 */
export function WavlyHomeHero() {
  const playing = usePlayer((s) => s.status === 'playing' || s.status === 'buffering');
  const nowPlaying = usePlayer((s) => s.nowPlaying);
  const directProxy = useDirectProxy();

  return (
    <section className="px-(--body-gutter) pt-7 pb-3" aria-label="Wavly Studio">
      <div className="wavly-sonic-card relative overflow-hidden rounded-[22px] px-7 py-6 shadow-glass max-sm:px-5 max-sm:py-5">
        <div
          aria-hidden="true"
          className="pointer-events-none absolute -top-24 -left-16 size-72 rounded-full bg-[radial-gradient(circle,rgba(250,45,85,0.22),transparent_68%)]"
        />
        <div
          aria-hidden="true"
          className="pointer-events-none absolute -right-20 -bottom-24 size-80 rounded-full bg-[radial-gradient(circle,rgba(124,58,237,0.24),transparent_68%)]"
        />
        <SonicWaveVisualizer
          active={playing}
          mode="hero"
          className="pointer-events-none absolute inset-0 size-full opacity-90"
        />

        <div className="relative z-1 flex flex-wrap items-center justify-between gap-5">
          <div className="min-w-0 flex-1">
            <div className="inline-flex items-center gap-2 rounded-pill border border-divider bg-quinary px-3 py-1">
              <LogoMark size={16} variant="accent" />
              <span className="type-subhead-emphasized tracking-[0.08em] text-secondary uppercase">
                Wavly Sonic Studio
              </span>
              {playing && (
                <span className="ml-1 inline-flex items-center gap-1.5 text-key">
                  <SonicEqualizerBars active />
                  <span className="type-caption-2">LIVE</span>
                </span>
              )}
            </div>

            <h1 className="mt-3 type-[800_32px/38px] tracking-[-0.025em] text-primary max-sm:type-[800_25px/31px]">
              {getGreeting()}.{' '}
              <span className="wavly-gradient-text">Feel every wave.</span>
            </h1>

            <p className="mt-1.5 max-w-[540px] type-body-reduced text-secondary">
              {nowPlaying
                ? `Now resonating: ${nowPlaying.title}${nowPlaying.artist ? ` — ${nowPlaying.artist}` : ''}`
                : 'Obsidian glass audio player with seamless dual-deck crossfade, word-synced lyrics, and real-time listening rooms.'}
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2.5">
            <PrefetchLink
              to="/search"
              className="inline-flex h-9 items-center gap-2 rounded-pill wavly-gradient-bg px-4 type-body-emphasized text-white shadow-[var(--wavly-glow-shadow)] transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98]"
            >
              <Search size={15} strokeWidth={2.4} />
              <span>Discover Music</span>
            </PrefetchLink>
            <PrefetchLink
              to="/listen-together"
              className="inline-flex h-9 items-center gap-2 rounded-pill border border-divider bg-quinary px-4 type-body-emphasized text-primary transition-colors hover:bg-quaternary"
            >
              <Radio size={15} strokeWidth={2.2} className="text-key" />
              <span>Listen Together</span>
            </PrefetchLink>
            <PrefetchLink
              to="/new"
              className="inline-flex h-9 items-center gap-2 rounded-pill border border-divider bg-quinary px-3.5 type-body-emphasized text-secondary transition-colors hover:bg-quaternary hover:text-primary"
            >
              <Compass size={15} strokeWidth={2.2} />
              <span>Explore</span>
            </PrefetchLink>
          </div>
        </div>

        <div className="relative z-1 mt-5 flex flex-wrap items-center gap-2 border-t border-divider pt-4">
          <span className="mr-1 inline-flex items-center gap-1.5 type-callout-emphasized text-tertiary">
            <Waves size={14} className="text-key" />
            <span>Sonic Vibes</span>
          </span>
          {SONIC_VIBES.map((vibe) => (
            <PrefetchLink
              key={vibe.label}
              to={`/search?q=${encodeURIComponent(vibe.query)}`}
              className="inline-flex h-7 items-center gap-1.5 rounded-pill border border-divider bg-quinary px-3 type-callout-medium text-secondary transition-all duration-150 hover:border-key/50 hover:bg-nav-selected hover:text-primary"
            >
              <Sparkles size={11} className="text-key opacity-80" />
              <span>{vibe.label}</span>
            </PrefetchLink>
          ))}
          {directProxy.available && (
            <span className="ml-auto inline-flex h-7 items-center gap-1.5 rounded-pill border border-green/35 bg-green/10 px-3 type-callout-emphasized text-green">
              <span className="size-1.5 rounded-full bg-green" />
              <span>Direct Stream Active</span>
            </span>
          )}
        </div>
      </div>
    </section>
  );
}
