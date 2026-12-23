import { useId } from 'react';
import { NOTE, R1, R2, R3 } from './logoPaths';

export interface LogoMarkProps {
  size?: number;
  variant?: 'shaded' | 'accent' | 'mono';
  className?: string;
}

/**
 * Official Wavly wave-and-note logomark (viewBox 264x172).
 * Uses unique gradient IDs via React useId() so multiple marks on screen never collide.
 */
export function LogoMark({ size = 24, variant = 'shaded', className }: LogoMarkProps) {
  const uid = useId();
  const height = (size * 172) / 264;

  return (
    <svg
      aria-hidden="true"
      width={size}
      height={height}
      viewBox="0 0 264 172"
      fill="none"
      className={className}
    >
      {variant === 'accent' && (
        <defs>
          <linearGradient id={`${uid}-front`} x1="11.4" y1="157" x2="252.4" y2="12" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#FF4D7D" />
            <stop offset="48%" stopColor="#FA2D55" />
            <stop offset="100%" stopColor="#8B5CF6" />
          </linearGradient>
          <linearGradient id={`${uid}-r2`} x1="91.4" y1="134" x2="140.4" y2="68" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#7B1343" />
            <stop offset="35%" stopColor="#B91C5A" />
            <stop offset="72%" stopColor="#E62A65" />
            <stop offset="100%" stopColor="#D93B8A" />
          </linearGradient>
          <linearGradient id={`${uid}-r3`} x1="136.4" y1="118" x2="164.4" y2="84" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#58104F" />
            <stop offset="60%" stopColor="#7E2287" />
            <stop offset="100%" stopColor="#9A36B8" />
          </linearGradient>
        </defs>
      )}
      {variant === 'shaded' && (
        <defs>
          <linearGradient id={`${uid}-r2`} x1="92.4" y1="130" x2="138.4" y2="72" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="currentColor" stopOpacity="0.58" />
            <stop offset="34%" stopColor="currentColor" stopOpacity="0.78" />
            <stop offset="72%" stopColor="currentColor" stopOpacity="0.94" />
            <stop offset="100%" stopColor="currentColor" stopOpacity="1" />
          </linearGradient>
          <linearGradient id={`${uid}-r3`} x1="136.4" y1="117" x2="164.4" y2="86" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="currentColor" stopOpacity="0.48" />
            <stop offset="55%" stopColor="currentColor" stopOpacity="0.68" />
            <stop offset="100%" stopColor="currentColor" stopOpacity="0.80" />
          </linearGradient>
        </defs>
      )}

      {variant === 'mono' ? (
        <g fill="currentColor">
          <path d={R3} />
          <path d={R2} />
          <path d={R1} />
          <path d={NOTE} />
        </g>
      ) : variant === 'accent' ? (
        <g>
          <path d={R3} fill={`url(#${uid}-r3)`} />
          <path d={R2} fill={`url(#${uid}-r2)`} />
          <path d={R1} fill={`url(#${uid}-front)`} />
          <path d={NOTE} fill={`url(#${uid}-front)`} />
        </g>
      ) : (
        <g>
          <path d={R3} fill={`url(#${uid}-r3)`} />
          <path d={R2} fill={`url(#${uid}-r2)`} />
          <path d={R1} fill="currentColor" />
          <path d={NOTE} fill="currentColor" />
        </g>
      )}
    </svg>
  );
}
