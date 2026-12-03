import { AlertCircle, Camera, Link2, RotateCcw, Trash2, Upload, X } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate } from 'react-router';
import { PlaylistCover } from '@/components/PlaylistCover';
import { compressPlaylistCover } from '@/lib/imageUtils';
import { useLocalLibrary } from '@/state/localLibrary';
import { useUi } from '@/state/ui';

/**
 * Custom playlist editor: rename, edit description, upload a square cover image,
 * paste an image URL, pick artwork from songs inside the playlist, or delete cleanly.
 */
export function EditPlaylistModal() {
  const playlistId = useUi((s) => s.editPlaylistId);
  const close = useUi((s) => s.closeEditPlaylistModal);
  const confirm = useUi((s) => s.confirm);
  const playlist = useLocalLibrary((s) => (playlistId ? s.playlists.find((p) => p.id === playlistId) ?? null : null));
  const updatePlaylist = useLocalLibrary((s) => s.updatePlaylist);
  const deletePlaylist = useLocalLibrary((s) => s.deletePlaylist);
  const navigate = useNavigate();

  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [coverImage, setCoverImage] = useState<string | null>(null);
  const [showUrlInput, setShowUrlInput] = useState(false);
  const [urlDraft, setUrlDraft] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [processing, setProcessing] = useState(false);

  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const nameInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!playlist) return;
    setName(playlist.name);
    setDescription(playlist.description || '');
    setCoverImage(playlist.coverImage || null);
    setShowUrlInput(false);
    setUrlDraft(playlist.coverImage && !playlist.coverImage.startsWith('data:') ? playlist.coverImage : '');
    setError(null);
    const t = window.setTimeout(() => nameInputRef.current?.focus(), 30);
    return () => window.clearTimeout(t);
  }, [playlist?.id]);

  useEffect(() => {
    if (!playlist) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        close();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [playlist, close]);

  const trackArtChoices = useMemo(() => {
    if (!playlist) return [];
    const seen = new Set<string>();
    const out: string[] = [];
    for (const t of playlist.tracks) {
      if (!t.thumbnail || seen.has(t.thumbnail)) continue;
      seen.add(t.thumbnail);
      out.push(t.thumbnail);
      if (out.length >= 6) break;
    }
    return out;
  }, [playlist]);

  if (!playlist) return null;

  const handleFilePick = async (file: File | null | undefined) => {
    if (!file) return;
    setError(null);
    setProcessing(true);
    try {
      const dataUrl = await compressPlaylistCover(file, 512);
      setCoverImage(dataUrl);
      setShowUrlInput(false);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal memproses gambar cover.');
    } finally {
      setProcessing(false);
      if (fileInputRef.current) fileInputRef.current.value = '';
    }
  };

  const handleApplyUrl = () => {
    const trimmed = urlDraft.trim();
    if (!trimmed) {
      setCoverImage(null);
      setShowUrlInput(false);
      return;
    }
    try {
      const parsed = new URL(trimmed);
      if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') {
        setError('Gunakan link gambar http:// atau https://');
        return;
      }
      setCoverImage(parsed.toString());
      setShowUrlInput(false);
      setError(null);
    } catch {
      setError('Link gambar tidak valid.');
    }
  };

  const handleSave = (e: React.FormEvent) => {
    e.preventDefault();
    const trimmedName = name.trim();
    if (!trimmedName) {
      nameInputRef.current?.focus();
      return;
    }
    const saved = updatePlaylist(playlist.id, {
      name: trimmedName,
      description: description.trim(),
      coverImage,
    });
    if (!saved) {
      setError('Penyimpanan lokal penuh. Coba gunakan link gambar atau reset cover.');
      return;
    }
    close();
  };

  const handleDelete = async () => {
    const ok = await confirm({
      title: 'Hapus playlist?',
      message: `Playlist "${playlist.name}" (${playlist.tracks.length} lagu) akan dihapus permanen dari library lokalmu.`,
      confirmLabel: 'Hapus Playlist',
      danger: true,
    });
    if (!ok) return;
    deletePlaylist(playlist.id);
    close();
    navigate('/library/playlists');
  };

  return (
    <div
      className="fixed inset-0 z-[calc(var(--z-web-chrome)+35)] grid place-items-center bg-black/70 p-4 backdrop-blur-sm"
      onClick={close}
      role="dialog"
      aria-modal="true"
      aria-labelledby="wavly-edit-playlist-title"
    >
      <div
        className="relative flex max-h-[88vh] w-full max-w-[540px] flex-col overflow-hidden rounded-[18px] border border-white/[0.1] bg-[#121218] shadow-[0_28px_80px_rgba(0,0,0,0.8)]"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-white/[0.07] px-5 py-4">
          <h2 id="wavly-edit-playlist-title" className="type-title-3-emphasized text-primary">
            Edit Playlist
          </h2>
          <button
            type="button"
            onClick={close}
            aria-label="Tutup"
            className="grid size-7 cursor-pointer place-items-center rounded-full text-secondary transition-colors hover:bg-white/[0.08] hover:text-primary"
          >
            <X size={15} />
          </button>
        </div>

        <form onSubmit={handleSave} className="flex-1 overflow-y-auto p-5">
          <input
            ref={fileInputRef}
            type="file"
            accept="image/*"
            className="hidden"
            onChange={(e) => void handleFilePick(e.target.files?.[0])}
          />

          <div className="flex gap-5 max-sm:flex-col">
            {/* Left: Cover Picker */}
            <div className="flex flex-none flex-col items-center gap-2.5 max-sm:items-start">
              <button
                type="button"
                disabled={processing}
                onClick={() => fileInputRef.current?.click()}
                className="group relative size-[148px] cursor-pointer overflow-hidden rounded-[12px] border border-white/[0.1] bg-quinary"
                title="Upload foto cover"
              >
                <PlaylistCover coverImage={coverImage} tracks={playlist.tracks} iconSize={38} className="size-full" />
                <div className="absolute inset-0 flex flex-col items-center justify-center gap-1.5 bg-black/60 opacity-0 transition-opacity group-hover:opacity-100">
                  <Camera size={20} className="text-white" />
                  <span className="type-caption-1 font-medium text-white">
                    {processing ? 'Memproses…' : 'Ganti Cover'}
                  </span>
                </div>
              </button>

              <div className="flex w-[148px] flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  disabled={processing}
                  onClick={() => fileInputRef.current?.click()}
                  className="inline-flex h-7 flex-1 cursor-pointer items-center justify-center gap-1 rounded-[7px] border border-white/[0.1] bg-white/[0.05] px-2 type-caption-2 text-primary transition-colors hover:bg-white/[0.1]"
                >
                  <Upload size={11} />
                  <span>Upload</span>
                </button>
                <button
                  type="button"
                  onClick={() => setShowUrlInput((v) => !v)}
                  className={`inline-flex h-7 flex-1 cursor-pointer items-center justify-center gap-1 rounded-[7px] border px-2 type-caption-2 transition-colors ${
                    showUrlInput
                      ? 'border-white/25 bg-white/[0.12] text-primary'
                      : 'border-white/[0.1] bg-white/[0.05] text-secondary hover:bg-white/[0.1] hover:text-primary'
                  }`}
                >
                  <Link2 size={11} />
                  <span>URL</span>
                </button>
                {coverImage && (
                  <button
                    type="button"
                    onClick={() => {
                      setCoverImage(null);
                      setUrlDraft('');
                    }}
                    title="Kembalikan cover otomatis"
                    className="grid size-7 flex-none cursor-pointer place-items-center rounded-[7px] border border-white/[0.1] bg-white/[0.04] text-secondary transition-colors hover:bg-white/[0.1] hover:text-primary"
                  >
                    <RotateCcw size={11} />
                  </button>
                )}
              </div>
            </div>

            {/* Right: Name & Description */}
            <div className="flex min-w-0 flex-1 flex-col gap-3.5">
              <div>
                <label htmlFor="wavly-edit-pl-name" className="mb-1.5 block type-caption-1 font-medium text-secondary">
                  Nama Playlist
                </label>
                <input
                  ref={nameInputRef}
                  id="wavly-edit-pl-name"
                  type="text"
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  maxLength={80}
                  placeholder="Nama playlist…"
                  className="h-10 w-full rounded-[10px] border border-white/[0.1] bg-white/[0.04] px-3 type-body-reduced text-primary placeholder:text-tertiary outline-none transition-colors focus:border-white/30"
                />
              </div>

              <div>
                <label htmlFor="wavly-edit-pl-desc" className="mb-1.5 block type-caption-1 font-medium text-secondary">
                  Deskripsi <span className="font-normal text-tertiary">(opsional)</span>
                </label>
                <textarea
                  id="wavly-edit-pl-desc"
                  rows={3}
                  value={description}
                  onChange={(e) => setDescription(e.target.value)}
                  maxLength={240}
                  placeholder="Tambahkan catatan, mood, atau cerita playlist ini…"
                  className="w-full resize-none rounded-[10px] border border-white/[0.1] bg-white/[0.04] px-3 py-2 type-callout text-primary placeholder:text-tertiary outline-none transition-colors focus:border-white/30"
                />
              </div>
            </div>
          </div>

          {/* Optional cover URL input */}
          {showUrlInput && (
            <div className="mt-4 flex items-center gap-2 rounded-[10px] border border-white/[0.08] bg-white/[0.03] p-2">
              <input
                type="url"
                value={urlDraft}
                onChange={(e) => setUrlDraft(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    handleApplyUrl();
                  }
                }}
                placeholder="https://example.com/cover.jpg"
                className="min-w-0 flex-1 bg-transparent px-2 type-callout text-primary placeholder:text-tertiary outline-none"
              />
              <button
                type="button"
                onClick={handleApplyUrl}
                className="h-7 flex-none cursor-pointer rounded-[7px] bg-white/[0.12] px-3 type-caption-1 font-medium text-primary hover:bg-white/[0.18]"
              >
                Pakai
              </button>
            </div>
          )}

          {/* Quick pick from tracks inside playlist */}
          {trackArtChoices.length > 0 && (
            <div className="mt-4">
              <p className="mb-2 type-caption-1 text-tertiary">Atau pilih cover dari lagu di playlist ini:</p>
              <div className="flex flex-wrap gap-2">
                {trackArtChoices.map((thumb) => {
                  const selected = coverImage === thumb;
                  return (
                    <button
                      key={thumb}
                      type="button"
                      onClick={() => setCoverImage(thumb)}
                      className={`size-11 cursor-pointer overflow-hidden rounded-[8px] border transition-all ${
                        selected ? 'border-key ring-1 ring-key' : 'border-white/[0.08] opacity-75 hover:opacity-100'
                      }`}
                    >
                      <img src={thumb} alt="" className="size-full object-cover" referrerPolicy="no-referrer" />
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          {error && (
            <div className="mt-4 flex items-center gap-2 rounded-[10px] border border-red/25 bg-red/10 px-3 py-2 type-caption-1 text-red">
              <AlertCircle size={14} className="flex-none" />
              <span>{error}</span>
            </div>
          )}

          {/* Footer */}
          <div className="mt-5 flex items-center justify-between gap-3 border-t border-white/[0.07] pt-4">
            <button
              type="button"
              onClick={() => void handleDelete()}
              className="inline-flex h-9 cursor-pointer items-center gap-1.5 rounded-[9px] px-2.5 type-callout text-secondary transition-colors hover:bg-red/10 hover:text-red"
            >
              <Trash2 size={14} />
              <span>Hapus</span>
            </button>

            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={close}
                className="h-9 cursor-pointer rounded-[10px] border border-white/[0.1] bg-white/[0.04] px-3.5 type-callout-emphasized text-secondary transition-colors hover:bg-white/[0.08] hover:text-primary"
              >
                Batal
              </button>
              <button
                type="submit"
                disabled={!name.trim() || processing}
                className="h-9 cursor-pointer rounded-[10px] bg-key px-4 type-callout-emphasized text-white transition-all hover:brightness-110 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-45"
              >
                Simpan
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
}
