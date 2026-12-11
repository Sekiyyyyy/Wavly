import { BookmarkPlus, Check, Copy, Loader2, Play, Share2, Shuffle } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useNavigate, useParams } from 'react-router';
import { PlaylistCover } from '@/components/PlaylistCover';
import { PrefetchLink } from '@/components/PrefetchLink';
import { EmptyState } from '@/components/music/States';
import { TrackList } from '@/components/music/TrackList';
import { shuffleList } from '@/components/music/play';
import { useLocalLibrary } from '@/state/localLibrary';
import { usePlayer } from '@/state/player';
import { fetchSharedPlaylist, PUBLIC_WEB_ORIGIN, type SharedPlaylistRecord } from '@/state/social';
import { seeAllTracks } from './pageStyles';

function formatTotalDuration(playlist: SharedPlaylistRecord): string | null {
  const totalSec = playlist.tracks.reduce((sum, t) => sum + (t.durationSec ?? 0), 0);
  if (totalSec <= 0) return null;
  const totalMin = Math.round(totalSec / 60);
  const hours = Math.floor(totalMin / 60);
  const mins = totalMin % 60;
  return hours > 0 ? `${hours} jam ${mins} mnt` : `${Math.max(1, totalMin)} mnt`;
}

/**
 * Spotify-style public Shared Playlist page (`/p/:shareId`):
 * Displays cover, creator profile link, full tracklist, Play All, Shuffle & Save to Library.
 */
