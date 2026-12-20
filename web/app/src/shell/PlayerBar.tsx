import { Music2 } from 'lucide-react';
import { useState } from 'react';
import {
  BackwardIcon,
  ForwardIcon,
  LyricsActiveIcon,
  LyricsIcon,
  PauseIcon,
  PlayIcon,
  RepeatIcon,
  RepeatOneIcon,
  ShuffleIcon,
  UpNextIcon,
} from '@/components/icons/Transport';
import { FavoriteButton } from '@/components/music/FavoriteButton';
import { OfflineDownloadButton } from '@/components/music/OfflineDownloadButton';
import { TrackMenu } from '@/components/music/TrackMenu';
import { sizedArtwork } from '@/lib/artwork';
import { usePlayer } from '@/state/player';
import { useUi } from '@/state/ui';
import { Lcd } from './Lcd';
import { useScrubber } from './useScrubber';
import { fadeForVolume, VolumeControl } from './VolumeControl';

const control = 'grid place-items-center rounded-[6px] disabled:opacity-40';
const toggle = `${control} size-7 text-secondary aria-pressed:text-key`;
const transport = `${control} size-7 text-primary`;
const action = 'grid h-7 w-6 place-items-center rounded-[4px] text-primary aria-pressed:text-key';
const fading = `${action} ${fadeForVolume}`;

/** Floating glass mini-player bar shown on mobile viewports (< 484px) with full prev/play/next + draggable seek bar. */
function MobileMiniPlayer() {
  const nowPlaying = usePlayer((s) => s.nowPlaying);
  const playing = usePlayer((s) => s.status === 'playing' || s.status === 'buffering');
  const hasNext = usePlayer((s) => s.index + 1 < s.queue.length || s.repeat !== 'off' || (s.autoplay && s.index >= 0));
  const track = usePlayer((s) => {
    const entry = s.queue[s.index]?.track;
    return entry && entry.videoId === s.nowPlaying?.videoId ? entry : null;
  });
  const setFullScreen = useUi((s) => s.setFullScreen);
  const { togglePlay, next, previous } = usePlayer.getState();
  const { bar, elapsed, remaining, dragging, handlers } = useScrubber();

  if (!nowPlaying) return null;

  return (
    <div
      className="pointer-events-none fixed right-2.5 bottom-[max(10px,env(safe-area-inset-bottom))] left-2.5 z-[calc(var(--z-web-chrome)-1)] hidden max-sm:block"
      role="region"
      aria-label="Mobile Player"
    >
      <div
        className="glass-pill pointer-events-auto relative flex flex-col overflow-hidden rounded-[18px] px-2.5 pt-2 pb-1.5"
        data-playing={playing ? 'true' : undefined}
        data-dragging={dragging || undefined}
      >
        {/* Row 1: Artwork + Title/Artist + Like + Prev / Play-Pause / Next */}
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setFullScreen(true)}
            className="flex min-w-0 flex-1 items-center gap-2.5 text-left"
            aria-label={`Open full screen player for ${nowPlaying.title}`}
          >
            <div className="relative size-10 flex-none overflow-hidden rounded-[9px] bg-quinary">
              {nowPlaying.artworkUrl ? (
                <img
                  src={sizedArtwork(nowPlaying.artworkUrl, 120)}
                  alt=""
                  className="size-full object-cover"
                  referrerPolicy="no-referrer"
                  decoding="async"
                />
              ) : (
                <div className="grid size-full place-items-center text-tertiary">
                  <Music2 size={17} />
                </div>
              )}
            </div>
            <div className="min-w-0 flex-1">
              <p className="truncate type-body-emphasized text-primary">{nowPlaying.title}</p>
              <p className="truncate type-callout text-secondary">{nowPlaying.artist || 'Wavly'}</p>
            </div>
          </button>

          <div className="flex flex-none items-center gap-0.5">
            <FavoriteButton
              videoId={nowPlaying.videoId}
              track={track}
              className="grid size-8 place-items-center rounded-full text-secondary active:scale-90"
              size={16}
            />
            <button
              type="button"
              className="grid size-8 place-items-center rounded-full text-primary active:scale-90"
              aria-label="Previous"
              onClick={previous}
            >
              <BackwardIcon size={22} />
            </button>
            <button
              type="button"
              className="grid size-9 place-items-center rounded-full wavly-gradient-bg text-white shadow-[0_4px_14px_rgba(250,45,85,0.35)] active:scale-92"
              aria-label={playing ? 'Pause' : 'Play'}
              onClick={togglePlay}
            >
              {playing ? <PauseIcon size={22} /> : <PlayIcon size={22} />}
            </button>
            <button
              type="button"
              className="grid size-8 place-items-center rounded-full text-primary active:scale-90 disabled:opacity-40"
              disabled={!hasNext}
              aria-label="Next"
              onClick={next}
            >
              <ForwardIcon size={22} />
            </button>
          </div>
        </div>

        {/* Row 2: Full interactive thumb scrubber (tap or drag to seek maju/mundur) */}
        <div className="mt-1 flex items-center gap-2 px-0.5">
          <span ref={elapsed} className="w-8 flex-none type-[500_10px/12px] tabular-nums text-tertiary" />
          <div
            className="group/mhit flex h-5 flex-1 cursor-pointer touch-none items-center"
            aria-label="Seek track position"
            {...handlers}
          >
            <div className="relative h-[3.5px] w-full overflow-hidden rounded-full bg-white/15 transition-[height] duration-120 group-active/mhit:h-[6px]">
              <div
                ref={bar}
                className="size-full origin-left scale-x-(--progress) wavly-gradient-bg [--progress:0]"
              />
            </div>
          </div>
          <span ref={remaining} className="w-9 flex-none text-right type-[500_10px/12px] tabular-nums text-tertiary" />
        </div>
      </div>
    </div>
  );
}

