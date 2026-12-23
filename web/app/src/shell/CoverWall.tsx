import { useInfiniteQuery } from '@tanstack/react-query';
import { useEffect, useState, type CSSProperties } from 'react';
import { homeQuery } from '@/data/music/queries';
import { artworkAtPixels } from '@/lib/artwork';
import { useArtworkColor } from '@/lib/artworkColor';
import { useLocalLibrary } from '@/state/localLibrary';
import { usePlayer } from '@/state/player';
import { usePreferences } from '@/state/preferences';
import { useTheme } from '@/state/theme';

/**
 * The cover with its colours run into each other. Shrinking it and letting the canvas smooth it back
 * up in steps blurs it once; a CSS blur as large as the window would cost the GPU on every scrolled frame.
 */
function drawWall(canvas: HTMLCanvasElement | null, cover: HTMLImageElement): void {
  const ctx = canvas?.getContext('2d');
  if (!canvas || !ctx) return;
  const step = document.createElement('canvas');
  const small = step.getContext('2d');
  if (!small) return;
  step.width = step.height = 96;
  small.imageSmoothingQuality = 'high';
  small.drawImage(cover, 0, 0, 6, 6);
  for (const size of [6, 12, 24, 48]) small.drawImage(step, 0, 0, size, size, 0, 0, size * 2, size * 2);
  ctx.drawImage(step, 4, 4, 88, 88, 0, 0, canvas.width, canvas.height);
}

/** The cover that sets the colours of the app: the one that plays, the last one that did, or the first on Home. */
export function useAmbientCover(): string | null {
  const playing = usePlayer((s) => s.nowPlaying?.artworkUrl ?? null);
  const last = useLocalLibrary((s) => s.history[0]?.thumbnail ?? null);
  // Reads what Home has loaded, and loads nothing itself.
  const { data: first } = useInfiniteQuery({
    ...homeQuery(),
    enabled: false,
    select: (home) => home.pages[0]?.data.flatMap((shelf) => shelf.items).find((item) => item.thumbnail && !item.wide)?.thumbnail ?? null,
  });
  return playing ?? last ?? first ?? null;
}

/** What the glass panels stand in front of. */
export function CoverWall() {
  const surface = useTheme((s) => s.surface);
  const wall = usePreferences((s) => s.coverWall);
  const cover = useAmbientCover();
  const url = surface === 'glass' && wall ? cover : null;
  const [r, g, b] = useArtworkColor(url)?.rgb ?? [0, 0, 0];
  // Bright covers get a stronger veil, as strong as grey text on glass needs.
  const light = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  const veil = 1 - 0.5 * Math.min(1, 104 / Math.max(light, 1));
  // The new cover fades in over the one before it.
  const [covers, setCovers] = useState<HTMLImageElement[]>([]);

  useEffect(() => {
    if (!url) {
      setCovers([]);
      return;
    }
    let active = true;
    const image = new Image();
    image.referrerPolicy = 'no-referrer';
    // 60px: a size the CDN has cached (lib/artwork.ts).
    image.src = artworkAtPixels(url, 60);
    image
      .decode()
      .then(() => {
        if (active) setCovers((shown) => [...shown.slice(-1), image]);
      })
      .catch(() => {
        // Without the cover the plain wash of the theme stays.
      });
    return () => {
      active = false;
    };
  }, [url]);

  if (surface !== 'glass') return null;
  return (
    <div className="wavly-wall" style={{ '--wall-dim': veil.toFixed(2) } as CSSProperties} aria-hidden="true">
      <div className="size-full opacity-(--wall-opacity)">
        {covers.map((cover) => (
          <canvas
            key={cover.src}
            ref={(el) => drawWall(el, cover)}
            width={96}
            height={96}
            className="absolute inset-0 size-full animate-[fade-in_0.5s_ease-out]"
          />
        ))}
      </div>
    </div>
  );
}
