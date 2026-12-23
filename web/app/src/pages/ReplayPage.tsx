import { BarChart3, Play } from 'lucide-react';
import { useMemo, useState } from 'react';
import { Artwork } from '@/components/music/Artwork';
import { PrefetchLink } from '@/components/PrefetchLink';
import type { Track } from '@/data/music/types';
import { computeReplaySummary, type ReplayPeriod, type ReplaySong } from '@/state/listeningStats';
import { usePlayer } from '@/state/player';

const PERIODS: { id: ReplayPeriod; label: string }[] = [
  { id: 'week', label: 'This Week' },
  { id: 'month', label: 'This Month' },
  { id: 'year', label: 'This Year' },
  { id: 'all', label: 'All Time' },
];

function formatHoursMinutes(ms: number): string {
  const totalMin = Math.max(0, Math.round(ms / 60_000));
  if (totalMin < 60) return `${totalMin}m`;
  const h = Math.floor(totalMin / 60);
  const m = totalMin % 60;
  return m > 0 ? `${h}h ${m}m` : `${h}h`;
}

function songToTrack(s: ReplaySong): Track {
  return {
    videoId: s.id,
    title: s.title,
    artists: s.artist ? [{ name: s.artist, id: s.artistId }] : [],
    album: s.album ? { name: s.album, id: s.albumId } : null,
    durationSec: null,
    explicit: false,
    thumbnail: s.art,
    index: null,
    plays: null,
  };
}

/**
 * Cross-device Replay dashboard powered directly by `listeningStats.ts`
 * (Desktop, Web & Android buckets merged automatically via Supabase).
 */
