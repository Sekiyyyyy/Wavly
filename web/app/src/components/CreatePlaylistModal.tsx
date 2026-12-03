import { ListMusic, Plus, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { useNavigate } from 'react-router';
import { useLocalLibrary } from '@/state/localLibrary';
import { useUi } from '@/state/ui';

const QUICK_SUGGESTIONS = ['My Wavly Mix', 'Late Night', 'Focus Flow', 'Chill Vibes', 'Workout'];

/**
 * Obsidian & Sonic Glass Create Playlist modal.
 * Replaces native `window.prompt()` so creating playlists works cleanly in Electron (.exe), Web, and Mobile.
 */
export function CreatePlaylistModal() {
  const request = useUi((s) => s.createPlaylistModal);
  const close = useUi((s) => s.closeCreatePlaylistModal);
  const createPlaylist = useLocalLibrary((s) => s.createPlaylist);
  const navigate = useNavigate();

  const [name, setName] = useState('');
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!request) return;
    setName(request.defaultName?.trim() || '');
    const timer = window.setTimeout(() => {
      inputRef.current?.focus();
      inputRef.current?.select();
    }, 20);
    return () => window.clearTimeout(timer);
  }, [request]);

  useEffect(() => {
    if (!request) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        close();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [request, close]);

  if (!request) return null;

  const trimmed = name.trim();
  const initialTrack = request.initialTrack;

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!trimmed) {
      inputRef.current?.focus();
      return;
    }
    const created = createPlaylist(trimmed, initialTrack);
    close();
    if (request.navigateAfter !== false) {
      navigate(`/library/playlist/${encodeURIComponent(created.id)}`);
    }
  };

  return (
    <div
      className="fixed inset-0 z-[calc(var(--z-web-chrome)+35)] grid place-items-center bg-black/65 p-4 backdrop-blur-md"
      onClick={close}
      role="dialog"
      aria-modal="true"
      aria-labelledby="create-playlist-title"
    >
      <div
        className="wavly-sonic-card relative flex w-full max-w-[440px] flex-col overflow-hidden rounded-[22px] border border-divider shadow-[0_24px_70px_rgba(0,0,0,0.65)]"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-divider px-5 py-4">
          <div className="flex items-center gap-2.5">
            <div className="grid size-8 place-items-center rounded-[10px] wavly-gradient-bg text-white">
              <ListMusic size={16} />
            </div>
            <div>
              <h2 id="create-playlist-title" className="type-title-3-emphasized text-primary">
                Create Playlist
              </h2>
              <p className="type-caption-1 text-secondary">
                {initialTrack ? 'Create a new playlist and add this song' : 'Saved instantly to your Wavly Library'}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={close}
            className="grid size-8 cursor-pointer place-items-center rounded-full text-secondary transition-colors hover:bg-quinary hover:text-primary"
            aria-label="Close"
          >
            <X size={16} />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="flex flex-col gap-4 p-5">
          {initialTrack && (
            <div className="flex items-center gap-3 rounded-[14px] border border-divider bg-quinary/70 p-2.5">
              {initialTrack.thumbnail ? (
                <img
                  src={initialTrack.thumbnail}
                  alt=""
                  className="size-10 flex-none rounded-[8px] object-cover"
                  referrerPolicy="no-referrer"
                />
              ) : (
                <div className="grid size-10 flex-none place-items-center rounded-[8px] bg-quaternary text-tertiary">
                  <ListMusic size={16} />
                </div>
              )}
              <div className="min-w-0 flex-1">
                <div className="truncate type-callout-emphasized text-primary">{initialTrack.title}</div>
                <div className="truncate type-caption-1 text-secondary">
                  {initialTrack.artists.map((a) => a.name).join(', ') || 'Unknown Artist'}
                </div>
              </div>
            </div>
          )}

          <div className="flex flex-col gap-2">
            <label htmlFor="wavly-new-playlist-name" className="type-callout-emphasized text-secondary">
              Playlist Name
            </label>
            <input
              ref={inputRef}
              id="wavly-new-playlist-name"
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. Late Night Coding…"
              maxLength={80}
              className="h-11 w-full rounded-[12px] border border-divider bg-quinary px-3.5 type-body text-primary placeholder:text-tertiary outline-none transition-colors focus:border-key"
            />
          </div>

          <div className="flex flex-wrap gap-1.5">
            {QUICK_SUGGESTIONS.map((suggestion) => (
              <button
                key={suggestion}
                type="button"
                onClick={() => {
                  setName(suggestion);
                  inputRef.current?.focus();
                }}
                className="cursor-pointer rounded-pill border border-divider bg-quinary/80 px-2.5 py-1 type-caption-1 text-secondary transition-colors hover:border-key/50 hover:text-primary"
              >
                {suggestion}
              </button>
            ))}
          </div>

          <div className="mt-1 flex items-center justify-end gap-2">
            <button
              type="button"
              onClick={close}
              className="h-9 cursor-pointer rounded-pill border border-divider bg-quinary px-4 type-callout-emphasized text-secondary transition-colors hover:text-primary"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={!trimmed}
              className="inline-flex h-9 cursor-pointer items-center gap-1.5 rounded-pill wavly-gradient-bg px-4 type-body-emphasized text-white shadow-[var(--wavly-glow-shadow)] transition-opacity disabled:cursor-not-allowed disabled:opacity-45"
            >
              <Plus size={15} strokeWidth={2.4} />
              <span>Create Playlist</span>
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
