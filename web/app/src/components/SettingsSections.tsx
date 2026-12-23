import { Copy, Minus, Plus } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { Toggle } from '@/pages/IntegrationSettings';
import { settingsUi } from '@/pages/settingsStyles';
import { useLyricsSettings } from '@/lyrics/settings';
import { sourceById } from '@/lyrics/sources';
import { LyricsSettings } from '@/shell/LyricsSettings';
import { AUTOMIX_BARS } from '@/playback/automix/choices';
import { useAppUpdate } from '@/state/appUpdate';
import { CROSSFADE_CHOICES, usePlayer } from '@/state/player';
import { LYRIC_OFFSET_LIMIT, usePreferences } from '@/state/preferences';
import { useTheme } from '@/state/theme';
import { Segmented } from './Segmented';
import { Select } from './Select';

/** A row with a control at its end that is not a switch. */
export function SettingRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className={`${settingsUi.row} flex-wrap gap-x-4 gap-y-2`}>
      <span>{label}</span>
      {children}
    </div>
  );
}

const pill =
  'inline-flex h-[34px] cursor-pointer items-center gap-1.5 rounded-pill bg-quinary px-4 type-callout-medium text-primary transition-colors hover:bg-quaternary';

export function PlaybackSection() {
  const { autoplay, crossfadeSec, automix, automixBars, showNerdStats, repeat, shuffle, volume, muted, stream } = usePlayerFields();
  const { setAutoplay, setCrossfade, setAutomix, setAutomixBars, setShowNerdStats, toggleShuffle, cycleRepeat, setVolume } =
    usePlayer.getState();
  const dataSaver = usePreferences((s) => s.dataSaver);
  const change = usePreferences((s) => s.change);

  return (
    <>
      <h2 className={settingsUi.sectionHeader}>Playback</h2>
      <section className={settingsUi.group}>
        <SettingRow label="Volume">
          <input
            type="range"
            min={0}
            max={1}
            step={0.01}
            value={muted ? 0 : volume}
            aria-label="Volume"
            onChange={(e) => setVolume(Number(e.currentTarget.value))}
            className="h-1 w-[min(280px,100%)] cursor-pointer accent-key"
          />
        </SettingRow>
        <SettingRow label="Streaming quality">
          <Segmented
            label="Streaming quality"
            value={dataSaver ? 'low' : 'high'}
            options={[
              { value: 'high', label: 'High' },
              { value: 'low', label: 'Data saver' },
            ]}
            onChange={(value) => change({ dataSaver: value === 'low' })}
          />
        </SettingRow>
        <p data-note className={settingsUi.note}>
          {stream?.codec
            ? `Playing: ${stream.codec}${stream.bitrateKbps ? ` at ${stream.bitrateKbps} kbps` : ''}. A change counts from the next song.`
            : 'A change counts from the next song.'}
        </p>
        <SettingRow label="Repeat">
          <Segmented
            label="Repeat"
            value={repeat}
            options={[
              { value: 'off', label: 'Off' },
              { value: 'all', label: 'All' },
              { value: 'one', label: 'One' },
            ]}
            onChange={(value) => {
              // The player only knows how to go on to the next one.
              for (let i = 0; i < 3 && usePlayer.getState().repeat !== value; i++) cycleRepeat();
            }}
          />
        </SettingRow>
        <Toggle label="Shuffle" checked={shuffle} onChange={toggleShuffle} />
        <Toggle label="AutoPlay" detail="When the queue ends, keep playing similar music." checked={autoplay} onChange={setAutoplay} />
        <SettingRow label="Crossfade">
          <Segmented
            label="Crossfade"
            value={automix ? -1 : crossfadeSec}
            options={CROSSFADE_CHOICES.map((seconds) => ({ value: seconds as number, label: seconds === 0 ? 'Off' : `${seconds} s` }))}
            onChange={setCrossfade}
          />
        </SettingRow>
        <Toggle
          label="AutoMix"
          detail="Finds each song’s tempo, key and phrases, and blends on the beat instead of a plain crossfade."
          checked={automix}
          onChange={setAutomix}
        />
        {automix && (
          <SettingRow label="Blend length">
            <Select
              label="Blend length"
              value={automixBars}
              options={AUTOMIX_BARS.map((bars) => ({ value: bars, label: `Up to ${bars} bars` }))}
              onChange={setAutomixBars}
            />
          </SettingRow>
        )}
        <Toggle
          label="Stats for nerds"
          detail="Codec, bitrate and sample rate in the full screen player, and what AutoMix is doing."
          checked={showNerdStats}
          onChange={setShowNerdStats}
        />
      </section>
      {automix && <p className={settingsUi.footer}>AutoMix is based on AutoMix by David Finnegan (AGPL-3.0).</p>}
    </>
  );
}

function usePlayerFields() {
  return {
    autoplay: usePlayer((s) => s.autoplay),
    crossfadeSec: usePlayer((s) => s.crossfadeSec),
    automix: usePlayer((s) => s.automix),
    automixBars: usePlayer((s) => s.automixBars),
    showNerdStats: usePlayer((s) => s.showNerdStats),
    repeat: usePlayer((s) => s.repeat),
    shuffle: usePlayer((s) => s.shuffle),
    volume: usePlayer((s) => s.volume),
    muted: usePlayer((s) => s.muted),
    stream: usePlayer((s) => s.nowPlaying?.stream ?? null),
  };
}

