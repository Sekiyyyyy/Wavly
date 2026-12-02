import { useQuery } from '@tanstack/react-query';
import type { DetectedExtension } from '@wavly/shared/bridge';
import { extensionQueryKey } from '@/extension/useExtension';
import { queryClient } from '@/lib/queryClient';

export const directProxyQueryKey = ['wavly', 'direct-proxy'] as const;

let cachedAvailable: boolean | null = null;

async function probeDirectProxy(): Promise<boolean> {
  try {
    const res = await fetch('/__wavly_proxy/health', { cache: 'no-store' });
    if (!res.ok) {
      cachedAvailable = false;
      return false;
    }
    const json = (await res.json()) as { ok?: boolean };
    cachedAvailable = json.ok === true;
    return cachedAvailable;
  } catch {
    cachedAvailable = false;
    return false;
  }
}

/**
 * Checks whether Wavly's built-in server proxy (`/__wavly_proxy`) is active.
 * When active, Wavly can browse YouTube Music and stream full-length audio
 * directly in any browser with zero browser extension required.
 */
export function useDirectProxy(): { checking: boolean; available: boolean } {
  const query = useQuery({
    queryKey: directProxyQueryKey,
    queryFn: probeDirectProxy,
    staleTime: Infinity,
    gcTime: Infinity,
    retry: false,
  });
  return {
    checking: query.isPending,
    available: query.data === true,
  };
}

export function isDirectProxyAvailable(): boolean {
  const fromQuery = queryClient.getQueryData<boolean>(directProxyQueryKey);
  if (typeof fromQuery === 'boolean') return fromQuery;
  return cachedAvailable === true;
}

/** True when built-in Direct Proxy should handle YouTube/media requests (no extension installed). */
export function shouldUseDirectProxy(): boolean {
  const ext = queryClient.getQueryData<DetectedExtension | null>(extensionQueryKey);
  if (ext?.info.capabilities.includes('yt')) return false;
  return isDirectProxyAvailable();
}

export function isProxyableHost(hostname: string): boolean {
  const h = hostname.toLowerCase();
  return (
    h === 'music.youtube.com' ||
    h === 'www.youtube.com' ||
    h === 'youtube.com' ||
    h === 'jnn-pa.googleapis.com' ||
    h === 'googlevideo.com' ||
    h.endsWith('.googlevideo.com')
  );
}

/** Rewrites an allowlisted external URL through Wavly's built-in `/__wavly_proxy`. Idempotent. */
export function toProxyUrl(target: string | URL): string {
  const raw = target.toString();
  if (raw.includes('/__wavly_proxy?')) return raw;
  const origin = typeof window !== 'undefined' && window.location?.origin ? window.location.origin : '';
  return `${origin}/__wavly_proxy?url=${encodeURIComponent(raw)}`;
}
