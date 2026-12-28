import { normalizedArtistName } from '@/lib/artistCredits';
import type { ArtistRef } from './types';

/**
 * What each artist calls themselves on their own page, by the id of their channel, as on the
 * phone (shared/…/data/model/ArtistNames.kt).
 *
 * YouTube Music credits a song with the name its release was delivered under, so one artist can
 * have two: the older songs of Tulus are by "Muhammad Tulus". Both link to one channel, and the
 * name on its page is the one every song is shown with here.
 */
const KEY = 'wavly:artist-names:v1';
const MAX = 2000;

const own = new Map<string, string>(load());

function load(): [string, string][] {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(KEY) ?? '[]');
    return Array.isArray(parsed)
      ? parsed.filter((e): e is [string, string] => typeof e?.[0] === 'string' && typeof e?.[1] === 'string')
      : [];
  } catch {
    return [];
  }
}

let saving = false;
/** Once for all the artists of one answer. */
function save() {
  if (saving) return;
  saving = true;
  queueMicrotask(() => {
    saving = false;
    try {
      localStorage.setItem(KEY, JSON.stringify([...own].slice(-MAX)));
    } catch {
      // Without storage the names last as long as the page.
    }
  });
}

export const knowsArtistName = (id: string) => own.has(id);

/** `name` stands on the page of the artist with this channel. */
export function learnArtistName(id: string | null | undefined, name: string): void {
  const clean = name.trim();
  if (!id?.startsWith('UC') || !clean || own.get(id) === clean) return;
  own.set(id, clean);
  save();
}

/** What to show for an artist a song credits as `credited` and links to `id`. */
export function shownArtistName(credited: string, id: string | null | undefined): string {
  const name = id ? own.get(id) : undefined;
  return name && name !== credited && isAnotherSpelling(credited, name) ? name : credited;
}

/** `item` with its artists under their own names; `item` itself when nothing changes. */
export function withOwnArtistNames<T extends { artists: ArtistRef[] }>(item: T): T {
  const artists = item.artists?.map((a) => {
    const name = shownArtistName(a.name, a.id);
    return name === a.name ? a : { ...a, name };
  });
  return artists?.some((a, i) => a !== item.artists[i]) ? { ...item, artists } : item;
}

const SEVERAL_ARTISTS = /[,;&/+，、・＆]|\s(feat|ft|featuring|with|and|dan|vs|x)\b/i;

/**
 * Whether both are one name written in two ways: "Muhammad Tulus" and "Tulus". That they belong
 * to one channel is not enough: a credit may name guests in the same breath, and an artist who
 * took a new name did release the older songs under the old one.
 */
function isAnotherSpelling(credited: string, name: string): boolean {
  if (SEVERAL_ARTISTS.test(credited)) return false;
  const a = normalizedArtistName(credited);
  const b = normalizedArtistName(name);
  if (!a || !b || a === b) return false;
  if (a.replaceAll(' ', '') === b.replaceAll(' ', '')) return true;
  const inCredit = new Set(a.split(' '));
  const inName = new Set(b.split(' '));
  return [...inName].every((w) => inCredit.has(w)) || [...inCredit].every((w) => inName.has(w));
}
