# Where this comes from

Wavly for Windows is distributed under the GNU General Public License v3.0, see [LICENSE](LICENSE). It puts two projects together:

- **[Wavly](https://github.com/Sekiyyyyy/Wavly)** (GPL-3.0), itself built on [BitChord](https://github.com/kushagrasinghx/BitChord): how YouTube Music is asked, how streams are found, the lyrics sources, the format of the library and of the statistics, the layout, the looks.
- **[Rustify](https://github.com/Davidonchik/rustify)** (MIT, [license](LICENSES/Rustify-MIT.txt)): the native window, the audio engine, the equalizer, the mini player, the installer.

Everything Rustify has for Spotify was removed, above all its PlayPlay module. That one decrypts Spotify's copy protection and is under CC BY-NC-SA 4.0, which cannot be combined with the GPL.

Also in this repository, changed where noted:

- `vendor/rust-glass`: [rust-glass](https://github.com/MasterKPG/rust-glass), MIT or Apache-2.0. Changed: `Theme::solid` draws opaque surfaces, `Theme::mirror` makes a light interface of a dark one, a hidden window gives its textures back and a covered one is not drawn, a frame is drawn no more often than the screen shows one and not at all without a change, blurred backdrops at half the size, `Painter::text_sung` for lyrics, `Context::wave`, more icons, `Painter::video_nv12` for the range of colors that streams have, and only the place of a video is drawn again.
- The wave behind the full screen player is the shader of Wavly's `MeshBackdrop.tsx`.
- How lyrics move (`crates/wavly/src/sung.rs`) was written anew after [am-lyrics](https://www.npmjs.com/package/@uimaxbai/am-lyrics), MPL-2.0, which Wavly shows them with on the web.
- AutoMix (`crates/wavly-audio/src/mix.rs`): when and for how long two songs are mixed, and how their basses change over, follows [AutoMix](https://github.com/heydavidf/automix) by David Finnegan. That file is under the [AGPL-3.0](LICENSES/AutoMix-AGPL-3.0.txt), which section 13 of the GPL-3.0 allows next to the rest. How beats are found (`beats.rs`) and how sound is stretched was written anew.
- `assets/fonts`: [DM Sans](https://github.com/googlefonts/dm-fonts) and [Plus Jakarta Sans](https://github.com/tokotype/PlusJakartaSans), both under the [SIL Open Font License 1.1](LICENSES/Fonts-OFL-1.1.txt).
- The logos of Spotify, Deezer and Last.fm are those of [Simple Icons](https://simpleicons.org), CC0. They belong to their companies and only mark the accounts of these services.
- `vendor/symphonia-codec-vorbis`: part of [Symphonia](https://github.com/pdeljanov/Symphonia), MPL-2.0.

Wavly is not affiliated with Google, YouTube or Spotify.
