import { describe, expect, it } from 'vitest';
import { detectPlaylistSource, parsePlaylistFile } from './playlistImporter';

describe('detectPlaylistSource', () => {
  it('detects Spotify playlist and album URLs and URIs', () => {
    const id = '37i9dQZF1DXcBWIGoYBM5M';
    expect(detectPlaylistSource(`https://open.spotify.com/playlist/${id}?si=abc`)?.platform).toBe('spotify');
    expect(detectPlaylistSource(`https://open.spotify.com/intl-id/album/${id}`)?.kind).toBe('album');
    expect(detectPlaylistSource(`spotify:playlist:${id}`)?.id).toBe(id);
  });

  it('detects Apple Music, Deezer, YouTube Music, and SoundCloud URLs', () => {
    expect(
      detectPlaylistSource('https://music.apple.com/us/playlist/todays-hits/pl.f4d106fed2bd41149aaacabb233eb5eb')?.platform,
    ).toBe('apple-music');
    expect(detectPlaylistSource('https://www.deezer.com/id/playlist/3155776842')?.id).toBe('3155776842');
    expect(detectPlaylistSource('https://music.youtube.com/playlist?list=PL1234567890abcdef')?.platform).toBe('youtube-music');
    expect(detectPlaylistSource('https://soundcloud.com/artistname/sets/chill-mix')?.platform).toBe('soundcloud');
  });

  it('rejects unsupported URLs', () => {
    expect(detectPlaylistSource('https://example.com/music')).toBeNull();
    expect(detectPlaylistSource('not a url')).toBeNull();
  });
});

describe('parsePlaylistFile', () => {
  it('parses Exportify-style CSV playlists', () => {
    const csv = [
      'Track Name,Artist Name(s),Album Name',
      '"Yellow","Coldplay","Parachutes"',
      '"Monokrom","Tulus","Monokrom"',
    ].join('\n');
    const out = parsePlaylistFile('my_chill_mix.csv', csv);
    expect(out.title).toBe('my chill mix');
    expect(out.rawTracks).toEqual([
      { title: 'Yellow', artist: 'Coldplay', album: 'Parachutes' },
      { title: 'Monokrom', artist: 'Tulus', album: 'Monokrom' },
    ]);
  });

  it('parses M3U8 EXTINF playlists', () => {
    const m3u = ['#EXTM3U', '#EXTINF:266,Coldplay - Yellow', '/music/yellow.mp3', '#EXTINF:215,Tulus - Monokrom'].join('\n');
    const out = parsePlaylistFile('favorites.m3u8', m3u);
    expect(out.rawTracks).toEqual([
      { artist: 'Coldplay', title: 'Yellow' },
      { artist: 'Tulus', title: 'Monokrom' },
    ]);
  });
});
