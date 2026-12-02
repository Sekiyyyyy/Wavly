import { useId } from 'react';

const R3 = 'M 128.40 108.00 L 154.90 74.00 L 174.40 98.00 L 143.40 130.00 Z';
const R2 =
  'M 77.90 117.00 L 110.60 71.60 C 117.20 62.20 125.80 60.00 133.20 60.00 C 142.90 60.00 151.20 65.20 158.20 76.00 L 160.90 80.20 C 154.60 79.50 150.00 83.50 146.20 89.60 L 113.20 141.50 L 78.40 147.00 Z';
const R1 =
  'M 14.70 91.00 A 23.10 23.10 0 1 1 53.80 67.20 L 97.60 133.60 C 102.20 139.80 107.80 141.50 113.20 140.20 C 108.40 148.00 100.60 156.30 90.80 159.80 C 85.80 161.30 80.20 161.50 74.70 160.50 C 64.90 158.60 56.70 153.20 50.30 144.00 Z';
const NOTE =
  'M 182.80 97.20 L 182.80 24.00 C 182.80 15.20 188.80 10.60 196.80 10.60 C 200.80 10.60 205.00 12.20 211.00 15.40 L 235.60 28.60 C 247.60 35.20 253.20 44.00 253.20 57.50 L 253.20 73.00 C 253.20 81.60 251.40 88.60 248.20 94.20 C 248.20 82.40 245.60 72.40 235.90 66.00 C 229.90 62.20 218.60 57.60 200.50 50.50 L 199.90 111.50 C 199.90 134.20 187.40 150.50 168.90 150.50 C 152.20 150.50 139.90 138.00 139.90 121.80 C 139.90 105.60 152.40 93.00 168.90 93.00 C 174.40 93.00 178.90 94.50 182.80 97.20 Z';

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
