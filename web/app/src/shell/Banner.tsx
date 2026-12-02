import { X } from 'lucide-react';
import type { ReactNode } from 'react';
import { LogoMark } from '@/components/icons/LogoMark';

interface BannerProps {
  title: string;
  detail: string;
  action: ReactNode;
  onDismiss?: () => void;
}

/**
 * Wavly Obsidian & Sonic Glass invitation strip pinned under the viewport
 * when the browser extension is not installed or on mobile browsers.
 */
export function Banner({ title, detail, action, onDismiss }: BannerProps) {
  return (
    <div
      className="relative z-(--z-web-chrome) flex min-h-[68px] items-center gap-4 border-t border-key/30 bg-[linear-gradient(95deg,#141020_0%,#290f24_48%,#161028_100%)] px-[30px] py-3 text-white max-sm:pr-4 max-sm:pl-5"
      role="region"
      aria-label={title}
    >
      <div className="hidden size-9 shrink-0 place-items-center rounded-[10px] border border-white/15 bg-white/6 sm:grid">
        <LogoMark size={22} variant="accent" />
      </div>
      <div className="min-w-0 flex-1">
        <p className="type-title-2-emphasized max-sm:type-[700_15px/20px]">{title}</p>
        <p className="mt-0.5 type-callout-medium text-[#d8d8e8] opacity-90">{detail}</p>
      </div>
      <div className="shrink-0">{action}</div>
      {onDismiss && (
        <button
          className="-mr-3.5 grid size-7 place-items-center rounded-full text-white opacity-80 transition-opacity hover:bg-[#ffffff22] hover:opacity-100"
          onClick={onDismiss}
          aria-label="Dismiss"
        >
          <X size={16} strokeWidth={2.4} />
        </button>
      )}
    </div>
  );
}

export const bannerButtonClass =
  'inline-flex h-8 items-center whitespace-nowrap rounded-pill wavly-gradient-bg px-4 type-body-emphasized text-white shadow-[var(--wavly-glow-shadow)] transition-transform hover:scale-[1.02]';
