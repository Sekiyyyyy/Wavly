import { describe, expect, it } from 'vitest';
import { learnArtistName, shownArtistName, withOwnArtistNames } from './artistNames';
import { mapSearch } from './mappers';

// The names are what YouTube Music answered on 2026-12-28.
const TULUS = 'UC_DHlXllTSMB8pTC38_leFg';

describe('one name for one artist', () => {
  it('gives way only to another spelling of the name', () => {
    const shown = (credited: string, own: string) => {
      learnArtistName('UC_any', own);
      return shownArtistName(credited, 'UC_any');
    };
    for (const [credited, own] of [
      ['Muhammad Tulus', 'Tulus'],
      ['Vidi Aldiano', 'VIDI'],
      ['Mytha', 'Mytha Lestari'],
      ['Prinsamandagie', 'Prinsa Mandagie'],
    ] as const) expect(shown(credited, own)).toBe(own);
    for (const [credited, own] of [
      ['Rizky Febian Feat. Chandra Liow', 'Rizky Febian'],
      ['Hivi!, Gerald Situmorang, Ify Alyssa & Sri Hanuraga', 'Hivi!'],
      ['Chilla Irawan', 'Ashira Zamita'],
      ['Raim Laode', 'Raim laode'],
      ['Peterpan', 'NOAH'],
    ] as const) expect(shown(credited, own)).toBe(credited);
  });

  it('leaves a song alone until its artist is known', () => {
    const song = { artists: [{ name: 'Glenn Fredly', id: 'UC_glenn' }, { name: 'Muhammad Kunto', id: 'UC_kunto' }] };
    expect(withOwnArtistNames(song)).toBe(song);
    learnArtistName('UC_kunto', 'Kunto');
    expect(withOwnArtistNames(song).artists.map((a) => a.name)).toEqual(['Glenn Fredly', 'Kunto']);
  });

  it('names the songs of a search after the artist that stands below them', () => {
    const credit = { name: 'Muhammad Tulus', channel_id: TULUS };
    const run = (text: string, browseId?: string) => ({ text, ...(browseId && { endpoint: { payload: { browseId } } }) });
    const results = mapSearch({
      contents: [{
        type: 'MusicShelf',
        contents: [
          { type: 'MusicResponsiveListItem', id: '3j1V8HSuYio', item_type: 'song', title: 'Gajah', artists: [credit] },
          {
            type: 'MusicResponsiveListItem', id: 'MPREb_gajah', item_type: 'album', title: 'Gajah', author: credit,
            subtitle: { text: 'Album • Muhammad Tulus • 2014', runs: [run('Album'), run(' • '), run('Muhammad Tulus', TULUS), run(' • '), run('2014')] },
          },
          { type: 'MusicResponsiveListItem', id: TULUS, item_type: 'artist', name: 'Tulus' },
        ],
      }],
    });
    expect(results.songs[0]?.artists).toEqual([{ name: 'Tulus', id: TULUS }]);
    expect(results.albums[0]?.artists).toEqual([{ name: 'Tulus', id: TULUS }]);
    expect(results.albums[0]?.subtitle).toBe('Album • Tulus • 2014');
  });
});