export default function ReplayPage() {
  const [period, setPeriod] = useState<ReplayPeriod>('month');
  const summary = useMemo(() => computeReplaySummary(period), [period]);
  const playTracks = usePlayer((s) => s.playTracks);

  const maxHour = Math.max(1, ...summary.hours);
  const maxSongMs = Math.max(1, summary.topSongs[0]?.ms ?? 1);
  const splitTotal = summary.desktopMs + summary.mobileMs;
  const desktopPct = splitTotal > 0 ? Math.round((summary.desktopMs / splitTotal) * 100) : 0;
  const mobilePct = splitTotal > 0 ? 100 - desktopPct : 0;

  return (
    <div className="mx-auto max-w-[960px] px-(--body-gutter) pt-5 pb-12">
      {/* Header */}
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <h1
            className="font-[800] text-[28px] leading-[1.12] tracking-[-0.03em] text-primary max-sm:text-[23px]"
            style={{ fontFamily: 'var(--font-display)' }}
          >
            Replay
          </h1>
          <p className="mt-1 type-callout text-secondary">
            Combined listening stats from Desktop, Web, and Android.
          </p>
        </div>

        <div
          className="inline-flex rounded-pill border border-(--panel-stroke) bg-quinary p-[3px]"
          role="tablist"
          aria-label="Replay period"
        >
          {PERIODS.map((p) => (
            <button
              key={p.id}
              type="button"
              role="tab"
              aria-selected={period === p.id}
              onClick={() => setPeriod(p.id)}
              className={`h-7 cursor-pointer rounded-pill px-3 type-callout-medium transition-colors ${
                period === p.id
                  ? 'bg-quaternary text-primary [box-shadow:var(--field-edge)]'
                  : 'text-secondary hover:text-primary'
              }`}
            >
              {p.label}
            </button>
          ))}
        </div>
      </div>

      {!summary.hasData ? (
        <div className="mt-8 rounded-[16px] border border-(--panel-stroke) bg-quinary px-6 py-12 text-center">
          <div className="mx-auto grid size-12 place-items-center rounded-full bg-quaternary text-secondary">
            <BarChart3 size={22} />
          </div>
          <h2 className="mt-3.5 type-title-2-emphasized text-primary">No listening data yet</h2>
          <p className="mx-auto mt-1.5 max-w-[400px] type-callout text-secondary">
            Play songs on Desktop, Web, or Android and your combined Replay stats will appear here automatically.
          </p>
          <div className="mt-5 flex justify-center gap-2">
            <PrefetchLink
              to="/home"
              className="inline-flex h-8 items-center rounded-pill bg-pill-bg px-4 type-callout-emphasized text-pill"
            >
              Explore music
            </PrefetchLink>
            <PrefetchLink
              to="/profile"
              className="inline-flex h-8 items-center rounded-pill border border-(--panel-stroke) bg-quaternary px-4 type-callout-medium text-primary"
            >
              Sign in to sync
            </PrefetchLink>
          </div>
        </div>
      ) : (
        <>
          {/* 3-Column Bento Summary */}
          <div className="mt-6 grid grid-cols-3 gap-3 max-md:grid-cols-1">
            <div className="flex min-h-[126px] flex-col justify-between rounded-[14px] border border-(--panel-stroke) bg-quinary p-4">
              <p className="type-caption-2 font-semibold uppercase tracking-[0.08em] text-secondary">Playtime</p>
              <p
                className="font-[800] text-[30px] leading-none tracking-[-0.03em] tabular-nums text-primary"
                style={{ fontFamily: 'var(--font-display)' }}
              >
                {formatHoursMinutes(summary.totalMs)}
              </p>
              <p className="type-callout text-secondary">
                {summary.totalPlays} plays
                {summary.desktopMs > 0 && summary.mobileMs > 0
                  ? ` · Desktop ${desktopPct}% · Mobile ${mobilePct}%`
                  : summary.deviceCount > 1
                    ? ` · ${summary.deviceCount} devices`
                    : ''}
              </p>
            </div>

            <div
              className="flex min-h-[126px] items-center gap-3.5 rounded-[14px] border border-(--panel-stroke) p-4"
              style={{
                background:
                  'linear-gradient(135deg, rgba(var(--cover-r), var(--cover-g), var(--cover-b), calc(var(--wash-strength) * 0.65)) 0%, var(--systemQuinary) 100%)',
              }}
            >
              <div className="size-[64px] flex-none overflow-hidden rounded-full bg-quaternary">
                <Artwork src={summary.topArtist?.art ?? null} displayWidth={64} radius="999px" />
              </div>
              <div className="min-w-0 flex-1">
                <p className="type-caption-2 font-semibold uppercase tracking-[0.08em] text-secondary">Top Artist</p>
                <p
                  className="mt-1 truncate font-[800] text-[17px] leading-tight tracking-[-0.02em] text-primary"
                  style={{ fontFamily: 'var(--font-display)' }}
                >
                  {summary.topArtist?.name ?? '—'}
                </p>
                <p className="mt-0.5 truncate type-callout text-secondary">
                  {summary.topArtist
                    ? `${formatHoursMinutes(summary.topArtist.ms)} · ${summary.topArtist.plays} plays`
                    : 'Keep listening'}
                </p>
              </div>
            </div>

            <div className="flex min-h-[126px] flex-col justify-between rounded-[14px] border border-(--panel-stroke) bg-quinary p-4">
              <p className="type-caption-2 font-semibold uppercase tracking-[0.08em] text-secondary">Peak Hour</p>
              <p
                className="font-[800] text-[30px] leading-none tracking-[-0.03em] tabular-nums text-primary"
                style={{ fontFamily: 'var(--font-display)' }}
              >
                {summary.peakHour !== null ? `${String(summary.peakHour).padStart(2, '0')}:00` : '—'}
              </p>
              <p className="type-callout text-secondary">
                {summary.peakHour !== null ? 'Most active listening window' : 'Based on monthly activity'}
              </p>
            </div>
          </div>

          {/* 24-Hour Listening Activity */}
          {period !== 'week' && summary.hours.some((h) => h > 0) && (
            <section className="mt-5 rounded-[14px] border border-(--panel-stroke) bg-quinary p-5">
              <div className="flex items-baseline justify-between gap-2">
                <h2 className="type-title-3-emphasized text-primary">Listening Activity (24h)</h2>
                {summary.peakHour !== null && (
                  <span className="type-callout text-secondary">
                    Peak at {String(summary.peakHour).padStart(2, '0')}:00
                  </span>
                )}
              </div>
              <div className="mt-4 grid h-[108px] grid-cols-24 items-end gap-1.5" aria-label="Hourly activity chart">
                {summary.hours.map((ms, h) => {
                  const ratio = ms / maxHour;
                  const pct = ms > 0 ? Math.max(8, Math.round(ratio * 100)) : 4;
                  const isPeak = ratio >= 0.78 && ms > 0;
                  return (
                    <div
                      key={h}
                      title={`${String(h).padStart(2, '0')}:00 — ${formatHoursMinutes(ms)}`}
                      className={`w-full rounded-t-[4px] rounded-b-[2px] transition-[height,background-color] duration-300 ${
                        isPeak ? 'bg-key' : ms > 0 ? 'bg-quaternary' : 'bg-quinary'
                      }`}
                      style={{ height: `${pct}%` }}
                    />
                  );
                })}
              </div>
              <div className="mt-2 flex justify-between tabular-nums type-caption-2 text-tertiary">
                <span>00:00</span>
                <span>06:00</span>
                <span>12:00</span>
                <span>18:00</span>
                <span>23:00</span>
              </div>
            </section>
          )}

          {/* Top Songs */}
          {summary.topSongs.length > 0 && (
            <section className="mt-7">
              <h2 className="mb-3 type-title-2-emphasized text-primary">Top Songs</h2>
              <div className="space-y-1">
                {summary.topSongs.map((song, idx) => {
                  const fillPct = Math.max(6, Math.round((song.ms / maxSongMs) * 100));
                  return (
                    <button
                      key={song.id}
                      type="button"
                      onClick={() =>
                        playTracks(
                          summary.topSongs.map(songToTrack),
                          idx,
                          { title: `Replay · ${PERIODS.find((p) => p.id === period)?.label ?? ''}`, type: 'library', id: 'replay' },
                        )
                      }
                      className="group grid w-full grid-cols-[26px_42px_minmax(0,1fr)_120px_64px] items-center gap-3 rounded-[10px] px-2.5 py-2 text-left transition-colors hover:bg-quinary max-sm:grid-cols-[22px_40px_minmax(0,1fr)_54px]"
                    >
                      <span className="grid place-items-center tabular-nums type-callout text-tertiary">
                        <span className="group-hover:hidden">{idx + 1}</span>
                        <Play size={13} fill="currentColor" className="hidden text-primary group-hover:block" />
                      </span>
                      <div className="size-[42px] overflow-hidden rounded-[7px] bg-quaternary max-sm:size-10">
                        <Artwork src={song.art} displayWidth={42} radius="7px" />
                      </div>
                      <div className="min-w-0">
                        <p className="truncate type-body-emphasized text-primary">{song.title}</p>
                        <p className="truncate type-callout text-secondary">{song.artist || 'Unknown Artist'}</p>
                      </div>
                      <div className="h-[5px] overflow-hidden rounded-full bg-quinary max-sm:hidden">
                        <div className="h-full rounded-full bg-key" style={{ width: `${fillPct}%` }} />
                      </div>
                      <span className="text-right tabular-nums type-callout text-secondary">
                        {song.plays > 0 ? `${song.plays} plays` : formatHoursMinutes(song.ms)}
                      </span>
                    </button>
                  );
                })}
              </div>
            </section>
          )}
        </>
      )}
    </div>
  );
}
