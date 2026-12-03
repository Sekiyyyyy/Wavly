import { ArrowUpRight, Download, X } from 'lucide-react';
import { useNavigate } from 'react-router';
import { isInstalledNativeApp } from '@/lib/platform';
import { useAppUpdate } from '@/state/appUpdate';

/**
 * Floating glassmorphic update notification shown automatically whenever a
 * newer Wavly release is published, redirecting directly to the Download Portal.
 */
export function UpdateBanner() {
  const navigate = useNavigate();
  const updateAvailable = useAppUpdate((s) => s.updateAvailable);
  const dismissed = useAppUpdate((s) => s.dismissed);
  const latestVersion = useAppUpdate((s) => s.latestVersion);
  const dismissUpdate = useAppUpdate((s) => s.dismissUpdate);
  const openDownloadPortal = useAppUpdate((s) => s.openDownloadPortal);

  if (!updateAvailable || dismissed || !latestVersion) return null;

  const handleUpdate = () => {
    if (isInstalledNativeApp()) {
      openDownloadPortal();
    } else {
      navigate('/download');
    }
  };

  return (
    <div
      role="status"
      aria-live="polite"
      className="fixed right-4 bottom-[calc(var(--player-pill-height)+var(--player-bottom-offset)+16px)] z-[calc(var(--z-web-chrome)+10)] flex max-w-[340px] items-center gap-3 rounded-[16px] border border-key/35 bg-[rgba(18,18,26,0.92)] px-3.5 py-2.5 shadow-[0_14px_40px_rgba(0,0,0,0.55)] backdrop-blur-xl max-sm:right-3 max-sm:left-3 max-sm:max-w-none"
    >
      <div className="grid size-9 flex-none place-items-center rounded-[11px] wavly-gradient-bg text-white shadow-[var(--wavly-glow-shadow)]">
        <Download size={16} strokeWidth={2.3} />
      </div>
      <div className="min-w-0 flex-1">
        <p className="truncate type-callout-emphasized text-primary">Wavly v{latestVersion} tersedia</p>
        <p className="truncate type-caption-1 text-secondary">Unduh versi terbaru dari Download Portal</p>
      </div>
      <button
        type="button"
        onClick={handleUpdate}
        className="inline-flex h-8 flex-none cursor-pointer items-center gap-1 rounded-pill wavly-gradient-bg px-3 type-caption-1 font-semibold text-white transition-transform hover:scale-[1.03] active:scale-[0.98]"
      >
        <span>Update</span>
        <ArrowUpRight size={13} strokeWidth={2.4} />
      </button>
      <button
        type="button"
        onClick={dismissUpdate}
        aria-label="Tutup notifikasi update"
        className="grid size-6 flex-none cursor-pointer place-items-center rounded-full text-tertiary transition-colors hover:bg-quinary hover:text-primary"
      >
        <X size={14} />
      </button>
    </div>
  );
}
