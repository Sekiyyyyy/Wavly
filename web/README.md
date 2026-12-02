# Wavly Web

The **Wavly** Web Player (*Obsidian & Sonic Glass*) — standalone streaming with zero browser extension and no server database.

## Stack
- **Frontend (`app/`):** React 19, Vite, TypeScript, Tailwind CSS v4, React Router, TanStack Query, Zustand.
- **Built-in Direct Proxy (`app/wavlyProxy.mjs` & `api/proxy.js`):** Handles music catalog requests and byte-range streaming seamlessly (locally and on Vercel).
- **Built-in Download Portal (`api/download.js` & `/download`):** Serves direct downloads for Windows `.exe` and Android `.apk` installers.
- **Local Library:** Stores Liked Songs, Recently Played, and Custom Playlists privately in the browser (`localStorage`).

## Local Development (Node.js 22+)

```bash
corepack pnpm install
corepack pnpm dev
```

Open `http://localhost:5173`.

## Production Server (VPS / Self-Hosted)

```bash
corepack pnpm build
corepack pnpm start
```

## Deploy to Vercel
1. Connect the repository in Vercel.
2. Set **Root Directory** to `web`.
3. Vercel automatically uses [`vercel.json`](./vercel.json), [`api/proxy.js`](./api/proxy.js), and [`api/download.js`](./api/download.js).

## Verification

```bash
corepack pnpm typecheck
corepack pnpm test
corepack pnpm build
```
