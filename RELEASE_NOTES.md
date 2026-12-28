# Wavly 1.17.7

## What’s new

- One artist has one name: the older songs of Tulus are no longer by “Muhammad Tulus”.
- Pressing a line far away in the lyrics no longer closes Wavly.
- Small windows: nothing lies over anything else in playlists, albums, Replay, Local files, profiles and the lyrics panel.
- Titles in Korean, Japanese, Chinese and Cyrillic have the same typeface everywhere.
- If Wavly ever closes by itself, it leaves a crash.log that says why.

YouTube credits a song with the name its release was delivered under. Wavly shows the name on the artist’s own page instead, once it has met the artist: in a search, on their page, or when one of their songs plays. Wavly closed when you scrolled through the lyrics and then pressed a line, in the full screen player, the panel and on the card. The log is in %LOCALAPPDATA%\wavly-native, and stays on your PC: please add it when you report a crash.

## Which file

- `…-Setup.exe` installs it for your user, over an older version. The other `.exe` runs without installing.
- The files are not signed, so SmartScreen may ask: **More info**, then **Run anyway**. `SHA256SUMS.txt` has their checksums.
- The source of this version is what the tag `native-v1.17.7` points at.
