# Wavly Web

Web player **Wavly** (*Obsidian & Sonic Glass*) — berjalan mandiri tanpa ekstensi browser dan tanpa database.

## Stack
* **Frontend (`app/`):** React 19, Vite, TypeScript, Tailwind CSS v4, React Router, TanStack Query, Zustand.
* **Built-in Direct Proxy (`app/wavlyProxy.mjs` & `api/__wavly_proxy.js`):** Menangani katalog musik dan *byte-range streaming* secara otomatis (lokal maupun Vercel).
* **Local Library:** Menyimpan *Liked Songs*, *Recently Played*, dan *Custom Playlists* langsung di browser (`localStorage`).

## Menjalankan Secara Lokal (Node 22+)

```bash
corepack pnpm install
corepack pnpm dev
```

Buka `http://localhost:5173`.

## Production Server (VPS / Self-Hosted)

```bash
corepack pnpm build
corepack pnpm start
```

## Deploy ke Vercel
1. Hubungkan repo di Vercel.
2. Pilih **Root Directory**: `web`.
3. Vercel otomatis memakai [`vercel.json`](./vercel.json) dan [`api/__wavly_proxy.js`](./api/__wavly_proxy.js).

## Verifikasi

```bash
corepack pnpm typecheck
corepack pnpm test
corepack pnpm build
```
