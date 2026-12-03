import { AlertCircle, Camera, ListMusic, Plus, RotateCcw, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { useNavigate } from 'react-router';
import { compressPlaylistCover } from '@/lib/imageUtils';
import { useLocalLibrary } from '@/state/localLibrary';
import { useUi } from '@/state/ui';

/**
 * Quiet obsidian Create Playlist dialog with optional custom cover & description.
 * Replaces native `window.prompt()` across Electron (.exe), iOS (.ipa), and Web.
 */
export function CreatePlaylistModal() {
  const request = useUi((s) => s.createPlaylistModal);
  const close = useUi((s) => s.closeCreatePlaylistModal);
  const createPlaylist = useLocalLibrary((s) => s.createPlaylist);
  const navigate = useNavigate();

  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [coverImage, setCoverImage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [processing, setProcessing] = useState(false);

  const inputRef = useRef<HTMLInputElement | null>(null);
  const fileRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!request) return;
    setName(request.defaultName?.trim() || '');
    setDescription('');
    setCoverImage(null);
    setError(null);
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
  const previewSrc = coverImage || initialTrack?.thumbnail || null;

  const handleCoverPick = async (file: File | null | undefined) => {
    if (!file) return;
    setError(null);
    setProcessing(true);
    try {
      const dataUrl = await compressPlaylistCover(file, 512);
      setCoverImage(dataUrl);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal memproses gambar cover.');
    } finally {
      setProcessing(false);
      if (fileRef.current) fileRef.current.value = '';
    }
  };

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!trimmed) {
      inputRef.current?.focus();
      return;
    }
    const created = createPlaylist(trimmed, initialTrack, {
      description: description.trim() || undefined,
      coverImage,
    });
    close();
    if (request.navigateAfter !== false) {
      navigate(`/library/playlist/${encodeURIComponent(created.id)}`);
    }
  };

  return (
    <div
      className="fixed inset-0 z-[calc(var(--z-web-chrome)+35)] grid place-items-center bg-black/70 p-4 backdrop-blur-sm"
      onClick={close}
      role="dialog"
      aria-modal="true"
      aria-labelledby="create-playlist-title"
    >
      <div
        className="relative flex w-full max-w-[490px] flex-col overflow-hidden rounded-[18px] border border-white/[0.1] bg-[#121218] shadow-[0_28px_80px_rgba(0,0,0,0.8)]"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-white/[0.07] px-5 py-4">
          <h2 id="create-playlist-title" className="type-title-3-emphasized text-primary">
            Buat Playlist Baru
          </h2>
          <button
            type="button"
            onClick={close}
            className="grid size-7 cursor-pointer place-items-center rounded-full text-secondary transition-colors hover:bg-white/[0.08] hover:text-primary"
            aria-label="Tutup"
          >
            <X size={15} />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="flex flex-col gap-4 p-5">
          <input
            ref={fileRef}
            type="file"
            accept="image/*"
            className="hidden"
            onChange={(e) => void handleCoverPick(e.target.files?.[0])}
          />

          <div className="flex gap-4 max-sm:flex-col">
            {/* Optional Cover Upload */}
            <div className="flex flex-none flex-col items-center gap-2 max-sm:items-start">
              <button
                type="button"
                disabled={processing}
                onClick={() => fileRef.current?.click()}
                className="group relative grid size-[124px] cursor-pointer place-items-center overflow-hidden rounded-[12px] border border-white/[0.1] bg-quinary text-tertiary"
                title="Pilih gambar cover (opsional)"
              >
                {previewSrc ? (
                  <img src={previewSrc} alt="" className="size-full object-cover" referrerPolicy="no-referrer" />
                ) : (
                  <ListMusic size={34} strokeWidth={1.7} />
                )}
                <div className="absolute inset-0 flex flex-col items-center justify-center gap-1 bg-black/60 opacity-0 transition-opacity group-hover:opacity-100">
                  <Camera size={18} className="text-white" />
                  <span className="type-caption-2 font-medium text-white">
                    {processing ? 'Memproses…' : 'Pilih Cover'}
                  </span>
                </div>
              </button>
              {coverImage && (
                <button
                  type="button"
                  onClick={() => setCoverImage(null)}
                  className="inline-flex cursor-pointer items-center gap-1 type-caption-2 text-tertiary hover:text-primary"
                >
                  <RotateCcw size={10} />
                  <span>Reset cover</span>
                </button>
              )}
            </div>

            {/* Name & Description */}
            <div className="flex min-w-0 flex-1 flex-col gap-3">
              <div>
                <label htmlFor="wavly-new-playlist-name" className="mb-1.5 block type-caption-1 font-medium text-secondary">
                  Nama Playlist
                </label>
                <input
                  ref={inputRef}
                  id="wavly-new-playlist-name"
                  type="text"
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  placeholder="Contoh: Malam Santai…"
                  maxLength={80}
                  className="h-10 w-full rounded-[10px] border border-white/[0.1] bg-white/[0.04] px-3 type-body-reduced text-primary placeholder:text-tertiary outline-none transition-colors focus:border-white/30"
                />
              </div>

              <div>
                <label htmlFor="wavly-new-playlist-desc" className="mb-1.5 block type-caption-1 font-medium text-secondary">
                  Deskripsi <span className="font-normal text-tertiary">(opsional)</span>
                </label>
                <textarea
                  id="wavly-new-playlist-desc"
                  rows={2}
                  value={description}
                  onChange={(e) => setDescription(e.target.value)}
                  placeholder="Catatan singkat tentang playlist ini…"
                  maxLength={240}
                  className="w-full resize-none rounded-[10px] border border-white/[0.1] bg-white/[0.04] px-3 py-2 type-callout text-primary placeholder:text-tertiary outline-none transition-colors focus:border-white/30"
                />
              </div>
            </div>
          </div>

          {initialTrack && (
            <div className="flex items-center gap-3 rounded-[10px] border border-white/[0.07] bg-white/[0.03] px-3 py-2">
              {initialTrack.thumbnail ? (
                <img
                  src={initialTrack.thumbnail}
                  alt=""
                  className="size-9 flex-none rounded-[6px] object-cover"
                  referrerPolicy="no-referrer"
                />
              ) : (
                <div className="grid size-9 flex-none place-items-center rounded-[6px] bg-quaternary text-tertiary">
                  <ListMusic size={15} />
                </div>
              )}
              <div className="min-w-0 flex-1">
                <div className="truncate type-caption-1 font-medium text-primary">{initialTrack.title}</div>
                <div className="truncate type-caption-2 text-secondary">
                  Lagu ini otomatis ditambahkan ke playlist
                </div>
              </div>
            </div>
          )}

          {error && (
            <div className="flex items-center gap-2 rounded-[10px] border border-red/25 bg-red/10 px-3 py-2 type-caption-1 text-red">
              <AlertCircle size={14} className="flex-none" />
              <span>{error}</span>
            </div>
          )}

          <div className="mt-1 flex items-center justify-end gap-2">
            <button
              type="button"
              onClick={close}
              className="h-9 cursor-pointer rounded-[10px] border border-white/[0.1] bg-white/[0.04] px-3.5 type-callout-emphasized text-secondary transition-colors hover:bg-white/[0.08] hover:text-primary"
            >
              Batal
            </button>
            <button
              type="submit"
              disabled={!trimmed || processing}
              className="inline-flex h-9 cursor-pointer items-center gap-1.5 rounded-[10px] bg-key px-4 type-callout-emphasized text-white transition-all hover:brightness-110 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-45"
            >
              <Plus size={15} strokeWidth={2.4} />
              <span>Buat Playlist</span>
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
