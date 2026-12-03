const ITUNES_NS = 'http://music.apple.com/lyric-ttml-internal';
const TTML_NS = 'http://www.w3.org/ns/ttml';
const XML_NS = 'http://www.w3.org/XML/1998/namespace';

const BATCH_MAX_CHARS = 1200;
const TRANSLATE_TIMEOUT_MS = 8000;
const MAX_CACHE = 80;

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
  // Refresh LRU position.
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

/** Extracts spoken lead text from a TTML `<p>` node, excluding background-vocal `x-bg` spans. */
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

export interface BatchTranslateResponse {
  lines: string[];
  detectedLanguage: string | null;
}

export type TranslateBatchFn = (lines: string[], targetLang: string) => Promise<BatchTranslateResponse>;

async function fetchGoogleTranslate(url: string): Promise<unknown> {
  // Direct call first (translate.googleapis.com returns Access-Control-Allow-Origin: *).
  try {
    const res = await fetch(url, {
      signal: AbortSignal.timeout(TRANSLATE_TIMEOUT_MS),
      referrerPolicy: 'no-referrer',
    });
    if (res.ok) return await res.json();
  } catch {
    // Fall back to built-in Wavly Direct Proxy if browser/extension blocks direct access.
  }

  const proxied = await fetch(`/__wavly_proxy?url=${encodeURIComponent(url)}`, {
    signal: AbortSignal.timeout(TRANSLATE_TIMEOUT_MS),
  });
  if (!proxied.ok) throw new Error(`Translate failed with HTTP ${proxied.status}`);
  return await proxied.json();
}

export const defaultTranslateBatch: TranslateBatchFn = async (lines, targetLang) => {
  const joined = lines.join('\n');
  const url =
    `https://translate.googleapis.com/translate_a/single` +
    `?client=gtx&sl=auto&tl=${encodeURIComponent(targetLang)}&dt=t&q=${encodeURIComponent(joined)}`;
  const data = (await fetchGoogleTranslate(url)) as [Array<[string, ...unknown[]]>?, unknown?, string?];
  const segments = Array.isArray(data?.[0]) ? data[0] : [];
  const full = segments.map((seg) => (typeof seg?.[0] === 'string' ? seg[0] : '')).join('');
  const detectedLanguage = typeof data?.[2] === 'string' ? data[2].toLowerCase() : null;
  const split = full.split('\n');
  const aligned = lines.map((orig, i) => (split[i] ?? '').trim() || orig);
  return { lines: aligned, detectedLanguage };
};

/**
 * Translates all non-Indonesian lines inside a TTML lyrics document into Indonesian (`id`)
 * and injects native `<translations><translation xml:lang="id">` metadata that `<am-lyrics>`
 * renders underneath each line automatically.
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
      p.getAttributeNS('http://lrc.red/lyric-ttml-internal', 'key') ||
      p.getAttribute('itunes:key') ||
      p.getAttributeNS(ITUNES_NS, 'key');
    const key = existingKey || `L${i + 1}`;
    entries.push({ p, key, text });
  }

  if (!entries.length) {
    return { ttml, translated: false, isIndonesian: false, detectedLanguage: null };
  }

  // Group into safe URL-length batches.
  const batches: { indices: number[]; texts: string[] }[] = [];
  let curIndices: number[] = [];
  let curTexts: string[] = [];
  let curLen = 0;
  for (let i = 0; i < entries.length; i++) {
    const text = entries[i]!.text;
    if (curTexts.length > 0 && curLen + text.length + 1 > BATCH_MAX_CHARS) {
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
    if (res.detectedLanguage) {
      langCounts.set(res.detectedLanguage, (langCounts.get(res.detectedLanguage) ?? 0) + batch.texts.length);
    }
    batch.indices.forEach((entryIdx, j) => {
      translatedLines[entryIdx] = res.lines[j] ?? entries[entryIdx]!.text;
    });

    // Fast short-circuit: if the very first substantial batch is clearly Indonesian, stop immediately.
    if (b === 0 && res.detectedLanguage === 'id') {
      const sameCount = batch.texts.filter((orig, j) => normalizeCompare(orig) === normalizeCompare(res.lines[j] ?? '')).length;
      if (sameCount / batch.texts.length >= 0.7) {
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

  // Determine dominant detected language.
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

  if (detectedLanguage === 'id' || identicalRatio >= 0.85) {
    const outcome: TranslationOutcome = {
      ttml,
      translated: false,
      isIndonesian: true,
      detectedLanguage: detectedLanguage ?? 'id',
    };
    cacheSet(ttml, outcome);
    return outcome;
  }

  // Ensure root declares xmlns:itunes so `itunes:key` parses cleanly across XML serializers.
  const root = doc.documentElement;
  if (!root.getAttribute('xmlns:itunes')) {
    root.setAttribute('xmlns:itunes', ITUNES_NS);
  }

  // Attach `itunes:key` to each `<p>` that did not have one.
  for (const { p, key } of entries) {
    const hasKey =
      p.getAttributeNS('http://lrc.red/lyric-ttml-internal', 'key') ||
      p.getAttribute('itunes:key') ||
      p.getAttributeNS(ITUNES_NS, 'key');
    if (!hasKey) {
      p.setAttribute('itunes:key', key);
    }
  }

  // Remove any pre-existing non-Indonesian `<translations>` / `<translation>` blocks so Indonesian wins cleanly.
  for (const existing of Array.from(doc.getElementsByTagName('translations'))) {
    existing.parentNode?.removeChild(existing);
  }
  for (const existing of Array.from(doc.getElementsByTagName('translation'))) {
    existing.parentNode?.removeChild(existing);
  }

  // Find or create `<head><metadata>`.
  let head: Element | undefined = doc.getElementsByTagName('head')[0];
  if (!head) {
    head = doc.createElementNS(TTML_NS, 'head');
    root.insertBefore(head, root.firstChild);
  }
  let metadata: Element | undefined = head.getElementsByTagName('metadata')[0];
  if (!metadata) {
    metadata = doc.createElementNS(TTML_NS, 'metadata');
    head.appendChild(metadata);
  }

  const translationsEl = doc.createElementNS(ITUNES_NS, 'translations');
  const translationEl = doc.createElementNS(ITUNES_NS, 'translation');
  translationEl.setAttribute('type', 'subtitle');
  translationEl.setAttributeNS(XML_NS, 'xml:lang', 'id');

  entries.forEach(({ key, text }, i) => {
    const translated = (translatedLines[i] ?? '').trim() || text;
    const textEl = doc.createElementNS(ITUNES_NS, 'text');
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
