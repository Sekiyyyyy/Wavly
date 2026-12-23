import { ArrowDown, ArrowUp, X } from 'lucide-react';
import { useEffect } from 'react';
import { createPortal } from 'react-dom';
import { useLyricsSettings } from '@/lyrics/settings';
import { sourceById } from '@/lyrics/sources';

const section = 'mx-1 mt-[18px] mb-1.5 type-subhead-emphasized uppercase text-secondary';
const note = 'mx-1 mb-2 type-callout text-secondary';
const group = 'overflow-hidden rounded-[10px] bg-quinary';
const row = 'flex items-center gap-2 py-2 pr-2.5 pl-3';
const toggle = 'flex min-w-0 flex-1 cursor-pointer items-center gap-2.5';
const checkbox = 'size-4 accent-key';
const moveButton = 'grid size-[26px] place-items-center rounded-[6px] text-secondary enabled:hover:bg-quaternary disabled:opacity-30';

/**
 * Lyric provider settings: reorder providers, prefer syllable timing,
 * and toggle automatic Indonesian translation for foreign lyrics.
 */
export function LyricsSettings({ onClose }: { onClose: () => void }) {
  const { order, disabled, preferSyllables, autoTranslateId, setEnabled, move, setPreferSyllables, setAutoTranslateId, reset } =
    useLyricsSettings();

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onClose();
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onClose]);

  return createPortal(
    <div className="fixed inset-0 z-(--z-modal) grid animate-fade place-items-center bg-black/50 backdrop-blur-xl" onPointerDown={(e) => e.target === e.currentTarget && onClose()}>
      <div
        className="flex max-h-[min(720px,calc(100vh-48px))] w-[min(520px,calc(100vw-32px))] animate-zoom flex-col rounded-[18px] wavly-dialog"
        role="dialog"
        aria-modal="true"
        aria-label="Lyric settings"
      >
        <header className="flex items-center justify-between px-5 pt-[18px] pb-2">
          <h2 className="type-title-2-emphasized">Lyrics</h2>
          <button className="grid size-[30px] place-items-center rounded-full text-secondary hover:bg-quinary hover:text-primary" aria-label="Close" onClick={onClose}>
            <X size={16} />
          </button>
        </header>

        <div className="overflow-y-auto px-5 pb-5">
          <h3 className={section}>Translation</h3>
          <label className={`${group} ${toggle} py-2.5 pr-3 pl-3`}>
            <input
              type="checkbox"
              className={checkbox}
              checked={autoTranslateId}
              onChange={(e) => setAutoTranslateId(e.currentTarget.checked)}
            />
            <span className="flex min-w-0 flex-col">
              <span className="type-body-emphasized">Translate lyrics to Indonesian</span>
              <span className="type-callout text-secondary">
                Automatically translate non-Indonesian lyrics into Bahasa Indonesia underneath each line.
              </span>
            </span>
          </label>

          <h3 className={section}>Providers</h3>
          <p className={note}>Asked all at once; the first in this order with word-timed lyrics wins.</p>
          <ol className={group}>
            {order.map((id, index) => {
              const source = sourceById(id)!;
              const on = !disabled.includes(id);
              return (
                <li key={id} className={`${row} [&+&]:border-t-[0.5px] [&+&]:border-t-divider`}>
                  <label className={toggle}>
                    <input type="checkbox" className={checkbox} checked={on} onChange={(e) => setEnabled(id, e.currentTarget.checked)} />
                    <span className="flex min-w-0 flex-col">
                      <span className="type-body-emphasized">{source.label}</span>
                      <span className="truncate type-callout text-secondary">{source.detail}</span>
                    </span>
                  </label>
                  <span className="flex gap-0.5">
                    <button className={moveButton} aria-label={`Move ${source.label} up`} disabled={index === 0} onClick={() => move(id, -1)}>
                      <ArrowUp size={14} />
                    </button>
                    <button className={moveButton} aria-label={`Move ${source.label} down`} disabled={index === order.length - 1} onClick={() => move(id, 1)}>
                      <ArrowDown size={14} />
                    </button>
                  </span>
                </li>
              );
            })}
          </ol>

          <label className={`${group} ${toggle} mt-3 py-2 pr-2.5 pl-3`}>
            <input type="checkbox" className={checkbox} checked={preferSyllables} onChange={(e) => setPreferSyllables(e.currentTarget.checked)} />
            <span className="flex min-w-0 flex-col">
              <span className="type-body-emphasized">Prefer syllable timing</span>
              <span className="truncate type-callout text-secondary">Keep looking past a line-timed answer for a word-timed one.</span>
            </span>
          </label>

          <button className="mt-[18px] type-callout-emphasized text-key" onClick={reset}>
            Restore Defaults
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
