import type { SVGProps } from 'react';

type MarkProps = SVGProps<SVGSVGElement> & { size?: number };

export function SpotifyMark({ size = 18, ...props }: MarkProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" {...props}>
      <path d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20Zm4.58 14.42a.75.75 0 0 1-1.03.25c-2.83-1.73-6.4-2.12-10.6-1.16a.75.75 0 1 1-.34-1.46c4.6-1.05 8.54-.6 11.72 1.34.35.22.46.68.25 1.03Zm1.22-2.72a.94.94 0 0 1-1.29.31c-3.24-1.99-8.18-2.57-12.01-1.4a.94.94 0 0 1-.55-1.8c4.38-1.33 9.82-.68 13.54 1.6.44.27.58.85.31 1.29Zm.11-2.83c-3.89-2.31-10.3-2.52-14.01-1.39a1.12 1.12 0 1 1-.65-2.15c4.26-1.29 11.34-1.04 15.81 1.61a1.12 1.12 0 0 1-1.15 1.93Z" />
    </svg>
  );
}

export function YouTubeMusicMark({ size = 18, ...props }: MarkProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" {...props}>
      <path d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20Zm0 16.5A6.5 6.5 0 1 1 12 5.5a6.5 6.5 0 0 1 0 13Zm-2.2-9.6v6.2L15.4 12l-5.6-3.1Z" />
    </svg>
  );
}

export function AppleMusicMark({ size = 18, ...props }: MarkProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" {...props}>
      <path d="M18.5 3.6c0-.5-.46-.87-.95-.76l-8.2 1.75c-.5.1-.85.55-.85 1.06v9.82a3.1 3.1 0 1 0 1.6 2.71V9.5l6.8-1.45v5.82a3.1 3.1 0 1 0 1.6 2.71V3.6Z" />
    </svg>
  );
}

export function DeezerMark({ size = 18, ...props }: MarkProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" {...props}>
      <rect x="2" y="15" width="3.6" height="4" rx="0.9" />
      <rect x="7.4" y="12" width="3.6" height="7" rx="0.9" />
      <rect x="12.8" y="8.5" width="3.6" height="10.5" rx="0.9" />
      <rect x="18.2" y="5" width="3.6" height="14" rx="0.9" />
    </svg>
  );
}

export function SoundCloudMark({ size = 18, ...props }: MarkProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" {...props}>
      <path d="M17.8 11.1c-.4 0-.78.08-1.13.21A5.01 5.01 0 0 0 11.7 7a5 5 0 0 0-1.1.12v9.88h7.2a3.05 3.05 0 0 0 0-5.9ZM8.1 8.8c-.45 0-.8.36-.8.8v7.4h1.6V9.6c0-.44-.36-.8-.8-.8Zm-2.7 2.2c-.44 0-.8.36-.8.8V17h1.6v-5.2c0-.44-.36-.8-.8-.8Zm-2.6 1.8c-.44 0-.8.36-.8.8V17h1.6v-3.4c0-.44-.36-.8-.8-.8Z" />
    </svg>
  );
}

export function LastFmMark({ size = 18, ...props }: MarkProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" {...props}>
      <path d="M10.58 16.46a3.9 3.9 0 0 1-3.32 1.79A4.25 4.25 0 0 1 3 14c0-2.36 1.9-4.25 4.26-4.25 1.83 0 3.24.94 4.26 2.86l1.14 2.23c.65 1.24 1.56 1.88 2.8 1.88 1.4 0 2.34-.73 2.34-1.75 0-.96-.67-1.48-2.08-1.92l-1.36-.42c-1.95-.61-3.04-1.6-3.04-3.3 0-1.92 1.59-3.33 3.92-3.33 1.76 0 3.04.66 3.74 1.92l-1.56.92c-.45-.78-1.15-1.16-2.18-1.16-1.16 0-1.98.61-1.98 1.52 0 .82.58 1.29 1.86 1.69l1.39.44c2.22.69 3.29 1.75 3.29 3.55 0 2.18-1.8 3.62-4.4 3.62-2.08 0-3.57-.97-4.48-2.76l-1.13-2.25c-.66-1.3-1.46-1.97-2.66-1.97A2.44 2.44 0 0 0 4.86 14a2.44 2.44 0 0 0 2.42 2.48c1.05 0 1.8-.52 2.32-1.43l.98 1.41Z" />
    </svg>
  );
}

export function ListenBrainzMark({ size = 18, ...props }: MarkProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" {...props}>
      <path d="M11.3 2.6 4.1 6.75a1.4 1.4 0 0 0-.7 1.21v8.08c0 .5.27.96.7 1.21l7.2 4.15V2.6Zm1.4 0v18.8l7.2-4.15c.43-.25.7-.71.7-1.21V7.96c0-.5-.27-.96-.7-1.21L12.7 2.6Z" />
    </svg>
  );
}

export function PlatformMark({
  provider,
  size = 18,
  className,
}: {
  provider: string;
  size?: number;
  className?: string;
}) {
  switch (provider) {
    case 'spotify':
      return <SpotifyMark size={size} className={className} />;
    case 'youtube-music':
      return <YouTubeMusicMark size={size} className={className} />;
    case 'apple-music':
      return <AppleMusicMark size={size} className={className} />;
    case 'deezer':
      return <DeezerMark size={size} className={className} />;
    case 'soundcloud':
      return <SoundCloudMark size={size} className={className} />;
    case 'lastfm':
      return <LastFmMark size={size} className={className} />;
    case 'listenbrainz':
      return <ListenBrainzMark size={size} className={className} />;
    default:
      return <YouTubeMusicMark size={size} className={className} />;
  }
}
