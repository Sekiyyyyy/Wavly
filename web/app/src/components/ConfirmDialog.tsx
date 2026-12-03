import { useEffect } from 'react';
import { useUi } from '@/state/ui';

/**
 * Quiet obsidian confirmation dialog replacing native `window.confirm()`.
 * Works identically across Electron (.exe), iOS (.ipa), and Web browsers.
 */
export function ConfirmDialog() {
  const dialog = useUi((s) => s.confirmDialog);
  const resolveConfirm = useUi((s) => s.resolveConfirm);

  useEffect(() => {
    if (!dialog) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        resolveConfirm(false);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [dialog, resolveConfirm]);

  if (!dialog) return null;

  return (
    <div
      className="fixed inset-0 z-[calc(var(--z-web-chrome)+50)] grid place-items-center bg-black/70 p-4 backdrop-blur-sm"
      onClick={() => resolveConfirm(false)}
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="wavly-confirm-title"
      aria-describedby="wavly-confirm-msg"
    >
      <div
        className="w-full max-w-[380px] overflow-hidden rounded-[16px] border border-white/[0.1] bg-[#13131A] p-5 shadow-[0_24px_70px_rgba(0,0,0,0.75)]"
        onClick={(e) => e.stopPropagation()}
      >
        <h2 id="wavly-confirm-title" className="type-title-3-emphasized text-primary">
          {dialog.title}
        </h2>
        <p id="wavly-confirm-msg" className="mt-2 type-body-reduced leading-relaxed text-secondary">
          {dialog.message}
        </p>

        <div className="mt-5 flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={() => resolveConfirm(false)}
            className="h-9 cursor-pointer rounded-[10px] border border-white/[0.1] bg-white/[0.04] px-3.5 type-callout-emphasized text-secondary transition-colors hover:bg-white/[0.08] hover:text-primary"
          >
            {dialog.cancelLabel || 'Batal'}
          </button>
          <button
            type="button"
            autoFocus
            onClick={() => resolveConfirm(true)}
            className={`h-9 cursor-pointer rounded-[10px] px-4 type-callout-emphasized text-white transition-all active:scale-[0.98] ${
              dialog.danger ? 'bg-red hover:brightness-110' : 'bg-key hover:brightness-110'
            }`}
          >
            {dialog.confirmLabel || 'Lanjutkan'}
          </button>
        </div>
      </div>
    </div>
  );
}
