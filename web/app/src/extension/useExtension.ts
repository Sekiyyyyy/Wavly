import type { DetectedExtension } from '@wavly/shared/bridge';

export type ExtensionStatus =
  | { state: 'checking' }
  | { state: 'missing' }
  | { state: 'present'; extension: DetectedExtension };

export const extensionQueryKey = ['extension', 'detect'] as const;

const STANDALONE_STATUS: ExtensionStatus = { state: 'missing' };

/**
 * Standalone Direct Stream mode: Wavly no longer requires or polls a browser extension.
 */
export function useExtension(): ExtensionStatus {
  return STANDALONE_STATUS;
}
