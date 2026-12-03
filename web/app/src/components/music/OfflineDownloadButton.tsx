import { ArrowDownToLine, CheckCircle2, Loader2 } from 'lucide-react';
import type { Track } from '@/data/music/types';
import { useOfflineLibrary } from '@/state/offlineLibrary';
import { useUi } from '@/state/ui';

/**
 * Tactile offline download button:
 * - Idle: ArrowDownToLine -> downloads track audio into local IndexedDB
 * - Downloading: crisp animated spinner + percentage tooltip
 * - Downloaded: green CheckCircle2 (click to remove offline copy with confirmation)
 */
export function OfflineDownloadButton({
  track,
  className = 'grid size-8 flex-none place-items-center rounded-full bg-quinary text-secondary transition-colors hover:bg-quaternary hover:text-primary',
  size = 16,
  showLabel = false,
}: {
  track: Track | null | undefined;
  className?: string;
  size?: number;
  showLabel?: boolean;
}) {
  const videoId = track?.videoId ?? '';
  const downloaded = useOfflineLibrary((s) => (videoId ? s.items.some((i) => i.videoId === videoId) : false));
  const progress = useOfflineLibrary((s) => (videoId ? s.downloading[videoId] : undefined));
  const error = useOfflineLibrary((s) => (videoId ? s.errors[videoId] : undefined));
  const downloadTrack = useOfflineLibrary((s) => s.downloadTrack);
  const removeDownload = useOfflineLibrary((s) => s.removeDownload);

  if (!track || !videoId) return null;

  const isDownloading = progress !== undefined;
  const label = isDownloading
    ? `Downloading ${progress}%`
    : downloaded
      ? 'Downloaded for offline listening (click to remove)'
      : error
        ? `Retry offline download (${error})`
        : 'Download for offline listening';

  return (
    <button
      type="button"
      className={`${className} ${downloaded ? 'text-green' : ''}`}
      aria-label={label}
      title={label}
      disabled={isDownloading}
      onClick={(e) => {
        e.stopPropagation();
        if (isDownloading) return;
        if (downloaded) {
          void useUi
            .getState()
            .confirm({
              title: 'Hapus unduhan offline?',
              message: `"${track.title}" akan dihapus dari penyimpanan offline perangkat ini.`,
              confirmLabel: 'Hapus',
              danger: true,
            })
            .then((ok) => {
              if (ok) void removeDownload(videoId);
            });
        } else {
          void downloadTrack(track);
        }
      }}
    >
      {isDownloading ? (
        <Loader2 size={size} className="animate-spin text-key" />
      ) : downloaded ? (
        <CheckCircle2 size={size} strokeWidth={2.2} />
      ) : (
        <ArrowDownToLine size={size} strokeWidth={2.1} />
      )}
      {showLabel && (
        <span className="type-callout-medium">
          {isDownloading ? `${progress}%` : downloaded ? 'Offline' : 'Save Offline'}
        </span>
      )}
    </button>
  );
}
