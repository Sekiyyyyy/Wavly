const ITUNES_NS = 'http://music.apple.com/lyric-ttml-internal';
const LRC_RED_NS = 'http://lrc.red/lyric-ttml-internal';
const TTML_NS = 'http://www.w3.org/ns/ttml';
const XML_NS = 'http://www.w3.org/XML/1998/namespace';

const BATCH_MAX_CHARS = 1100;
const BATCH_MAX_LINES = 24;
const TRANSLATE_TIMEOUT_MS = 9000;
const MAX_CACHE = 100;

export interface TranslationOutcome {
  /** TTML with Indonesian `<translation>` nodes injected (or original TTML if already Indonesian / failed). */
  ttml: string;
  /** True when Indonesian translations were added to the TTML. */
  translated: boolean;
  /** True when the lyrics are already in Indonesian and needed no translation. */
  isIndonesian: boolean;
  /** Detected ISO-639-1 source language code (e.g. 'en', 'ja', 'ko', 'id'), if known. */
  detectedLanguage: string | null;
}

const cache = new Map<string, TranslationOutcome>();

function cacheGet(key: string): TranslationOutcome | undefined {
  const hit = cache.get(key);
  if (!hit) return undefined;
  cache.delete(key);
  cache.set(key, hit);
  return hit;
}

function cacheSet(key: string, value: TranslationOutcome): void {
  if (cache.size >= MAX_CACHE) {
    const oldest = cache.keys().next().value;
    if (oldest !== undefined) cache.delete(oldest);
  }
  cache.set(key, value);
}

function findElementsByLocalName(root: Document | Element, localName: string): Element[] {
  const target = localName.toLowerCase();
  return Array.from(root.getElementsByTagName('*')).filter((el) => {
    const ln = (el.localName || el.tagName.split(':').pop() || '').toLowerCase();
    return ln === target;
  });
}
function extractLeadText(p: Element): string {
  const parts: string[] = [];
  const walk = (node: Node) => {
    if (node.nodeType === 3) {
      parts.push(node.nodeValue ?? '');
      return;
    }
    if (node.nodeType === 1) {
      const el = node as Element;
      if (el.getAttribute('ttm:role') === 'x-bg') return;
      for (let i = 0; i < el.childNodes.length; i++) {
        walk(el.childNodes[i]!);
      }
    }
  };
  walk(p);
  return parts.join('').replace(/\s+/g, ' ').trim();
}

function normalizeCompare(s: string): string {
  return s
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .trim();
}

/** Counts alphanumeric/letter characters so short vocalizations ("Ooh", "Yeah") don't falsely short-circuit language detection. */
function countLetters(lines: string[]): number {
  let total = 0;
  for (const line of lines) {
    total += line.replace(/[^\p{L}]+/gu, '').length;
  }
  return total;
}

export interface BatchTranslateResponse {
  lines: string[];
  detectedLanguage: string | null;
}

export type TranslateBatchFn = (lines: string[], targetLang: string) => Promise<BatchTranslateResponse>;

