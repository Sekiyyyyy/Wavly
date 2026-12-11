import { Heart, Loader2, Play, Sparkles } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useParams } from 'react-router';
import { Artwork } from '@/components/music/Artwork';
import { EmptyState } from '@/components/music/States';
import { fetchSearch, fetchTrackLinks } from '@/data/music/api';
import type { Track } from '@/data/music/types';
import { useLocalLibrary } from '@/state/localLibrary';
import { usePlayer } from '@/state/player';
import { useUi } from '@/state/ui';

/**
 * Shared Track Deep-Link Page (`/track/:videoId`):
 * Loads track metadata from YouTube Music / Wavly API and offers 1-tap Play, Like & Share Aesthetic Card.
 */
export default function TrackSharePage() {
  const { videoId = '' } = useParams<{ videoId: string }>();
  const [track, setTrack] = useState<Track | null>(null);
  const [loading, setLoading] = useState(true);
  const liked = useLocalLibrary((s) => s.liked.some((t) => t.videoId === videoId));
  const toggleLike = useLocalLibrary((s) => s.toggleLike);
  const openShareMusicModal = useUi((s) => s.openShareMusicModal);

  useEffect(() => {
    document.title = track ? `${track.title} — Wavly` : 'Shared Track — Wavly';
  }, [track]);

  useEffect(() => {
    let active = true;
    setLoading(true);
    const load = async () => {
      try {
        const direct = await fetchTrackLinks(videoId).catch(() => null);
        if (!active) return;
        if (direct && direct.title) {
          setTrack(direct);
          return;
        }
        const res = await fetchSearch(videoId);
        const found =
          res.songs.find((s) => s.id === videoId) ||
          res.top.find((s) => s.id === videoId) ||
          res.videos.find((s) => s.id === videoId) ||
          res.songs[0] ||
          res.top[0];
        if (!active) return;
        if (found) {
          setTrack({
            videoId: found.id || videoId,
            title: found.title,
            artists: found.artists,
            album: found.album,
            durationSec: found.durationSec,
            explicit: found.explicit,
            thumbnail: found.thumbnail,
            index: null,
            plays: null,
          });
        } else {
          setTrack({
            videoId,
            title: 'Wavly Shared Track',
            artists: [],
            album: null,
            durationSec: null,
            explicit: false,
            thumbnail: `https://i.ytimg.com/vi/${encodeURIComponent(videoId)}/hqdefault.jpg`,
            index: null,
            plays: null,
          });
        }
      } catch {
        if (!active) return;
        setTrack({
          videoId,
          title: 'Wavly Shared Track',
          artists: [],
          album: null,
          durationSec: null,
          explicit: false,
          thumbnail: `https://i.ytimg.com/vi/${encodeURIComponent(videoId)}/hqdefault.jpg`,
          index: null,
          plays: null,
        });
      } finally {
        if (active) setLoading(false);
      }
    };
    void load();
    return () => {
      active = false;
    };
  }, [videoId]);

  if (loading) {
    return (
      <div className="grid min-h-[55vh] place-items-center text-secondary">
        <Loader2 size={24} className="animate-spin" />
      </div>
    );
  }

  if (!track || !videoId) {
    return <EmptyState title="Lagu tidak ditemukan" detail="Link lagu tidak valid." />;
  }

  return (
    <div className="mx-auto max-w-[740px] px-(--body-gutter) py-12">
      <div className="flex flex-col items-center rounded-[26px] border border-white/10 bg-[#121219]/85 p-8 text-center shadow-[0_24px_70px_rgba(0,0,0,0.5)] backdrop-blur-2xl sm:flex-row sm:items-end sm:gap-7 sm:text-left">
        <div className="size-44 flex-none overflow-hidden rounded-[18px] shadow-2xl sm:size-48">
          <Artwork src={track.thumbnail} displayWidth={240} />
        </div>
        <div className="mt-5 min-w-0 flex-1 sm:mt-0">
          <span className="inline-flex rounded-pill border border-white/10 bg-white/5 px-2.5 py-0.5 type-caption-2 font-semibold uppercase tracking-[0.08em] text-key">
            Shared Track
          </span>
          <h1
            className="mt-2 text-[28px] font-[800] leading-tight text-primary"
            style={{ fontFamily: 'var(--font-display)' }}
          >
            {track.title}
          </h1>
          <p className="mt-1 type-body-reduced text-secondary">
            {track.artists.map((a) => a.name).join(', ') || 'Wavly Music'}
          </p>
          <div className="mt-5 flex flex-wrap justify-center gap-2.5 sm:justify-start">
            <button
              type="button"
              onClick={() =>
                usePlayer.getState().playTracks([track], 0, {
                  title: track.title,
                  type: 'playlist',
                  id: `track:${track.videoId}`,
                })
              }
              className="inline-flex h-10 items-center gap-2 rounded-pill wavly-gradient-bg px-6 type-callout-emphasized text-white shadow-md hover:brightness-110"
            >
              <Play size={15} fill="currentColor" />
              <span>Play in Wavly</span>
            </button>
            <button
              type="button"
              onClick={() => toggleLike(track)}
              className="inline-flex h-10 items-center gap-1.5 rounded-pill border border-divider bg-quinary px-4 type-callout-medium text-primary hover:bg-quaternary"
            >
              <Heart size={15} className={liked ? 'text-key' : ''} fill={liked ? 'currentColor' : 'none'} />
              <span>{liked ? 'Liked' : 'Like'}</span>
            </button>
            <button
              type="button"
              onClick={() => openShareMusicModal(track)}
              className="inline-flex h-10 items-center gap-1.5 rounded-pill border border-divider bg-quinary px-4 type-callout-medium text-primary hover:bg-quaternary"
            >
              <Sparkles size={15} className="text-key" />
              <span>Share Card</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
