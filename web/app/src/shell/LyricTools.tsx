import { Check, ChevronsUpDown, Loader2, Minus } from 'lucide-react';
import { useCallback, useState } from 'react';
import { Menu, MenuItem, MenuSeparator } from '@/components/Menu';
import type { SourceState } from '@/lyrics/repository';
import { useLyricsSettings } from '@/lyrics/settings';
import { sourceById, type LyricsSourceId } from '@/lyrics/sources';
import { useLyrics, useLyricsUi } from '@/lyrics/useLyrics';
import { usePlayer } from '@/state/player';
import { LyricsSettings } from './LyricsSettings';

const NO_STATES: Partial<Record<LyricsSourceId, SourceState>> = {};

/** Where the lyrics of this song come from, and whether Indonesian lines stand below them. */
export function LyricTools({ className = '', above = false }: { className?: string; above?: boolean }) {
  const videoId = usePlayer((s) => s.nowPlaying?.videoId ?? '');
  const current = useLyrics().data?.source ?? null;
  const states = useLyricsUi((s) => s.states[videoId]) ?? NO_STATES;
  const picked = useLyricsUi((s) => s.picked[videoId]);
  const pick = useLyricsUi((s) => s.pick);
  const { order, disabled, autoTranslateId, setAutoTranslateId } = useLyricsSettings();
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const [settings, setSettings] = useState(false);
  const close = useCallback(() => setAnchor(null), []);
  if (!videoId) return <div className={className} />;

  const named = sourceById(picked ?? current ?? 'lrc-red')?.label;
  const label = picked ? named : current ? `Best: ${named}` : 'Best available';

  return (
    <div className={`flex min-w-0 items-center gap-2 ${className}`}>
      <button
        type="button"
        className="flex h-[30px] w-[178px] min-w-0 shrink max-sm:w-[136px] cursor-pointer items-center justify-between gap-1.5 rounded-pill bg-(--field-bg) px-3 type-callout-medium text-primary [box-shadow:var(--field-edge)]"
        aria-haspopup="menu"
        aria-expanded={anchor !== null}
        aria-label="Lyric source"
        onClick={(e) => setAnchor(e.currentTarget)}
      >
        <span className="truncate">{label}</span>
        <ChevronsUpDown size={13} strokeWidth={2.2} className="flex-none text-secondary" />
      </button>
      <button
        type="button"
        className="h-7 w-[38px] flex-none cursor-pointer rounded-pill bg-quinary type-callout-emphasized text-secondary transition-colors hover:text-primary aria-pressed:bg-white aria-pressed:text-black"
        aria-pressed={autoTranslateId}
        aria-label="Indonesian translation"
        title={autoTranslateId ? 'Indonesian translation is on' : 'Indonesian translation is off'}
        onClick={() => setAutoTranslateId(!autoTranslateId)}
      >
        ID
      </button>
      {anchor && (
        <Menu anchor={anchor} placement={above ? 'above-start' : 'below-end'} onClose={close} label="Lyric source">
          <MenuItem checked={!picked} onSelect={() => (close(), pick(videoId, null))}>
            Best available
          </MenuItem>
          {order
            .filter((id) => !disabled.includes(id))
            .map((id) => {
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
          <MenuItem onSelect={() => (close(), setSettings(true))}>Lyric sources…</MenuItem>
        </Menu>
      )}
      {settings && <LyricsSettings onClose={() => setSettings(false)} />}
    </div>
  );
}
