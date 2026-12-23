# Wavly Native

Wavly for Windows without a browser in it: one Rust process that draws itself on the GPU.

It lives next to the Tauri version. It has its own window, its own folder (`%LOCALAPPDATA%\wavly-native`) and its own installer entry. On the first start it copies the library of the Tauri version (`%APPDATA%\Wavly\library.json`) and never writes to it. Sign-ins are in `account.bin` and `services.bin`, encrypted by Windows for its user.

## Build

Rust 1.90 or newer, and the MSVC build tools.

```powershell
cargo run --release -p wavly          # target\release\Wavly.exe
cargo test --workspace                # offline
cargo test -p wavly-core -- --ignored # asks YouTube, the lyrics services and the services playlists come from
.\scripts\package-windows.ps1         # portable .exe and Setup in dist\windows
```

## Where things are

| Path | What it is |
|---|---|
| `crates/wavly-core` | YouTube Music (`catalog.rs`), streams (`stream.rs`), lyrics (`lyrics.rs`), playlists of other services (`import.rs`, `matching.rs`), the library and how two of them merge (`library.rs`), listening statistics (`replay.rs`), the Wavly account (`account.rs`), Spotify and other services (`services.rs`) |
| `crates/wavly-player` | Queue, autoplay, crossfade, prefetching |
| `crates/wavly-audio` | Decoding, output, equalizer, spectrum |
| `crates/wavly` | The window. `frame.rs` is the layout (sidebar, player, dock), `pages.rs` and `library.rs` fill it, `theme.rs` has the looks, `accounts.rs` signing in and profiles, `share.rs` the song cards. `browser.rs` opens a WebView2 window for as long as somebody signs in to YouTube Music or Spotify |
| `vendor/rust-glass` | The UI toolkit, changed (see `NOTICE.md`) |

Releases are looked for under tags that begin with `native-v`, so the tags of the other platforms are not mistaken for updates. Pushing such a tag builds and publishes one. The version in `Cargo.toml` goes on from that of the Tauri app.