/** Floating glass player pill (desktop) + floating mini-player (mobile). */
export function PlayerBar() {
  const sidePanel = useUi((s) => s.sidePanel);
  const rightDockOpen = useUi((s) => s.rightDockOpen);
  const toggleSidePanel = useUi((s) => s.toggleSidePanel);
  const hasTrack = usePlayer((s) => s.nowPlaying !== null);
  const videoId = usePlayer((s) => s.nowPlaying?.videoId ?? null);
  const track = usePlayer((s) => {
    const entry = s.queue[s.index]?.track;
    return entry && entry.videoId === s.nowPlaying?.videoId ? entry : null;
  });
  const playing = usePlayer((s) => s.status === 'playing' || s.status === 'buffering');
  const hasNext = usePlayer((s) => s.index + 1 < s.queue.length || s.repeat !== 'off' || (s.autoplay && s.index >= 0));
  const shuffle = usePlayer((s) => s.shuffle);
  const repeat = usePlayer((s) => s.repeat);
  const { togglePlay, next, previous, toggleShuffle, cycleRepeat } = usePlayer.getState();
  const [volumeOpen, setVolumeOpen] = useState(false);

  return (
    <>
      <div
        className="pointer-events-none absolute right-(--shell-gap) bottom-[calc(var(--player-bottom-offset)+var(--shell-gap))] left-[calc(var(--web-navigation-width)+var(--shell-gap)*2)] z-[calc(var(--z-web-chrome)-1)] flex justify-center px-5 transition-[left,right] duration-(--duration-panel) ease-panel data-[panel-open=true]:right-[calc(var(--side-panel-width)+var(--shell-gap)*2)] lg:data-[dock-open=true]:right-[calc(var(--right-dock-width)+var(--shell-gap)*2)] max-sm:hidden"
        data-panel-open={sidePanel !== null}
        data-dock-open={sidePanel === null && rightDockOpen}
      >
        <div
          className="glass-pill group/pill pointer-events-auto relative grid h-(--player-pill-height) w-[min(720px,100%)] grid-cols-[192px_minmax(190px,1fr)_minmax(64px,auto)] items-center overflow-hidden rounded-pill px-4"
          data-playing={playing ? 'true' : undefined}
          role="region"
          aria-label="Player"
        >
          <div className="flex items-center justify-between pr-2">
            <button className={toggle} aria-label="Shuffle" aria-pressed={shuffle} onClick={toggleShuffle}>
              <ShuffleIcon size={28} />
            </button>
            <div className="flex items-center gap-2">
              <button className={transport} disabled={!hasTrack} aria-label="Previous" onClick={previous}>
                <BackwardIcon size={26} />
              </button>
              <button
                className="grid size-9 place-items-center rounded-full bg-pill-bg text-pill shadow-[0_4px_14px_var(--glassMaterialShadowColor)] transition-transform duration-150 hover:scale-105 active:scale-95 disabled:opacity-40 disabled:shadow-none"
                disabled={!hasTrack}
                aria-label={playing ? 'Pause' : 'Play'}
                onClick={togglePlay}
              >
                {playing ? <PauseIcon size={24} /> : <PlayIcon size={24} />}
              </button>
              <button className={transport} disabled={!hasTrack || !hasNext} aria-label="Next" onClick={next}>
                <ForwardIcon size={26} />
              </button>
            </div>
            <button
              className={toggle}
              aria-label={repeat === 'one' ? 'Repeat one' : repeat === 'all' ? 'Repeat all' : 'Repeat'}
              aria-pressed={repeat !== 'off'}
              onClick={cycleRepeat}
            >
              {repeat === 'one' ? <RepeatOneIcon size={28} /> : <RepeatIcon size={28} />}
            </button>
          </div>

          <div className="h-full min-w-0 px-4">
            <Lcd />
          </div>

          <div
            className="group/actions relative flex items-center justify-end gap-[9px]"
            data-volume-open={volumeOpen || undefined}
            onPointerLeave={() => setVolumeOpen(false)}
            onBlur={(e) => {
              if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setVolumeOpen(false);
            }}
          >
            <FavoriteButton videoId={videoId} track={track} className={fading} />
            <OfflineDownloadButton track={track} className={fading} size={16} />
            {track && <TrackMenu track={track} className={fading} placement="above-end" />}
            <button className={fading} aria-label="Lyrics" aria-pressed={sidePanel === 'lyrics'} onClick={() => toggleSidePanel('lyrics')}>
              {sidePanel === 'lyrics' ? <LyricsActiveIcon size={18} /> : <LyricsIcon size={18} />}
            </button>
            <button
              className={fading}
              aria-label="Up Next"
              aria-pressed={sidePanel === 'up-next'}
              onClick={() => toggleSidePanel('up-next')}
            >
              <UpNextIcon size={18} />
            </button>
            <VolumeControl open={volumeOpen} onOpen={() => setVolumeOpen(true)} className={action} />
          </div>
        </div>
      </div>

      <MobileMiniPlayer />
    </>
  );
}
