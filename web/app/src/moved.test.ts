import { readFileSync } from 'node:fs';
import { expect, it } from 'vitest';

const code = readFileSync(new URL('../index.html', import.meta.url), 'utf8').match(/<script>([\s\S]*?)<\/script>/)![1]!;
const [OLD, NEW] = ['https://wavly-web.vercel.app', 'https://wavly.kyverse.my.id'];

/** Opens `url` in a browser that keeps `stored`, and returns where it ends up. */
function open(url: string, stored: Record<string, string>, referrer = '') {
  const at = new URL(url);
  let gone: string | null = null;
  const location = { origin: at.origin, pathname: at.pathname, search: at.search, hash: at.hash, replace: (to: string) => (gone = to) };
  const localStorage = { getItem: (k: string) => stored[k] ?? null, setItem: (k: string, v: string) => (stored[k] = v) };
  const history = { replaceState: (_: null, __: string, path: string) => (at.hash = '') || path };
  new Function('location', 'localStorage', 'document', 'history', code)(location, localStorage, { referrer }, history);
  return { gone: gone as string | null, hash: at.hash };
}

it('brings the library along to the new address, but no sign-in', () => {
  const library = JSON.stringify({ likes: ['Señorita', '夜に駆ける', '#1 & 100%'] });
  const there = open(`${OLD}/p/abc?x=1`, { 'wavly:local-library:v1': library, 'wavly:theme': 'vinyl', 'wavly:supabase:session:v1': 'secret' }).gone!;
  expect(there.startsWith(`${NEW}/p/abc?x=1#moved=`)).toBe(true);
  const kept: Record<string, string> = {};
  expect(open(there, kept, `${OLD}/`)).toEqual({ gone: null, hash: '' });
  expect(kept).toEqual({ 'wavly:local-library:v1': library, 'wavly:theme': 'vinyl' });
});

it('takes nothing from a stranger, and never writes over a library', () => {
  const there = open(OLD, { 'wavly:local-library:v1': 'theirs' }).gone!;
  const empty: Record<string, string> = {};
  open(there, empty, 'https://evil.example/');
  expect(empty).toEqual({});
  const own = { 'wavly:local-library:v1': 'mine' };
  open(there, own, `${OLD}/`);
  expect(own).toEqual({ 'wavly:local-library:v1': 'mine' });
});

it('keeps the rest of a link, and stays where a library is too large to bring', () => {
  expect(open(`${OLD}/profile#access=1`, {}).gone).toBe(`${NEW}/profile#access=1`);
  expect(open(`${OLD}/`, { 'wavly:local-library:v1': 'x'.repeat(1_000_000) }).gone).toBeNull();
  expect(open('https://wavly-git-x.vercel.app/', {}).gone).toBeNull();
});
