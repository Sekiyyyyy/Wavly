# Wavly Desktop (Windows `.exe`)

Standalone Windows desktop application for **Wavly** built with Electron, bundling the Web Player and a local Direct Stream Proxy — no external browser or extension required.

## Requirements
- Node.js 22+ & `pnpm` (via `corepack`)

## Build `.exe` (NSIS Installer + Portable)

```bash
npm install
npm run build:exe
```

Build artifacts are generated in `desktop/release/`:
- `Wavly-1.0.0-Setup.exe` — Windows NSIS installer
- `Wavly-1.0.0-Portable.exe` — Portable executable (no installation required)

## Development Mode

```bash
# Build web/app first (or run web dev on :5173 and set WAVLY_DEV_URL=http://localhost:5173)
npm run prepare:web
npm run dev
```
