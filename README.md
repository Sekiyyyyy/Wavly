<div align="center">

<br/>

<img src="Logo.png" alt="Wavly App Icon" width="144" />

# Wavly

### Music, effortlessly fluid.

*A modern **Obsidian & Sonic Glass** music streaming experience for **Web**, **Windows (`.exe`)**, and **Android (`.apk`)** — no database, no mandatory login, and no browser extension required.*

<br/>

[![Platforms](https://img.shields.io/badge/Platforms-Web%20%7C%20Windows%20.exe%20%7C%20Android%20.apk-FA2D55?style=for-the-badge&labelColor=0A0A0E)](#get-wavly)
[![Zero Extension](https://img.shields.io/badge/Web-Zero%20Extension%20Direct%20Mode-22C55E?style=for-the-badge&labelColor=0A0A0E)](#features)
[![License: GPLv3](https://img.shields.io/badge/License-GPLv3-7C3AED?style=for-the-badge&labelColor=0A0A0E)](LICENSE)

<br/>

[**Features**](#-features) · [**Get Wavly**](#-get-wavly) · [**Quick Start**](#-quick-start) · [**Deploy on Vercel**](#-deploy-on-vercel) · [**Contributing**](#-community--contact)

</div>

---

<div align="center">
  <img src="Banner.png" alt="Wavly Banner" width="100%" />
</div>

---

## ✨ Features

<table>
  <tr>
    <td width="50%" valign="top">

### 🎧 Playback & Audio
- **Instant Streaming, Zero Extension** — Built-in Direct Stream engine lets you play music immediately in the browser or desktop app without installing any extension or creating an account.
- **Seamless Crossfade & AutoMix** — Dual-deck equal-power crossfade (0–12 seconds) plus beat-matched **AutoMix** transitions.
- **AutoPlay Radio** — Automatically keeps the queue flowing with similar tracks when your playlist ends.
- **Native Android Audio** — Powered by Jetpack Compose & Media3 with background playback, offline support, Android Auto, Cast, and Wear OS companion.

    </td>
    <td width="50%" valign="top">

### 🎨 Obsidian & Sonic Glass Experience
- **Signature Visual Design** — Deep obsidian surfaces (`#09090D`), frosted glass chrome, and **Pulse Rose → Electric Violet** (`#FA2D55 → #7C3AED`) accents.
- **Live Sonic Wave Visualizer** — Smooth 60fps reactive wave visualizer across the Studio Hero, floating player bar, and full-screen player.
- **Word-Synced Lyrics** — Automatic time-synced lyrics with click-to-seek lines.
- **Private On-Device Library** — Save **Liked Songs**, **Recently Played**, and **Custom Playlists** locally on your device — no server database needed.
- **Listen Together** — Host or join real-time synchronized listening rooms with friends.

    </td>
  </tr>
</table>

---

## 📥 Get Wavly

Wavly runs across all major platforms with no mandatory account setup:

| Platform | Package | Highlights |
| :--- | :--- | :--- |
| **Web Player** | Browser / PWA | Instant playback via Direct Stream Mode, zero extensions, built-in Download Portal (`/download`). |
| **Windows Desktop** | `.exe` (Installer & Portable) | Standalone Electron app with local Direct Stream proxy — no browser required. |
| **Android** | `.apk` (Universal) | Native Jetpack Compose + Media3 player for Android 8.0+. |

- **Download directly:** Open the built-in **Download Portal (`/download`)** inside the Wavly Web App, or grab the latest installers from the [Releases](https://github.com/Sekiyyyyy/Wavly/releases/latest) page.
- **Windows SmartScreen note:** Because open-source builds are not signed with a paid EV certificate, click **More info → Run anyway** if Windows SmartScreen prompts on first launch.

---

## 🚀 Quick Start

### Run Wavly Web Locally
Requires **Node.js 22+**.

```bash
cd web
corepack pnpm install
corepack pnpm dev
```

Open `http://localhost:5173` in your browser.  
*(On Windows, you can also double-click `Start-Wavly.bat` in the project root to launch Wavly with one click.)*

### Build Installers from Source

- **Windows Desktop (`.exe`):**
  ```bash
  cd desktop
  npm install
  npm run build:exe
  ```
  Outputs are saved to `desktop/release/` (`Wavly-1.0.0-Setup.exe` & `Wavly-1.0.0-Portable.exe`). See [desktop/README.md](desktop/README.md) for details.

- **Android (`.apk`):**  
  Requires **JDK 17**, **Android SDK (API 37)**, **NDK**, and **CMake 3.22.1+**.
  ```bash
  ./gradlew :app:assembleProdDebug
  ```

---

## ☁️ Deploy on Vercel

Wavly Web includes pre-configured Vercel routing and serverless endpoints ([`web/vercel.json`](web/vercel.json), [`web/api/proxy.js`](web/api/proxy.js), and [`web/api/download.js`](web/api/download.js)):

1. Import this repository in [Vercel](https://vercel.com/new).
2. Set **Root Directory** to `web`.
3. Click **Deploy** — no database or required environment variables needed.

*(Optional: set `VITE_PARTY_SERVER_URL` if you host the `backend/` Listen Together server, or override download links with `VITE_WINDOWS_SETUP_URL`, `VITE_WINDOWS_PORTABLE_URL`, and `VITE_ANDROID_APK_URL`.)*

---

## 🎨 Brand & Logo Kit

Official Wavly brand assets (vector SVGs, high-resolution PNGs, app icons, favicons, social banners, and design tokens) live in [`logo-kit/`](logo-kit/). Open [`logo-kit/brand-sheet.html`](logo-kit/brand-sheet.html) in a browser to preview the complete kit.

---

## 🤝 Community & Contact

- **Contributing:** Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.
- **Code of Conduct:** Participation is governed by [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
- **Security:** Report vulnerabilities privately following [SECURITY.md](SECURITY.md).
- **Maintainer Contact:** `rzkyalfianno@gmail.com`

---

## 📄 License & Attribution

**Wavly** is free and open-source software licensed under the **GNU General Public License v3.0 (GPLv3)** — see [LICENSE](LICENSE).

Wavly is an independent rebrand and product evolution built upon the open-source [BitChord](https://github.com/kushagrasinghx/BitChord) codebase. Full credits and third-party attributions are documented in [NOTICE.md](NOTICE.md).

> [!NOTE]
> Wavly is not affiliated with Google LLC, YouTube, Apple, or Spotify. Please use responsibly in accordance with applicable laws and terms of service.
