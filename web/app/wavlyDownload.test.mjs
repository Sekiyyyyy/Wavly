import { describe, expect, it } from 'vitest';
import { compareSemverDesc, portalInfo } from './wavlyDownload.mjs';

const release = (tag_name, ...names) => ({
  tag_name,
  published_at: '2026-12-24T00:00:00Z',
  assets: names.map((name) => ({ name, size: 1, browser_download_url: `https://example.test/${tag_name}/${name}` })),
});
const tauri = release('win-v1.16.6', 'Wavly-Portable.exe', 'Wavly-Setup.exe');
const android = release('v1.16.8', 'Wavly-Android-Universal.apk', 'Wavly-Android.apk');
const native = release('native-v1.16.9', 'SHA256SUMS.txt', 'Wavly-1.16.9-windows-x86_64-Setup.exe', 'Wavly-1.16.9-windows-x86_64.exe');

describe('portalInfo', () => {
  it('offers the Rust app, tells the Tauri app of it, and keeps the last Tauri app', () => {
    const info = portalInfo([tauri, android, native].sort(compareSemverDesc));
    expect(info.versions).toMatchObject({ windows: '1.16.9', android: '1.16.8' });
    expect(info.files.windowsSetup.name).toBe('Wavly-1.16.9-windows-x86_64-Setup.exe');
    expect(info.files.windowsPortable.name).toBe('Wavly-1.16.9-windows-x86_64.exe');
    expect(info.files.windowsPrevious).toMatchObject({ ready: true, version: '1.16.6', name: 'Wavly-Setup.exe' });
    expect(info.version).toBe('1.16.9');
  });

  it('stays as it was without a Rust release', () => {
    const info = portalInfo([android, tauri]);
    expect(info.version).toBe('1.16.6');
    expect(info.files.windowsPortable.name).toBe('Wavly-Portable.exe');
    expect(info.files.windowsPrevious.ready).toBe(false);
  });
});
