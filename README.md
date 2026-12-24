<div align="center">

<img src="Banner.png" alt="Wavly" width="100%" />

<br/><br/>

**A music player in Liquid Glass, for the web, Windows, Android, TV, watch and iPhone.**<br/>
Press play without an account. Lyrics move word by word, and the whole app takes on the colours of the cover.

<br/>

[![Windows](https://img.shields.io/github/v/release/Sekiyyyyy/Wavly?filter=native-v*&label=Windows&style=flat-square&labelColor=0A0A0E&color=FA2D55)](https://wavly-web.vercel.app/download)
[![Android](https://img.shields.io/github/v/release/Sekiyyyyy/Wavly?filter=android-v*&label=Android&style=flat-square&labelColor=0A0A0E&color=C22A78)](https://wavly-web.vercel.app/download)
[![License](https://img.shields.io/badge/License-GPLv3-7C3AED?style=flat-square&labelColor=0A0A0E)](LICENSE)

[**Open the web player**](https://wavly-web.vercel.app) &nbsp;·&nbsp; [**Download**](https://wavly-web.vercel.app/download) &nbsp;·&nbsp; [Features](#what-it-does) &nbsp;·&nbsp; [Build it](#build-it-yourself) &nbsp;·&nbsp; [Contribute](CONTRIBUTING.md)

<br/>

<a href="https://cdn.jsdelivr.net/gh/Sekiyyyyy/Wavly@main/docs/wavly.mp4"><img src="docs/images/film.webp" alt="Parts of the Wavly film: a wave folds into the logo, a bus drives out of its cover, and five people listen to the same song" width="100%" /></a>

<sub><a href="https://cdn.jsdelivr.net/gh/Sekiyyyyy/Wavly@main/docs/wavly.mp4"><b>Watch it with sound</b></a>, 42 seconds. Music: <a href="https://freemusicarchive.org/music/beat-mekanik/single/drift-away">“Drift Away”</a> by JMHBM (Beat Mekanik), <a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a>, shortened.</sub>

<br/>

<img src="docs/images/app.jpg" alt="A playlist in Wavly, with the song that plays and its lyrics on the right" width="100%" />

<sub>Songs and covers in these pictures are made up.</sub>

</div>

<br/>

## Download

| Platform | Get it | Needs |
| :--- | :--- | :--- |
| **Web** | [wavly-web.vercel.app](https://wavly-web.vercel.app), installable as an app | A current browser |
| **Windows** | [Installer](https://wavly-web.vercel.app/api/download?file=windows-setup) or [portable `.exe`](https://wavly-web.vercel.app/api/download?file=windows-portable) | Windows 10 or 11, 64-bit |
| **Android** | [APK](https://wavly-web.vercel.app/api/download?file=android-apk), or the [universal APK](https://wavly-web.vercel.app/api/download?file=android-apk-universal) for 32-bit phones | Android 8.0 |
| **iPhone, iPad** | [IPA](https://wavly-web.vercel.app/api/download?file=ios-ipa), installed with Sideloadly, TrollStore or the like | iOS 16 |
| **Android TV, Wear OS** | [Build from source](#build-it-yourself) | |

> [!TIP]
> The Windows files are not signed. If SmartScreen asks, choose **More info**, then **Run anyway**.

<br/>

## What it does

<table>
<tr>
<td width="50%" valign="top">

**Listening**

- Plays at once, without an account or a browser extension
- Crossfade, and AutoMix for transitions on the beat
- A queue that goes on with similar music when it ends
- Equalizer, offline songs, local files
- Listen Together: one room, everybody at the same second

</td>
<td width="50%" valign="top">

**Lyrics**

- Word by word where a source has them
- Up to eleven sources; pick one for a song, or set your own order
- An Indonesian translation below foreign lines
- Click a line to jump there

</td>
</tr>
<tr>
<td valign="top">

**Your music**

- Import playlists from Spotify, Apple Music, Deezer, YouTube Music, or a file
- Optional Google sign-in keeps likes, playlists and history in step on all devices
- Replay: what you listened to, and when
- Profiles and playlists to share

</td>
<td valign="top">

**The look**

- Liquid Glass, or solid panels when you want it lighter
- Four themes, and a full screen player over a slow wave of the cover's colours
- Share a song as a picture, in four styles and three sizes
- Discord status, Last.fm and ListenBrainz

</td>
</tr>
</table>

<div align="center">
<br/>
<img src="docs/images/full-screen.jpg" alt="The full screen player with translated lyrics" width="100%" />
<br/><br/>

<table>
<tr>
<td><img src="docs/images/theme-obsidian.jpg" alt="Obsidian" /></td>
<td><img src="docs/images/theme-vinyl.jpg" alt="Warm Vinyl" /></td>
<td><img src="docs/images/theme-pearl.jpg" alt="Pearl Light" /></td>
</tr>
<tr>
<td align="center"><sub>Obsidian</sub></td>
<td align="center"><sub>Warm Vinyl</sub></td>
<td align="center"><sub>Pearl Light</sub></td>
</tr>
</table>

<img src="docs/images/share-cards.jpg" alt="Share cards: Aura, Glass, Vinyl and Poster" width="100%" />
</div>

<br/>

### Not everything is everywhere

| | Web | Windows | Android |
| :--- | :---: | :---: | :---: |
| Word-synced lyrics with translation | ✓ | ✓ | ✓ |
| Crossfade, equalizer, offline songs | ✓ | ✓ | ✓ |
| Library sync, Discord, Last.fm | ✓ | ✓ | ✓ |
| Listen Together, AutoMix | ✓ | ✓ | ✓ |
| Mini player | | ✓ | |
| Cast, Android Auto, home-screen widgets | | | ✓ |

The Windows app is a native Rust program since 1.16.9: one process, no browser inside. Its source is on the [`native`](https://github.com/Sekiyyyyy/Wavly/tree/native) branch. [Version 1.16.6](https://github.com/Sekiyyyyy/Wavly/releases/tag/win-v1.16.6), built on Tauri, can stay installed next to it.

<br/>

## Build it yourself

<details open>
<summary><b>Web</b> · Node.js 22</summary>

```bash
cd web
corepack pnpm install
corepack pnpm dev        # http://localhost:5173
```

On Windows, `Start-Wavly.bat` does the same with a double click.

</details>

<details>
<summary><b>Windows</b> · Rust and the MSVC build tools</summary>

```bash
git clone -b native https://github.com/Sekiyyyyy/Wavly.git wavly-native
cd wavly-native
cargo run --release -p wavly
```

</details>

<details>
<summary><b>Android, Android TV, Wear OS</b> · JDK 17, Android SDK 37, NDK, CMake</summary>

```bash
./gradlew :app:assembleProdDebug       # phone
./gradlew :tv:assembleProdDebug        # TV
```

More in [`tv/README.md`](tv/README.md) and [`wearos/README.md`](wearos/README.md).

</details>

<details>
<summary><b>Listen Together server</b> · Go</summary>

```bash
cd backend
go run .
```

Protocol and hosting are in [`backend/README.md`](backend/README.md).

</details>

<details>
<summary><b>Your own copy of the web player</b> · Vercel</summary>

1. Import this repository in [Vercel](https://vercel.com/new).
2. Set **Root Directory** to `web`.
3. Deploy. No environment variables are needed.

`VITE_PARTY_SERVER_URL` points it to your own Listen Together server.

</details>

<br/>

## Where things are

| Path | What it is |
| :--- | :--- |
| `web/` | Web player: React, Vite, Tailwind |
| `app/`, `tv/`, `wearos/` | Android phone, TV and watch: Kotlin, Jetpack Compose, Media3 |
| `shared/`, `sharedUi/` | Kotlin code the Android apps have in common |
| `backend/` | Listen Together server: Go |
| `ios/` | iPhone shell around the web player |
| `desktop-tauri/` | Windows app up to 1.16.6 |
| [`native` branch](https://github.com/Sekiyyyyy/Wavly/tree/native) | Windows app from 1.16.9: Rust |
| [`logo-kit/`](logo-kit/) | Logos, icons and colours |

<br/>

## Taking part

Read [CONTRIBUTING.md](CONTRIBUTING.md) before a pull request, and [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) for how we treat each other. Please report security problems in private, as [SECURITY.md](SECURITY.md) describes. For anything else, write to `rzkyalfianno@gmail.com`.

## License

[GPLv3](LICENSE). Wavly grew out of [BitChord](https://github.com/kushagrasinghx/BitChord); everyone whose work is in it is named in [NOTICE.md](NOTICE.md).

Wavly is not affiliated with Google, YouTube, Apple or Spotify. Use it in line with the law and the terms of the services it plays from.