export function LyricsSection() {
  const { lyricSize, lyricSweep, lyricOffsetMs, change } = usePreferences();
  const { order, disabled, autoTranslateId, setAutoTranslateId } = useLyricsSettings();
  const [sources, setSources] = useState(false);
  const first = order.find((id) => !disabled.includes(id));
  const shift = (by: number) => change({ lyricOffsetMs: Math.min(LYRIC_OFFSET_LIMIT, Math.max(-LYRIC_OFFSET_LIMIT, usePreferences.getState().lyricOffsetMs + by)) });

  return (
    <>
      <h2 className={settingsUi.sectionHeader}>Lyrics</h2>
      <section className={settingsUi.group}>
        <SettingRow label="Text size">
          <Segmented
            label="Text size"
            value={lyricSize}
            options={[
              { value: 0, label: 'Small' },
              { value: 1, label: 'Normal' },
              { value: 2, label: 'Large' },
            ]}
            onChange={(value) => change({ lyricSize: value })}
          />
        </SettingRow>
        <Toggle label="Indonesian translation" checked={autoTranslateId} onChange={setAutoTranslateId} />
        <SettingRow label="Lyric sources">
          <button type="button" className={pill} onClick={() => setSources(true)}>
            {first ? `${sourceById(first)?.label} first` : 'None'}
          </button>
        </SettingRow>
        <Toggle label="Progressive highlight" checked={lyricSweep} onChange={(on) => change({ lyricSweep: on })} />
        <SettingRow label="Timing adjustment">
          <span className="flex items-center gap-2">
            <button type="button" className={`${pill} w-[34px] justify-center px-0`} aria-label="Delay by 100 ms" onClick={() => shift(-100)}>
              <Minus size={15} />
            </button>
            <button
              type="button"
              className={`${pill} min-w-[104px] justify-center tabular-nums`}
              title="Back to 0"
              onClick={() => change({ lyricOffsetMs: 0 })}
            >
              {lyricOffsetMs > 0 ? '+' : ''}
              {lyricOffsetMs} ms
            </button>
            <button type="button" className={`${pill} w-[34px] justify-center px-0`} aria-label="Advance by 100 ms" onClick={() => shift(100)}>
              <Plus size={15} />
            </button>
          </span>
        </SettingRow>
      </section>
      {sources && <LyricsSettings onClose={() => setSources(false)} />}
    </>
  );
}

const SHORTCUTS: [string, string][] = [
  ['Space', 'Play or pause'],
  ['Ctrl ← →', 'Previous or next'],
  ['Shift ← →', '5 seconds back or ahead'],
  ['Ctrl ↑ ↓', 'Volume'],
  ['M', 'Mute'],
  ['Ctrl K or /', 'Search'],
  ['L', 'Lyrics'],
  ['Q', 'Queue'],
  ['F', 'Full screen player'],
  ['Esc', 'Close'],
];

export function KeyboardSection() {
  return (
    <>
      <h2 className={settingsUi.sectionHeader}>Keyboard</h2>
      <dl className="grid grid-cols-2 gap-x-6 gap-y-2.5 px-1 type-body max-sm:grid-cols-1">
        {SHORTCUTS.map(([keys, what]) => (
          <div key={keys} className="grid grid-cols-[104px_1fr]">
            <dt className="font-medium text-primary">{keys}</dt>
            <dd className="text-secondary">{what}</dd>
          </div>
        ))}
      </dl>
    </>
  );
}

/** What a bug report needs: this build, the browser, and how playback does. No account, file or song names. */
function debugInfo(version: string): string {
  const { theme, surface } = useTheme.getState();
  const { status, nowPlaying, crossfadeSec, automix } = usePlayer.getState();
  const { coverWall, artwork, dataSaver, reduceMotion, customCssOn, lyricSize, lyricSweep, lyricOffsetMs } = usePreferences.getState();
  return [
    `Wavly web ${version}`,
    `Browser: ${navigator.userAgent}`,
    `Window: ${window.innerWidth} x ${window.innerHeight} at ${window.devicePixelRatio}`,
    `Look: ${theme}, ${surface}, cover ${coverWall ? 'on' : 'off'}, artwork ${artwork}, motion ${reduceMotion ? 'reduced' : 'full'}, custom CSS ${customCssOn ? 'on' : 'off'}`,
    `Playback: ${status}, ${nowPlaying?.stream ? `${nowPlaying.stream.codec} ${nowPlaying.stream.bitrateKbps ?? '?'} kbps, ${nowPlaying.stream.mode}` : 'no stream'}, crossfade ${automix ? 'AutoMix' : `${crossfadeSec} s`}, ${dataSaver ? 'data saver' : 'high quality'}`,
    `Lyrics: size ${lyricSize}, sweep ${lyricSweep ? 'on' : 'off'}, ${lyricOffsetMs} ms`,
  ].join('\n');
}

export function DebugInfoRow() {
  const version = useAppUpdate((s) => s.currentVersion);
  const [copied, setCopied] = useState(false);
  return (
    <>
      <SettingRow label="Debug info">
        <button
          type="button"
          className={pill}
          onClick={() =>
            void navigator.clipboard.writeText(debugInfo(version)).then(
              () => setCopied(true),
              () => setCopied(false),
            )
          }
        >
          <Copy size={14} />
          {copied ? 'Copied' : 'Copy debug info'}
        </button>
      </SettingRow>
      <p data-note className={settingsUi.note}>For bug reports: this build, your browser and how playback does. No account, file or song names.</p>
    </>
  );
}
