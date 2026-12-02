<div align="center">

<br/>

<img src="Logo.png" alt="Wavly App Icon" width="150" />

# Wavly

### Music, effortlessly fluid.

*Aplikasi musik bergaya **Obsidian & Sonic Glass** untuk **Web**, **Windows (`.exe`)**, dan **Android (`.apk`)** — tanpa perlu database, tanpa login wajib, dan tanpa ekstensi browser.*

<br/>

[![Platforms](https://img.shields.io/badge/Platforms-Web%20%7C%20Windows%20.exe%20%7C%20Android%20.apk-FA2D55?style=for-the-badge&labelColor=0A0A0E)](#quick-start)
[![License: GPLv3](https://img.shields.io/badge/License-GPLv3-7C3AED?style=for-the-badge&labelColor=0A0A0E)](LICENSE)
[![Zero Extension](https://img.shields.io/badge/Web-Zero%20Extension%20Direct%20Mode-22C55E?style=for-the-badge&labelColor=0A0A0E)](#1-jalankan-versi-web-1-klik-paling-mudah)

<br/>

[**Fitur Utama**](#-fitur-utama) · [**Cara Menjalankan (Quick Start)**](#-quick-start) · [**Build `.exe` & `.apk`**](#-build-installer-exe--apk) · [**Deploy ke Vercel**](#-deploy-web-ke-vercel) · [**Logo Kit**](logo-kit/brand-sheet.html)

</div>

---

<div align="center">
  <img src="Banner.png" alt="Wavly Banner" width="100%" />
</div>

---

## ✨ Fitur Utama

<table>
  <tr>
    <td width="50%" valign="top">

### 🎧 Audio & Playback
- **Langsung Putar Tanpa Ekstensi & Tanpa Login** — Dilengkapi *built-in Direct Stream Proxy* sehingga musik langsung mengalir di browser maupun aplikasi desktop.
- **Dual-Deck Gapless Crossfade** — Transisi antar lagu mulus (0–12 detik) dengan kurva *equal-power* (`cos`/`sin`) + **AutoMix [Beta]** (*beat-matching*).
- **AutoPlay Radio** — Antrean otomatis terisi lagu serupa saat playlist selesai.
- **Bit-Perfect USB DAC & Offline Mode (Android)** — Mendukung output audio presisi tinggi & unduhan offline di Android.

    </td>
    <td width="50%" valign="top">

### 🎨 Pengalaman Wavly Obsidian & Sonic Glass
- **Identitas Visual Obsidian & Sonic Glass** — Latar gelap `#09090D` dengan sentuhan kaca frosted dan aksen gradien **Pulse Rose → Electric Violet** (`#FA2D55 → #7C3AED`).
- **Live Sonic Wave Visualizer** — Gelombang audio real-time 60fps pada kartu Studio Hero, kapsul pemutar melayang, dan mode layar penuh.
- **Lirik Tersinkronisasi Per Kata** — Mengambil lirik *time-synced* otomatis (LRCLIB, lrc.red, LyricsPlus, dll.) dengan klik-baris untuk *seek*.
- **Local Library Tanpa Database** — Simpan **Liked Songs**, **Recently Played**, dan **Custom Playlists** langsung di perangkat pengguna.
- **Listen Together** — Dengar musik bareng teman secara *real-time* (server Go bawaan di `backend/`).

    </td>
  </tr>
</table>

---

## 🚀 Quick Start

### 1. Jalankan Versi Web (1 Klik — Paling Mudah di Windows)
Cukup **double-click** file **`Start-Wavly.bat`** di folder utama proyek!
Otomatis menjalankan:
* Server **Listen Together** lokal di `http://localhost:8787` *(jika Go terpasang)*
* **Wavly Web (Direct Stream Mode)** di `http://localhost:5173`
* Langsung membuka browser ke halaman utama Wavly — **tanpa perlu install ekstensi apa pun**.

> **Menjalankan via Terminal (Windows / macOS / Linux):**
> ```bash
> cd web
> corepack pnpm install
> corepack pnpm dev
> ```
> Buka `http://localhost:5173` di browser favoritmu.

---

## 📦 Build Installer `.exe` & `.apk`

### 💻 Windows Desktop App (`.exe`)
Aplikasi desktop Electron ini membungkus Wavly Web + *Direct Stream Proxy* secara lokal, sehingga berjalan mandiri dari internet pengguna tanpa browser tambahan.

```bash
cd desktop
npm install
npm run build:exe
```
Hasil file siap distribusi akan tersimpan di `desktop/release/`:
* `Wavly-1.0.0-Setup.exe` *(Installer Windows lengkap dengan shortcut)*
* `Wavly-1.0.0-Portable.exe` *(Versi portabel, langsung klik jalan)*

> Ingin tes jalan langsung tanpa mem-build installer? Jalankan `corepack pnpm --dir web build` lalu `npm --prefix desktop run dev`.

---

### 📱 Android App (`.apk`)
Membutuhkan **JDK 17**, **Android SDK (API 37)**, **NDK**, dan **CMake 3.22.1+**.

```powershell
# Build Debug APK
.\gradlew.bat assembleDevDebug

# Jalankan Unit Test Kotlin Multiplatform
.\gradlew.bat :shared:jvmTest :sharedUi:jvmTest
```
Hasil `.apk` berada di `app/build/outputs/apk/dev/debug/`.

---

## ☁️ Deploy Web ke Vercel

Wavly sudah dilengkapi [`web/vercel.json`](web/vercel.json) dan Serverless Proxy [`web/api/proxy.js`](web/api/proxy.js).

1. Import repositori ini (`https://github.com/Sekiyyyyy/Wavly`) di [Vercel](https://vercel.com/new).
2. Atur **Root Directory** ke `web`.
3. *(Opsional)* Tambahkan Environment Variables berikut di Vercel jika ingin mengaktifkan tautan unduhan langsung di **Portal Unduhan (`/download`)** atau server *Listen Together*:
   * `VITE_WINDOWS_SETUP_URL` — link langsung ke `Wavly-1.0.0-Setup.exe` (misal Cloudflare R2 / Google Drive / server filemu)
   * `VITE_WINDOWS_PORTABLE_URL` — link langsung ke `Wavly-1.0.0-Portable.exe`
   * `VITE_ANDROID_APK_URL` — link langsung ke `Wavly.apk`
   * `VITE_PARTY_SERVER_URL` — URL server *Listen Together* (`backend/`) jika di-deploy
4. Klik **Deploy** — selesai!

> [!TIP]
> Karena tidak memakai database server, aplikasi ini langsung jalan tanpa setup DB. Untuk performa streaming publik yang paling stabil dari IP rumah pengguna (tanpa batas timeout serverless), aplikasi **Windows `.exe`** dan **Android `.apk`** adalah pilihan terbaik.

---

## 🗂️ Struktur Proyek

| Folder | Teknologi | Fungsi |
| :--- | :--- | :--- |
| `web/` | React 19, Vite, TypeScript, Tailwind CSS v4, Zustand | Web Player (*Zero-Extension Direct Stream* + Local Library + Vercel config) |
| `desktop/` | Electron, `electron-builder` | Aplikasi Windows Desktop (`.exe` installer & portable) |
| `app/`, `tv/`, `wearos/` | Kotlin, Jetpack Compose, Media3, C/C++ DSP | Aplikasi Native Android (`.apk`), Android TV, dan Wear OS (`com.wavly.music`) |
| `shared/`, `sharedUi/` | Kotlin Multiplatform, Compose Multiplatform | Logika antrean, lirik, dan komponen UI bersama |
| `backend/` | Go 1.27+, WebSocket | Server *Listen Together* real-time tanpa database |
| `logo-kit/` | SVG, PNG, ICO, PWA, CSS/JSON Tokens | Paket Brand & Logo Kit lengkap Wavly ([buka preview](logo-kit/brand-sheet.html)) |

---

## 🎨 Brand & Logo Kit

Seluruh aset logo resmi **Wavly** (27 master SVG, 49 PNG transparan resolusi tinggi, app icon iOS/Android/Windows, favicon, banner sosial, serta `tokens.css` & `tokens.json`) tersedia di folder [`logo-kit/`](logo-kit/). Buka [`logo-kit/brand-sheet.html`](logo-kit/brand-sheet.html) di browser untuk pratinjau interaktif.

---

## 📄 Lisensi & Atribusi

**Wavly** adalah perangkat lunak *open-source* di bawah lisensi **GNU General Public License v3.0 (GPLv3)** — lihat [LICENSE](LICENSE).

Wavly merupakan pengembangan dan perombakan produk independen yang dibangun di atas basis *open-source* [BitChord](https://github.com/kushagrasinghx/BitChord). Daftar kredit dan atribusi lengkap tersedia di [NOTICE.md](NOTICE.md).

> [!NOTE]
> Wavly tidak berafiliasi dengan Google LLC, YouTube, Apple, maupun Spotify. Gunakan secara bertanggung jawab sesuai hukum yang berlaku.
