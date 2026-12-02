# Wavly Desktop (Windows `.exe`)

Aplikasi Desktop Windows untuk **Wavly** berbasis Electron yang menjalankan Web Player + *Built-in Direct Stream Proxy* secara lokal — tanpa browser tambahan dan tanpa ekstensi.

## Persyaratan
* Node.js 22+ & `pnpm` (via `corepack`)

## Build `.exe` (Installer NSIS + Portable)

```bash
npm install
npm run build:exe
```

Hasil build tersimpan di `desktop/release/`:
* `Wavly-1.0.0-Setup.exe` — Installer Windows (NSIS)
* `Wavly-1.0.0-Portable.exe` — Portable executable (tanpa install)

## Mode Pengembangan (Dev)

```bash
# 1. Pastikan web/app sudah di-build (atau jalankan web dev di :5173 lalu set WAVLY_DEV_URL=http://localhost:5173)
pnpm prepare:web
pnpm dev
```
