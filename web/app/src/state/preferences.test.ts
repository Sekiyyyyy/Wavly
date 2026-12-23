import { describe, expect, it } from 'vitest';
import { readPreferences } from './preferences';

describe('readPreferences', () => {
  it('keeps what it knows and drops the rest', () => {
    const got = readPreferences(JSON.stringify({ lyricSize: 2, artwork: 'huge', dataSaver: 'yes', other: 1, lyricOffsetMs: 99999 }));
    expect(got).toMatchObject({ lyricSize: 2, artwork: 'default', dataSaver: false, lyricOffsetMs: 5000, coverWall: true });
    expect('other' in got).toBe(false);
  });

  it('falls back to the defaults for nothing and for nonsense', () => {
    expect(readPreferences(null)).toEqual(readPreferences('not json'));
  });
});
