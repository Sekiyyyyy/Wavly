# Wavly

Music streaming app for Android, Android TV, Wear OS, web, Windows and iOS. GPLv3, rebranded from BitChord (see `NOTICE.md`).

## Where things live

| Path | What it is |
|---|---|
| `app/` | Android phone app: Jetpack Compose, Media3, C++ DSP in `src/main/cpp` |
| `shared/` | Kotlin Multiplatform logic: InnerTube, lyrics, smart transitions, models |
| `sharedUi/` | Compose UI shared across targets: now-playing player, lyrics, artwork palette |
| `tv/` | Android TV UI. **Also compiles `app/src/main` sources, resources and assets** |
| `wearos/` | Watch app. `wearos/protocol` is also compiled into `app` |
| `web/app/` | React 19, Vite, Tailwind 4, Zustand. `@` is an alias for `web/app/src` |
| `desktop-tauri/` | **Current Windows app** (Rust, Tauri 2). Releases are built from here |
| `desktop/` | Older Electron shell. The release workflow does not build it |
| `ios/` | Swift WebView shell around the web build |
| `backend/` | Go server for Listen Together. `backend/cloudflare` is the same for Cloudflare Workers, and the one Wavly uses |
| `supabase/social_schema.sql` | Tables and RLS policies for library sync, profiles, follows, shared playlists |

In `shared` and `sharedUi`, most code is in `src/jvmSharedMain`, not `commonMain`.

## Very large files

Never read these whole. Grep for the symbol, then read only that range.

| File | Lines |
|---|---|
| `app/.../playback/PlaybackService.kt` | 11,000 |
| `app/.../MainActivity.kt` (the `WavlyApp` composable alone is about 5,700) | 6,600 |
| `sharedUi/.../ui/player/NowPlayingScreen.kt` | 4,800 |
| `app/.../ui/MainViewModel.kt` | 4,500 |
| `app/.../playback/CrossfadeController.kt` | 4,500 |
| `sharedUi/.../ui/player/PlayerLyrics.kt` | 3,300 |
| `app/.../ui/screens/SettingsSheet.kt` | 3,300 |

Put new features in new files instead of growing these.

## Commands

Web, from `web/`:

```bash
corepack pnpm dev            # http://localhost:5173
corepack pnpm -r typecheck
corepack pnpm -r test
```

Android, from the repo root. Needs JDK 17 and `ANDROID_HOME`. Flavors are `dev` and `prod`.

```bash
./gradlew :app:testDevDebugUnitTest --tests "com.wavly.music.SomeTest"   # one class, prefer this
./gradlew testDevDebugUnitTest                                           # everything, as CI runs it
./gradlew :app:assembleDevDebug
```

Backend, from `backend/`: `go test ./...` and `go run .`; from `backend/cloudflare/`: `node --test`

Run only the checks for the area you changed.

## Changes that must be made in more than one place

- **Proxy host allowlist:** `web/app/wavlyProxy.mjs` (dev, self-hosted and Vercel all import it), `desktop-tauri/src-tauri/src/proxy.rs` (Windows), `ios/Wavly/WavlyLocalServer.swift` (iOS).
- **Android and web share Supabase data:** `app/.../data/WavlyAccountLibrary.kt` and `app/.../social/WavlySocialRepository.kt` pair with `web/app/src/state/supabaseSync.ts` and `social.ts`.
- **Listen Together protocol and rules:** `backend/party`, `backend/main.go` and `backend/cloudflare/`.
- **Editing `app/src/main` can break `tv`.** Compile both.

## Releasing

Pushing a tag publishes a public release: `android-v*` builds Android only, `win-v*` builds Windows only. `v*` builds every platform, **unless** an `android-v*` release with the same version already has APKs; then it only republishes those APKs and builds no Windows or iOS.

Bump versions first:
- **Android:** `wavlyVersionCode` and `wavlyVersionName` in the root `build.gradle.kts`, and `android` in `web/app/src/config.ts`.
- **Windows:** `tauri.conf.json`, `Cargo.toml` and the user agent in `proxy.rs` (all under `desktop-tauri/src-tauri`), `windows` in `web/app/src/config.ts`, and the fallback in `web/app/wavlyDownload.mjs`.

## Design

- **Web:** use the tokens in `web/app/src/styles/tokens.css` and the theme in `global.css`. Do not hardcode colors, radii or font sizes.
- **Android:** theme in `app/.../ui/theme/Theme.kt`, artwork colors in `sharedUi/.../ui/theme/ArtworkPalette.kt`.
- Reuse what is in `ui/components` (Kotlin) or `web/app/src/components` before building something new.
- No placeholder data, invented stats or filler copy in the UI.

## Deeper docs, read only when relevant

- `web/docs/`: YouTube playback and sign-in, queue and player, lyrics, automix, Spotify and Discord
- `docs/LYRICS_TRANSLATION.md`
- `backend/README.md`: Listen Together protocol and deployment
- `CONTRIBUTING.md`: rules for audio changes and telemetry claims
