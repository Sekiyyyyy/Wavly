/**
 * Center-crops and compresses any local image File into a crisp square JPEG data URL
 * (~25–45 KB at 512×512) so custom playlist covers look sharp without exhausting localStorage.
 */
export async function compressPlaylistCover(file: File, targetSize = 512): Promise<string> {
  if (!file.type.startsWith('image/')) {
    throw new Error('Pilih file gambar (JPG, PNG, atau WebP).');
  }

  const objectUrl = URL.createObjectURL(file);
  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const el = new Image();
      el.onload = () => resolve(el);
      el.onerror = () => reject(new Error('Gambar tidak bisa dibaca. Coba file lain.'));
      el.src = objectUrl;
    });

    const sw = img.naturalWidth || img.width;
    const sh = img.naturalHeight || img.height;
    if (!sw || !sh) throw new Error('Ukuran gambar tidak valid.');

    const cropSide = Math.min(sw, sh);
    const sx = Math.floor((sw - cropSide) / 2);
    const sy = Math.floor((sh - cropSide) / 2);
    const outSide = Math.min(targetSize, cropSide);

    const canvas = document.createElement('canvas');
    canvas.width = outSide;
    canvas.height = outSide;
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('Browser tidak mendukung pemrosesan gambar.');

    ctx.fillStyle = '#09090D';
    ctx.fillRect(0, 0, outSide, outSide);
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(img, sx, sy, cropSide, cropSide, 0, 0, outSide, outSide);

    return canvas.toDataURL('image/jpeg', 0.84);
  } finally {
    URL.revokeObjectURL(objectUrl);
  }
}
