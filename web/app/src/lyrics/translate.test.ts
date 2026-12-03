// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { line } from './model';
import { clearTranslationCache, translateTtmlToIndonesian, type TranslateBatchFn } from './translate';
import { writeTtml } from './ttml';

describe('translateTtmlToIndonesian', () => {
  beforeEach(() => {
    clearTranslationCache();
  });

  it('injects Indonesian <translation> entries and itunes:key for non-Indonesian lyrics', async () => {
    const ttml = writeTtml([line(1000, 'Hello world'), line(4000, 'I miss you so much')], 'en');
    const mockBatch = vi.fn<TranslateBatchFn>(async (lines) => ({
      lines: lines.map((l) => (l === 'Hello world' ? 'Halo dunia' : 'Aku sangat merindukanmu')),
      detectedLanguage: 'en',
    }));

    const result = await translateTtmlToIndonesian(ttml, mockBatch);

    expect(result.translated).toBe(true);
    expect(result.isIndonesian).toBe(false);
    expect(result.detectedLanguage).toBe('en');
    expect(result.ttml).toContain('Halo dunia');
    expect(result.ttml).toContain('Aku sangat merindukanmu');

    const doc = new DOMParser().parseFromString(result.ttml, 'application/xml');
    const pNodes = Array.from(doc.getElementsByTagName('p'));
    expect(pNodes[0]?.getAttribute('itunes:key')).toBe('L1');
    expect(pNodes[1]?.getAttribute('itunes:key')).toBe('L2');

    const textNodes = Array.from(doc.getElementsByTagName('text'));
    expect(textNodes).toHaveLength(2);
    expect(textNodes[0]?.getAttribute('for')).toBe('L1');
    expect(textNodes[0]?.textContent).toBe('Halo dunia');
    expect(textNodes[1]?.getAttribute('for')).toBe('L2');
    expect(textNodes[1]?.textContent).toBe('Aku sangat merindukanmu');
  });

  it('skips translation cleanly when the song is already in Indonesian', async () => {
    const ttml = writeTtml([line(1000, 'Aku cinta kamu selamanya'), line(4000, 'Jangan pernah pergi')], 'id');
    const mockBatch = vi.fn<TranslateBatchFn>(async (lines) => ({
      lines,
      detectedLanguage: 'id',
    }));

    const result = await translateTtmlToIndonesian(ttml, mockBatch);

    expect(result.translated).toBe(false);
    expect(result.isIndonesian).toBe(true);
    expect(result.detectedLanguage).toBe('id');
    expect(result.ttml).toBe(ttml);
  });

  it('replaces existing English translations in Apple TTML with Indonesian while preserving itunes:key', async () => {
    const appleTtml =
      `<tt xmlns="http://www.w3.org/ns/ttml" xmlns:itunes="http://music.apple.com/lyric-ttml-internal" xml:lang="ja">` +
      `<head><metadata><iTunesMetadata><translations><translation type="subtitle" xml:lang="en"><text for="L9">Good night</text></translation></translations></iTunesMetadata></metadata></head>` +
      `<body><div><p begin="1.000" end="3.000" itunes:key="L9">おやすみ</p></div></body></tt>`;

    const mockBatch = vi.fn<TranslateBatchFn>(async () => ({
      lines: ['Selamat malam'],
      detectedLanguage: 'ja',
    }));

    const result = await translateTtmlToIndonesian(appleTtml, mockBatch);

    expect(result.translated).toBe(true);
    expect(result.detectedLanguage).toBe('ja');
    expect(result.ttml).toContain('Selamat malam');
    expect(result.ttml).not.toContain('Good night');
    const doc = new DOMParser().parseFromString(result.ttml, 'application/xml');
    expect(doc.getElementsByTagName('text')[0]?.getAttribute('for')).toBe('L9');
  });
});
