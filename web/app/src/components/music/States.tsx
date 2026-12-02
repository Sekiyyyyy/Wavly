import { LogoMark } from '@/components/icons/LogoMark';

/** Wavly Obsidian & Sonic Glass state card styles. */
export const stateStyles = {
  state: 'mx-auto my-12 flex max-w-[460px] flex-col items-center gap-2.5 rounded-[20px] wavly-sonic-card px-7 py-8 text-center',
  title: 'type-title-2-emphasized text-primary',
  detail: 'type-body-tall text-secondary',
  button:
    'mt-3 inline-flex h-9 items-center rounded-pill wavly-gradient-bg px-5 type-body-emphasized text-white shadow-[var(--wavly-glow-shadow)] transition-transform hover:scale-[1.02]',
};

/** Shown only if the Wavly Direct Stream server endpoint is unreachable (e.g. opened as raw static HTML). */
export function NeedsExtension({ what = 'YouTube Music' }: { what?: string }) {
  return (
    <div className="px-(--body-gutter)">
      <div className={stateStyles.state}>
        <div className="mb-1 grid size-12 place-items-center rounded-[14px] border border-divider bg-quinary">
          <LogoMark size={28} variant="accent" />
        </div>
        <p className={stateStyles.title}>Wavly Direct Stream Server Offline</p>
        <p className={stateStyles.detail}>
          Start Wavly via <code>Start-Wavly.bat</code>, <code>node start-server.mjs</code>, or deploy with the included Vercel proxy so {what} can stream without any browser extension.
        </p>
        <button type="button" onClick={() => window.location.reload()} className={stateStyles.button}>
          Retry Connection
        </button>
      </div>
    </div>
  );
}

export function LoadError({ error, onRetry }: { error: unknown; onRetry: () => void }) {
  return (
    <div className="px-(--body-gutter)">
      <div className={stateStyles.state}>
        <p className={stateStyles.title}>Couldn’t load this page</p>
        <p className={stateStyles.detail}>{error instanceof Error ? error.message : String(error)}</p>
        <button className={stateStyles.button} onClick={onRetry}>
          Try Again
        </button>
      </div>
    </div>
  );
}

export function EmptyState({ title, detail }: { title: string; detail?: string }) {
  return (
    <div className="px-(--body-gutter)">
      <div className={stateStyles.state}>
        <p className={stateStyles.title}>{title}</p>
        {detail && <p className={stateStyles.detail}>{detail}</p>}
      </div>
    </div>
  );
}

export function LoadMoreError({ onRetry }: { onRetry: () => void }) {
  return (
    <div className="flex items-center justify-center gap-2.5 px-(--body-gutter) pt-6 pb-10 type-callout text-secondary">
      <span>Couldn’t load more.</span>
      <button className="type-callout-emphasized text-key" onClick={onRetry}>
        Try Again
      </button>
    </div>
  );
}
