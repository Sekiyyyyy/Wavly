import { ListMusic } from 'lucide-react';
import type { Track } from '@/data/music/types';

/**
 * Renders a playlist's square artwork cleanly:
 * 1. Custom cover image (uploaded photo or image URL)
 * 2. Automatic 2x2 artwork mosaic when 4+ distinct track covers exist
 * 3. First available track artwork
 * 4. Quiet obsidian music placeholder
 */
export function PlaylistCover({
  coverImage,
  tracks,
  iconSize = 36,
  className = '',
}: {
  coverImage?: string | null;
  tracks: Track[];
  iconSize?: number;
  className?: string;
}) {
  if (coverImage) {
    return (
      <div className={`relative overflow-hidden bg-quinary ${className}`}>
        <img src={coverImage} alt="" className="size-full object-cover" referrerPolicy="no-referrer" />
      </div>
    );
  }

  const distinctThumbs: string[] = [];
  for (const t of tracks) {
    if (t.thumbnail && !distinctThumbs.includes(t.thumbnail)) {
      distinctThumbs.push(t.thumbnail);
      if (distinctThumbs.length === 4) break;
    }
  }

  if (distinctThumbs.length === 4) {
    return (
      <div className={`relative grid grid-cols-2 grid-rows-2 overflow-hidden bg-quinary ${className}`}>
        {distinctThumbs.map((src, i) => (
          <img key={`${src}-${i}`} src={src} alt="" className="size-full object-cover" referrerPolicy="no-referrer" />
        ))}
      </div>
    );
  }

  if (distinctThumbs[0]) {
    return (
      <div className={`relative overflow-hidden bg-quinary ${className}`}>
        <img src={distinctThumbs[0]} alt="" className="size-full object-cover" referrerPolicy="no-referrer" />
      </div>
    );
  }

  return (
    <div className={`relative grid place-items-center overflow-hidden bg-quinary text-tertiary ${className}`}>
      <ListMusic size={iconSize} strokeWidth={1.7} />
    </div>
  );
}