async function fetchJsonWithProxyFallback(url: string): Promise<unknown> {
  // Direct call first (Google Translate endpoints typically allow CORS).
  try {
    const res = await fetch(url, {
      signal: AbortSignal.timeout(TRANSLATE_TIMEOUT_MS),
      referrerPolicy: 'no-referrer',
    });
    if (res.ok) return await res.json();
    if (res.status === 429) throw new Error('HTTP 429');
  } catch {
    // Fall back to Wavly Direct Proxy (avoids browser CORS / corporate extension blocks).
  }

  const proxied = await fetch(`/__wavly_proxy?url=${encodeURIComponent(url)}`, {
    signal: AbortSignal.timeout(TRANSLATE_TIMEOUT_MS),
  });
  if (!proxied.ok) throw new Error(`Translate failed with HTTP ${proxied.status}`);
  return await proxied.json();
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function translateViaGtx(text: string, targetLang: string): Promise<{ full: string; detectedLanguage: string | null }> {
  const url =
    `https://translate.googleapis.com/translate_a/single` +
    `?client=gtx&sl=auto&tl=${encodeURIComponent(targetLang)}&dt=t&q=${encodeURIComponent(text)}`;
  const data = (await fetchJsonWithProxyFallback(url)) as [Array<[string, ...unknown[]]>?, unknown?, string?];
  const segments = Array.isArray(data?.[0]) ? data[0] : [];
  const full = segments.map((seg) => (typeof seg?.[0] === 'string' ? seg[0] : '')).join('');
  const detectedLanguage = typeof data?.[2] === 'string' ? data[2].toLowerCase() : null;
  if (!full.trim()) throw new Error('Empty GTX response');
  return { full, detectedLanguage };
}

async function translateViaDictChrome(
  text: string,
  targetLang: string,
): Promise<{ full: string; detectedLanguage: string | null }> {
  const url =
    `https://clients5.google.com/translate_a/t` +
    `?client=dict-chrome-ex&sl=auto&tl=${encodeURIComponent(targetLang)}&q=${encodeURIComponent(text)}`;
  const data = await fetchJsonWithProxyFallback(url);
  let full = '';
  let detectedLanguage: string | null = null;
  if (Array.isArray(data)) {
    const first = data[0];
    if (Array.isArray(first) && typeof first[0] === 'string') {
      full = first[0];
      if (typeof first[1] === 'string') detectedLanguage = first[1].toLowerCase();
    } else if (typeof first === 'string') {
      full = first;
    }
  }
  if (!full.trim()) throw new Error('Empty clients5 response');
  return { full, detectedLanguage };
}

async function translateTextResilient(
  text: string,
  targetLang: string,
): Promise<{ full: string; detectedLanguage: string | null }> {
  const providers = [translateViaGtx, translateViaDictChrome];
  let lastErr: unknown;
  for (let attempt = 0; attempt < 2; attempt++) {
    for (const provider of providers) {
      try {
        return await provider(text, targetLang);
      } catch (err) {
        lastErr = err;
      }
    }
    if (attempt === 0) await sleep(350);
  }
  throw lastErr ?? new Error('Google Translate unavailable');
}

/**
 * Translates a batch of lyric lines via Google Translate with automatic endpoint
 * fallback and recursive split recovery if Google merges or drops newlines.
 */
export const defaultTranslateBatch: TranslateBatchFn = async (lines, targetLang) => {
  if (!lines.length) return { lines: [], detectedLanguage: null };

  const joined = lines.join('\n');
  const { full, detectedLanguage } = await translateTextResilient(joined, targetLang);
  const split = full
    .replace(/\r\n/g, '\n')
    .split('\n')
    .map((s) => s.trim());

  // If Google collapsed or inserted newlines in a multi-line batch, split once to preserve exact line alignment.
  if (lines.length > 3 && split.length !== lines.length) {
    const nonEmpty = split.filter(Boolean);
    if (nonEmpty.length === lines.length) {
      return { lines: nonEmpty, detectedLanguage };
    }
    try {
      const mid = Math.ceil(lines.length / 2);
      const [left, right] = await Promise.all([
        defaultTranslateBatch(lines.slice(0, mid), targetLang),
        defaultTranslateBatch(lines.slice(mid), targetLang),
      ]);
      return {
        lines: [...left.lines, ...right.lines],
        detectedLanguage: left.detectedLanguage ?? right.detectedLanguage ?? detectedLanguage,
      };
    } catch {
      // Fall through to best-effort alignment below.
    }
  }

  const aligned = lines.map((orig, i) => split[i] || orig);
  return { lines: aligned, detectedLanguage };
};

/**
 * Translates all non-Indonesian lines inside a TTML lyrics document into Indonesian (`id`)
 * and injects native unprefixed `<translations><translation xml:lang="id">` metadata that
 * `<am-lyrics>` renders underneath each line automatically across EVERY lyric provider
 * (Apple, lrc.red, LRCLib, Musixmatch, NetEase, KuGou, YouTube).
 *
 * Indonesian songs (`detectedLanguage === 'id'`) are left untouched with `isIndonesian: true`.
 */
export async function translateTtmlToIndonesian(
  ttml: string,
  translateBatch: TranslateBatchFn = defaultTranslateBatch,
): Promise<TranslationOutcome> {
  if (!ttml || !ttml.trim()) {
    return { ttml, translated: false, isIndonesian: false, detectedLanguage: null };
  }

  const cached = cacheGet(ttml);
  if (cached) return cached;

  const parser = new DOMParser();
  const doc = parser.parseFromString(ttml, 'application/xml');
  if (doc.getElementsByTagName('parsererror').length > 0) {
    return { ttml, translated: false, isIndonesian: false, detectedLanguage: null };
  }

  const pNodes = Array.from(doc.getElementsByTagName('p'));
  if (!pNodes.length) {
    return { ttml, translated: false, isIndonesian: false, detectedLanguage: null };
  }

  // Gather every non-empty lyric line along with its existing or newly assigned itunes:key.
  const entries: { p: Element; key: string; text: string }[] = [];
  for (let i = 0; i < pNodes.length; i++) {
    const p = pNodes[i]!;
    const text = extractLeadText(p);
    if (!text) continue;
    const existingKey =
      p.getAttributeNS(LRC_RED_NS, 'key') ||
      p.getAttribute('itunes:key') ||
      p.getAttributeNS(ITUNES_NS, 'key');
    const key = existingKey || `L${i + 1}`;
    entries.push({ p, key, text });
  }

  if (!entries.length) {
    return { ttml, translated: false, isIndonesian: false, detectedLanguage: null };
  }

  // Group into safe URL-length & line-count batches.
  const batches: { indices: number[]; texts: string[] }[] = [];
  let curIndices: number[] = [];
  let curTexts: string[] = [];
  let curLen = 0;
  for (let i = 0; i < entries.length; i++) {
    const text = entries[i]!.text;
    if (
      curTexts.length > 0 &&
      (curLen + text.length + 1 > BATCH_MAX_CHARS || curTexts.length >= BATCH_MAX_LINES)
    ) {
      batches.push({ indices: curIndices, texts: curTexts });
      curIndices = [];
      curTexts = [];
      curLen = 0;
    }
    curIndices.push(i);
    curTexts.push(text);
    curLen += text.length + 1;
  }
  if (curTexts.length > 0) {
    batches.push({ indices: curIndices, texts: curTexts });
  }

  const translatedLines = new Array<string>(entries.length).fill('');
  const langCounts = new Map<string, number>();

  for (let b = 0; b < batches.length; b++) {
    const batch = batches[b]!;
    const res = await translateBatch(batch.texts, 'id');
    const lang = res.detectedLanguage?.split('-')[0] ?? null;
    if (lang) {
      langCounts.set(lang, (langCounts.get(lang) ?? 0) + countLetters(batch.texts));
    }
    batch.indices.forEach((entryIdx, j) => {
      translatedLines[entryIdx] = res.lines[j] ?? entries[entryIdx]!.text;
    });

    // Only short-circuit on batch 0 when it is substantial (avoids false positives on "Ooh / Yeah" intros).
    if (b === 0 && lang === 'id' && batch.texts.length >= 6 && countLetters(batch.texts) >= 100) {
      const sameCount = batch.texts.filter(
        (orig, j) => normalizeCompare(orig) === normalizeCompare(res.lines[j] ?? ''),
      ).length;
      if (sameCount / batch.texts.length >= 0.8) {
        const outcome: TranslationOutcome = {
          ttml,
          translated: false,
          isIndonesian: true,
          detectedLanguage: 'id',
        };
        cacheSet(ttml, outcome);
        return outcome;
      }
    }
  }

  // Determine dominant detected language weighted by letter count.
  let detectedLanguage: string | null = null;
  let maxVotes = 0;
  for (const [lang, count] of langCounts.entries()) {
    if (count > maxVotes) {
      maxVotes = count;
      detectedLanguage = lang;
    }
  }

  const identicalRatio =
    entries.filter((entry, i) => normalizeCompare(entry.text) === normalizeCompare(translatedLines[i] ?? '')).length /
    entries.length;

  // Treat as already Indonesian only when detected as `id` (or Malay `ms` nearly identical) or almost every line is unchanged.
  if ((detectedLanguage === 'id' && identicalRatio >= 0.55) || identicalRatio >= 0.88) {
    const outcome: TranslationOutcome = {
      ttml,
      translated: false,
      isIndonesian: true,
      detectedLanguage: detectedLanguage ?? 'id',
    };
    cacheSet(ttml, outcome);
    return outcome;
  }

  // Ensure root declares xmlns:itunes so `itunes:key` serializes & parses cleanly.
  const root = doc.documentElement;
  const itunesNsOnRoot = root.getAttribute('xmlns:itunes') || ITUNES_NS;
  if (!root.getAttribute('xmlns:itunes')) {
    root.setAttribute('xmlns:itunes', itunesNsOnRoot);
  }

  // Attach `itunes:key` using the root's `xmlns:itunes` namespace so `<am-lyrics>` always matches
  // via `p.getAttributeNS('http://lrc.red/lyric-ttml-internal', 'key') || p.getAttribute('itunes:key')`.
  for (const { p, key } of entries) {
    const hasKey =
      p.getAttributeNS(LRC_RED_NS, 'key') ||
      p.getAttribute('itunes:key') ||
      p.getAttributeNS(ITUNES_NS, 'key');
    if (!hasKey) {
      p.setAttributeNS(itunesNsOnRoot, 'itunes:key', key);
    }
  }

  // Remove any pre-existing `<translations>` / `<translation>` blocks (prefixed or unprefixed) so Indonesian wins cleanly.
  for (const existing of findElementsByLocalName(doc, 'translations')) {
    existing.parentNode?.removeChild(existing);
  }
  for (const existing of findElementsByLocalName(doc, 'translation')) {
    existing.parentNode?.removeChild(existing);
  }

  // Find or create `<head><metadata>`.
  let head: Element | undefined = findElementsByLocalName(doc, 'head')[0];
  if (!head) {
    head = doc.createElementNS(TTML_NS, 'head');
    root.insertBefore(head, root.firstChild);
  }
  let metadata: Element | undefined = findElementsByLocalName(head, 'metadata')[0];
  if (!metadata) {
    metadata = doc.createElementNS(TTML_NS, 'metadata');
    head.appendChild(metadata);
  }

  // CRITICAL: Use the document's default TTML namespace (NOT `ITUNES_NS`) for `<translations>`,
  // `<translation>`, and `<text>`. Otherwise Chromium's `XMLSerializer` emits `<itunes:translation>`
  // and `<itunes:text>`, which `@uimaxbai/am-lyrics`'s `doc.getElementsByTagName('translation')`
  // ignores completely!
  const defaultNs = root.namespaceURI || TTML_NS;
  const translationsEl = doc.createElementNS(defaultNs, 'translations');
  const translationEl = doc.createElementNS(defaultNs, 'translation');
  translationEl.setAttribute('type', 'subtitle');
  translationEl.setAttributeNS(XML_NS, 'xml:lang', 'id');

  entries.forEach(({ key, text }, i) => {
    const translated = (translatedLines[i] ?? '').trim() || text;
    const textEl = doc.createElementNS(defaultNs, 'text');
    textEl.setAttribute('for', key);
    textEl.textContent = translated;
    translationEl.appendChild(textEl);
  });

  translationsEl.appendChild(translationEl);
  metadata.appendChild(translationsEl);

  const serialized = new XMLSerializer().serializeToString(doc);
  const outcome: TranslationOutcome = {
    ttml: serialized,
    translated: true,
    isIndonesian: false,
    detectedLanguage,
  };
  cacheSet(ttml, outcome);
  return outcome;
}

export function clearTranslationCache(): void {
  cache.clear();
}
