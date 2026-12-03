import { describe, expect, it } from 'vitest';
import { isNewerVersion } from './appUpdate';

describe('isNewerVersion', () => {
  it('detects newer semantic versions across major, minor, and patch', () => {
    expect(isNewerVersion('1.12.0', '1.11.1')).toBe(true);
    expect(isNewerVersion('v1.12.0', '1.1.1')).toBe(true);
    expect(isNewerVersion('2.0.0', '1.12.9')).toBe(true);
    expect(isNewerVersion('1.12.1', '1.12.0')).toBe(true);
  });

  it('returns false for equal or older versions', () => {
    expect(isNewerVersion('1.12.0', '1.12.0')).toBe(false);
    expect(isNewerVersion('1.11.1', '1.12.0')).toBe(false);
    expect(isNewerVersion('v1.1.1', '1.12.0')).toBe(false);
  });
});