export default function SharedPlaylistPage() {
  const { shareId = '' } = useParams<{ shareId: string }>();
  const navigate = useNavigate();
  const createPlaylistWithTracks = useLocalLibrary((s) => s.createPlaylistWithTracks);
  const playTracks = usePlayer.getState().playTracks;

  const [playlist, setPlaylist] = useState<SharedPlaylistRecord | null>(null);
  const [loading, setLoading] = useState(true);
  const [savedId, setSavedId] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    document.title = playlist ? `${playlist.name} · Shared Playlist — Wavly` : 'Shared Playlist — Wavly';
  }, [playlist]);

  useEffect(() => {
    let active = true;
    setLoading(true);
    void fetchSharedPlaylist(shareId).then((res) => {
      if (!active) return;
      setPlaylist(res);
      setLoading(false);
    });
    return () => {
      active = false;
    };
  }, [shareId]);

  if (loading) {
    return (
      <div className="grid min-h-[55vh] place-items-center text-secondary">
        <Loader2 size={24} className="animate-spin" />
      </div>
    );
  }

  if (!playlist) {
    return (
      <EmptyState
        title="Playlist tidak ditemukan"
        detail="Link share playlist ini mungkin sudah dihapus atau bersifat privat."
      />
    );
  }

  const durationText = formatTotalDuration(playlist);
  const source = { title: playlist.name, type: 'playlist' as const, id: playlist.id };
  const shareUrl = `${PUBLIC_WEB_ORIGIN}/p/${encodeURIComponent(playlist.id)}`;

  const handleSaveToLibrary = () => {
    const created = createPlaylistWithTracks(playlist.name, playlist.tracks, {
      description: playlist.description || (playlist.owner ? `Shared by @${playlist.owner.username}` : undefined),
      coverImage: playlist.coverImage,
    });
    setSavedId(created.id);
  };

  const handleCopyLink = async () => {
    await navigator.clipboard?.writeText(shareUrl).catch(() => {});
    setCopied(true);
    window.setTimeout(() => setCopied(false), 2000);
  };

  return (
    <div className="pb-14">
      <section className="mx-(--body-gutter) flex flex-wrap items-end gap-6 pt-8 pb-6 max-sm:flex-col max-sm:items-start max-sm:gap-4">
        <div className="size-[196px] flex-none overflow-hidden rounded-[16px] border border-white/12 bg-quinary shadow-[0_18px_48px_rgba(0,0,0,0.5)] max-sm:size-[152px]">
          <PlaylistCover coverImage={playlist.coverImage} tracks={playlist.tracks} iconSize={52} className="size-full" />
        </div>

        <div className="min-w-0 flex-1">
          <div className="inline-flex items-center gap-1.5 rounded-pill border border-white/10 bg-white/5 px-2.5 py-0.5 type-caption-2 font-semibold uppercase tracking-[0.08em] text-key">
            <Share2 size={11} />
            <span>Shared Playlist</span>
          </div>
          <h1
            className="mt-2 break-words text-[32px] font-[800] leading-[1.15] tracking-[-0.025em] text-primary max-sm:text-[24px]"
            style={{ fontFamily: 'var(--font-display)' }}
          >
            {playlist.name}
          </h1>
          {playlist.description && (
            <p className="mt-2 max-w-[640px] type-body-reduced text-secondary">{playlist.description}</p>
          )}

          <div className="mt-3 flex flex-wrap items-center gap-2.5 type-callout text-secondary">
            {playlist.owner && (
              <>
                <PrefetchLink
                  to={`/u/${encodeURIComponent(playlist.owner.username)}`}
                  className="inline-flex items-center gap-2 rounded-pill border border-divider bg-quinary py-1 pr-3 pl-1 transition-colors hover:border-white/20 hover:text-primary"
                >
                  {playlist.owner.avatarUrl ? (
                    <img
                      src={playlist.owner.avatarUrl}
                      alt={playlist.owner.displayName}
                      className="size-5 rounded-full object-cover"
                      referrerPolicy="no-referrer"
                    />
                  ) : (
                    <span className="grid size-5 place-items-center rounded-full wavly-gradient-bg text-[10px] font-bold text-white">
                      {(playlist.owner.displayName[0] || 'W').toUpperCase()}
                    </span>
                  )}
                  <span className="font-semibold text-primary">{playlist.owner.displayName}</span>
                  <span className="text-tertiary">@{playlist.owner.username}</span>
                </PrefetchLink>
                <span className="text-tertiary">•</span>
              </>
            )}
            <span>
              {playlist.tracks.length} lagu{durationText ? ` · ${durationText}` : ''}
            </span>
          </div>

          <div className="mt-5 flex flex-wrap items-center gap-2.5">
            {playlist.tracks.length > 0 && (
              <>
                <button
                  type="button"
                  onClick={() => playTracks(playlist.tracks, 0, source)}
                  className="inline-flex h-10 cursor-pointer items-center gap-2 rounded-pill wavly-gradient-bg px-6 type-callout-emphasized text-white shadow-md transition-transform hover:brightness-110 active:scale-[0.98]"
                >
                  <Play size={15} fill="currentColor" />
                  <span>Play</span>
                </button>
                {playlist.tracks.length > 1 && (
                  <button
                    type="button"
                    onClick={() => shuffleList(playlist.tracks, { source })}
                    className="inline-flex h-10 cursor-pointer items-center gap-1.5 rounded-pill border border-white/12 bg-white/6 px-4 type-callout-emphasized text-primary hover:bg-white/12"
                  >
                    <Shuffle size={14} />
                    <span>Shuffle</span>
                  </button>
                )}
              </>
            )}

            {savedId ? (
              <button
                type="button"
                onClick={() => navigate(`/library/playlist/${encodeURIComponent(savedId)}`)}
                className="inline-flex h-10 cursor-pointer items-center gap-1.5 rounded-pill border border-emerald-500/35 bg-emerald-500/15 px-4 type-callout-emphasized text-emerald-300"
              >
                <Check size={15} />
                <span>Tersimpan · Buka Playlist</span>
              </button>
            ) : (
              <button
                type="button"
                onClick={handleSaveToLibrary}
                className="inline-flex h-10 cursor-pointer items-center gap-1.5 rounded-pill border border-white/12 bg-white/6 px-4 type-callout-emphasized text-primary hover:bg-white/12"
              >
                <BookmarkPlus size={15} />
                <span>Save to Library</span>
              </button>
            )}

            <button
              type="button"
              onClick={() => void handleCopyLink()}
              className="inline-flex h-10 cursor-pointer items-center gap-1.5 rounded-pill border border-divider bg-quinary px-4 type-callout-medium text-secondary hover:bg-quaternary hover:text-primary"
            >
              {copied ? <Check size={14} className="text-emerald-400" /> : <Copy size={14} />}
              <span>{copied ? 'Link Disalin!' : 'Copy Link'}</span>
            </button>
          </div>
        </div>
      </section>

      {playlist.tracks.length === 0 ? (
        <EmptyState title="Playlist kosong" detail="Belum ada lagu di playlist ini." />
      ) : (
        <div className={seeAllTracks}>
          <TrackList tracks={playlist.tracks} variant="playlist" source={source} />
        </div>
      )}
    </div>
  );
}
