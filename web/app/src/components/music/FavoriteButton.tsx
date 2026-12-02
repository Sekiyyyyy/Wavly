import { Heart } from 'lucide-react';
import type { Track } from '@/data/music/types';
import { useLocalLibrary } from '@/state/localLibrary';
import { usePlayer } from '@/state/player';

interface FavoriteButtonProps {
  videoId: string | null;
  track?: Track | null;
  className?: string;
  size?: number;
}

/**
 * Wavly Favorite button backed by Local Library (works instantly with zero login/extension).
 */
export function FavoriteButton({ videoId, track, className, size = 18 }: FavoriteButtonProps) {
  const liked = useLocalLibrary((s) => (videoId ? s.liked.some((t) => t.videoId === videoId) : false));
  const toggleLike = useLocalLibrary((s) => s.toggleLike);
  if (!videoId) return null;

  const resolveTrack = (): Track => {
    if (track && track.videoId === videoId) return track;
    const state = usePlayer.getState();
    const queueTrack = state.queue[state.index]?.track;
    if (queueTrack && queueTrack.videoId === videoId) return queueTrack;
    const np = state.nowPlaying;
    return {
      videoId,
      title: np?.title || 'Untitled Track',
      artists: np?.artist ? [{ name: np.artist, id: null }] : [],
      album: null,
      durationSec: np?.durationSec || null,
      explicit: false,
      thumbnail: np?.artworkUrl ?? null,
      index: null,
      plays: null,
    };
  };

  return (
    <button
      className={className}
      aria-label={liked ? 'Remove from Liked Songs' : 'Add to Liked Songs'}
      aria-pressed={liked}
      onClick={(event) => {
        event.stopPropagation();
        toggleLike(resolveTrack());
      }}
    >
      <Heart
        size={size}
        strokeWidth={2}
        className={liked ? 'text-key' : undefined}
        fill={liked ? 'currentColor' : 'none'}
      />
    </button>
  );
}
