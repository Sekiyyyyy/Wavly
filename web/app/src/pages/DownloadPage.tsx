import { Download, Loader2, RefreshCw } from 'lucide-react';
import { useCallback, useEffect, useMemo, useState, type ReactNode } from 'react';
import { PageHeader } from '@/components/PageHeader';
import { config } from '@/config';

type PlatformKey = 'windows' | 'android' | 'ios';
type DeviceKind = PlatformKey | 'other';

interface DownloadFileInfo {
  ready: boolean;
  name: string | null;
  size: number;
  url: string | null;
}

interface DownloadPortalInfo {
  version: string;
  versions?: { windows: string };
  publishedAt: string | null;
  files: {
    windowsSetup: DownloadFileInfo;
    windowsPortable: DownloadFileInfo;
    windowsPrevious?: DownloadFileInfo & { version: string | null };
    androidApk: DownloadFileInfo;
    androidApkUniversal?: DownloadFileInfo;
    iosIpa?: DownloadFileInfo;
  };
}

function WindowsMark({ size = 18 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M3 4.6 11.2 3.5v8H3v-6.9Zm9.3-1.25L21 2v9.5h-8.7V3.35ZM3 12.6h8.2v8L3 19.45V12.6Zm9.3 0H21V22l-8.7-1.25V12.6Z" />
    </svg>
  );
}

function AndroidMark({ size = 18 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M16.53 8.06 18 5.51a.45.45 0 1 0-.78-.45l-1.5 2.6a9.06 9.06 0 0 0-7.44 0l-1.5-2.6a.45.45 0 1 0-.78.45l1.47 2.55A8.44 8.44 0 0 0 3 15.25V16a1 1 0 0 0 1 1h16a1 1 0 0 0 1-1v-.75a8.44 8.44 0 0 0-4.47-7.19ZM8.5 13.75a1 1 0 1 1 0-2 1 1 0 0 1 0 2Zm7 0a1 1 0 1 1 0-2 1 1 0 0 1 0 2Z" />
    </svg>
  );
}

function AppleMark({ size = 18 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M16.37 12.66c-.03-2.16 1.76-3.2 1.84-3.25-1.01-1.47-2.57-1.67-3.13-1.69-1.33-.14-2.61.79-3.29.79-.68 0-1.72-.77-2.83-.75-1.46.02-2.8.85-3.55 2.15-1.51 2.63-.39 6.52 1.09 8.65.72 1.04 1.58 2.21 2.71 2.17 1.09-.04 1.5-.7 2.81-.7 1.32 0 1.69.7 2.84.68 1.17-.02 1.91-1.06 2.63-2.11.83-1.21 1.17-2.38 1.19-2.44-.03-.01-2.29-.88-2.31-3.5ZM14.22 6.23c.6-.73 1.01-1.74.9-2.75-.87.04-1.93.58-2.55 1.31-.56.64-1.04 1.67-.91 2.66.97.08 1.96-.49 2.56-1.22Z" />
    </svg>
  );
}

function detectDevice(): DeviceKind {
  if (typeof navigator === 'undefined') return 'other';
  const ua = navigator.userAgent.toLowerCase();
  if (
    ua.includes('iphone') ||
    ua.includes('ipad') ||
    ua.includes('ipod') ||
    (ua.includes('macintosh') && typeof navigator.maxTouchPoints === 'number' && navigator.maxTouchPoints > 1)
  ) {
    return 'ios';
  }
  if (ua.includes('android')) return 'android';
  if (ua.includes('windows') || ua.includes('win64') || ua.includes('win32')) return 'windows';
  return 'other';
}

function formatSize(bytes: number): string | null {
  if (!bytes || bytes <= 0) return null;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatDate(iso: string | null | undefined): string | null {
  if (!iso) return null;
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return null;
  return d.toLocaleDateString('id-ID', { day: 'numeric', month: 'short', year: 'numeric' });
}

interface PackageRowProps {
  icon: ReactNode;
  title: string;
  detail: string;
  filename: string;
  sizeBytes: number;
  href: string;
  loading: boolean;
  onRefresh: () => void;
}

function PackageRow({ icon, title, detail, filename, sizeBytes, href, loading, onRefresh }: PackageRowProps) {
  const sizeLabel = formatSize(sizeBytes);

  return (
    <div className="flex items-center justify-between gap-4 px-4 py-3.5 transition-colors hover:bg-white/[0.025] max-sm:flex-wrap">
      <div className="flex min-w-0 flex-1 items-center gap-3.5">
        <span className="grid size-9 flex-none place-items-center rounded-[9px] border border-white/[0.08] bg-white/[0.04] text-secondary">
          {icon}
        </span>
        <div className="min-w-0">
          <div className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5">
            <span className="type-body-emphasized text-primary">{title}</span>
            <span className="font-mono text-[11px] text-tertiary">{filename}</span>
          </div>
          <p className="mt-0.5 truncate type-caption-1 text-secondary">{detail}</p>
        </div>
      </div>

      <div className="flex flex-none items-center gap-3 max-sm:w-full max-sm:justify-between max-sm:ps-[50px]">
        <span className="tabular-nums type-caption-1 text-tertiary">{sizeLabel ?? '—'}</span>
        {href ? (
          <a
            href={href}
            download={filename}
            className="inline-flex h-8 items-center gap-1.5 rounded-[8px] border border-white/[0.1] bg-white/[0.06] px-3 type-caption-1 font-medium text-primary transition-all duration-150 hover:border-white/[0.18] hover:bg-white/[0.11] active:scale-[0.98]"
          >
            <Download size={13} strokeWidth={2.2} />
            <span>Unduh</span>
          </a>
        ) : (
          <button
            type="button"
            onClick={onRefresh}
            className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-[8px] border border-white/[0.08] bg-transparent px-3 type-caption-1 text-secondary transition-colors hover:bg-white/[0.05] hover:text-primary"
          >
            {loading ? <Loader2 size={13} className="animate-spin" /> : <RefreshCw size={13} />}
            <span>{loading ? 'Memuat' : 'Cek lagi'}</span>
          </button>
        )}
      </div>
    </div>
  );
}

const INSTALL_GUIDES: Record<PlatformKey, { label: string; steps: ReactNode[] }> = {
  windows: {
    label: 'Windows',
    steps: [
      <>
        Unduh <span className="text-primary">Installer (.exe)</span> untuk pasang permanen, atau{' '}
        <span className="text-primary">Portable (.exe)</span> jika ingin langsung jalan tanpa install.
      </>,
      <>
        Jika muncul peringatan Windows SmartScreen, pilih <span className="text-primary">More info</span> lalu{' '}
        <span className="text-primary">Run anyway</span>.
      </>,
      <>Buka Wavly — streaming dan library lokal langsung aktif tanpa konfigurasi tambahan.</>,
    ],
  },
  android: {
    label: 'Android',
    steps: [
      <>
        Unduh <span className="text-primary">Wavly-Android.apk</span> (pilih versi Universal jika memakai HP 32-bit lama).
      </>,
      <>
        Buka file dari notifikasi atau File Manager, lalu izinkan{' '}
        <span className="text-primary">Install unknown apps</span> bila diminta.
      </>,
      <>
        Ketuk <span className="text-primary">Install</span>. Rilis selanjutnya bisa langsung menimpa update tanpa hapus versi
        lama.
      </>,
    ],
  },
  ios: {
    label: 'iPhone',
    steps: [
      <>
        Unduh <span className="text-primary">Wavly-iOS.ipa</span> langsung dari daftar di atas.
      </>,
      <>
        Pasang ke iPhone melalui installer IPA pilihanmu (seperti <span className="text-primary">Sideloadly</span> via PC/Mac,{' '}
        <span className="text-primary">TrollStore</span>, atau <span className="text-primary">E-Sign</span>).
      </>,
      <>
        Jika muncul <em>Untrusted Developer</em>, buka{' '}
        <span className="text-primary">Settings → General → VPN &amp; Device Management</span> lalu ketuk{' '}
        <span className="text-primary">Trust</span>.
      </>,
    ],
  },
};

/** Wavly Download Portal — quiet native release directory for Windows, Android, and iOS. */
export default function DownloadPage() {
  const device = useMemo(() => detectDevice(), []);
  const [guideTab, setGuideTab] = useState<PlatformKey>(() => (device === 'other' ? 'windows' : device));
  const [portalInfo, setPortalInfo] = useState<DownloadPortalInfo | null>(null);
  const [loading, setLoading] = useState(true);

  const loadInfo = useCallback(async () => {
    setLoading(true);
    try {
      const res = await fetch('/api/download?info=1', { cache: 'no-store' });
      if (res.ok) {
        const data = (await res.json()) as DownloadPortalInfo;
        setPortalInfo(data);
      }
    } catch {
      // Offline or local dev without API — handled gracefully.
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadInfo();
  }, [loadInfo]);

  const winSetupInfo = portalInfo?.files.windowsSetup;
  const winPortableInfo = portalInfo?.files.windowsPortable;
  const winPreviousInfo = portalInfo?.files.windowsPrevious;
  const androidInfo = portalInfo?.files.androidApk;
  const androidUniversalInfo = portalInfo?.files.androidApkUniversal;
  const iosInfo = portalInfo?.files.iosIpa;

  const winSetupHref = config.windowsSetupUrl || (winSetupInfo?.ready && winSetupInfo.url ? winSetupInfo.url : '');
  const winPortableHref =
    config.windowsPortableUrl || (winPortableInfo?.ready && winPortableInfo.url ? winPortableInfo.url : '');
  const androidHref = config.androidApkUrl || (androidInfo?.ready && androidInfo.url ? androidInfo.url : '');
  const androidUniversalHref =
    androidUniversalInfo?.ready && androidUniversalInfo.url ? androidUniversalInfo.url : '';
  const iosHref = config.iosIpaUrl || (iosInfo?.ready && iosInfo.url ? iosInfo.url : '');

  const version = portalInfo?.versions?.windows || portalInfo?.version || config.appVersion.windows;
  const publishedLabel = formatDate(portalInfo?.publishedAt);

  const windowsFilename = winSetupInfo?.name || 'Wavly-Setup.exe';
  const portableFilename = winPortableInfo?.name || 'Wavly-Portable.exe';
  const androidFilename = androidInfo?.name || 'Wavly-Android.apk';
  const androidUniversalFilename = androidUniversalInfo?.name || 'Wavly-Android-Universal.apk';
  const iosFilename = iosInfo?.name || 'Wavly-iOS.ipa';

  const primaryPick: {
    platform: PlatformKey;
    title: string;
    subtitle: string;
    filename: string;
    sizeBytes: number;
    href: string;
    icon: ReactNode;
  } =
    device === 'android'
      ? {
          platform: 'android',
          title: 'Wavly untuk Android',
          subtitle: 'Android 8.0+ · Native Media3 audio & pemutaran latar belakang',
          filename: androidFilename,
          sizeBytes: androidInfo?.size ?? 0,
          href: androidHref,
          icon: <AndroidMark size={20} />,
        }
      : device === 'ios'
        ? {
            platform: 'ios',
            title: 'Wavly untuk iPhone & iPad',
            subtitle: 'iOS 16.0+ · Background audio, Lock Screen & offline lokal',
            filename: iosFilename,
            sizeBytes: iosInfo?.size ?? 0,
            href: iosHref,
            icon: <AppleMark size={20} />,
          }
        : {
            platform: 'windows',
            title: 'Wavly untuk Windows',
            subtitle: 'Windows 10 / 11 (64-bit) · Rust native, super ringan & hemat RAM',
            filename: windowsFilename,
            sizeBytes: winSetupInfo?.size ?? 0,
            href: winSetupHref,
            icon: <WindowsMark size={19} />,
          };

  const primarySize = formatSize(primaryPick.sizeBytes);

  return (
    <div className="mx-auto max-w-[calc(760px+2*var(--body-gutter))] pb-[120px]">
      <PageHeader title="Download" />

      <div className="mx-(--body-gutter) mt-2 space-y-8">
        {/* Quiet release metadata bar */}
        <div className="flex flex-wrap items-center justify-between gap-2 text-secondary">
          <p className="type-callout">
            Rilis <span className="font-medium text-primary">v{version}</span>
            {publishedLabel && <span> · {publishedLabel}</span>}
            <span> · Unduh langsung tanpa akun</span>
          </p>
          <button
            type="button"
            onClick={() => void loadInfo()}
            disabled={loading}
            className="inline-flex cursor-pointer items-center gap-1.5 type-caption-1 text-tertiary transition-colors hover:text-primary disabled:opacity-50"
          >
            <RefreshCw size={12} className={loading ? 'animate-spin' : ''} />
            <span>Perbarui</span>
          </button>
        </div>

        {/* Focused primary installer strip for the user's device */}
        <section
          aria-label="Unduhan Utama"
          className="flex flex-wrap items-center justify-between gap-4 rounded-[14px] border border-white/[0.09] bg-white/[0.03] px-5 py-4"
        >
          <div className="flex min-w-0 flex-1 items-center gap-3.5">
            <div className="grid size-11 flex-none place-items-center rounded-[11px] border border-white/[0.1] bg-white/[0.05] text-primary">
              {primaryPick.icon}
            </div>
            <div className="min-w-0">
              <h2 className="type-title-3-emphasized text-primary">{primaryPick.title}</h2>
              <p className="mt-0.5 truncate type-callout text-secondary">{primaryPick.subtitle}</p>
              <p className="mt-1 font-mono text-[11px] text-tertiary">
                {primaryPick.filename}
                {primarySize ? ` · ${primarySize}` : ''}
              </p>
            </div>
          </div>

          {primaryPick.href ? (
            <a
              href={primaryPick.href}
              download={primaryPick.filename}
              className="inline-flex h-10 flex-none items-center gap-2 rounded-[10px] bg-key px-4 type-callout-emphasized text-white transition-all duration-150 hover:brightness-110 active:scale-[0.98] max-sm:w-full max-sm:justify-center"
            >
              <Download size={15} strokeWidth={2.3} />
              <span>Unduh sekarang</span>
            </a>
          ) : (
            <button
              type="button"
              onClick={() => void loadInfo()}
              className="inline-flex h-10 flex-none cursor-pointer items-center gap-2 rounded-[10px] border border-white/[0.1] bg-white/[0.06] px-4 type-callout-emphasized text-primary transition-colors hover:bg-white/[0.1] max-sm:w-full max-sm:justify-center"
            >
              {loading ? <Loader2 size={15} className="animate-spin" /> : <RefreshCw size={15} />}
              <span>{loading ? 'Memeriksa build…' : 'Cek ketersediaan'}</span>
            </button>
          )}
        </section>

        {/* Desktop packages */}
        <section aria-label="Paket Desktop">
          <h3 className="mb-2 px-1 type-subhead-emphasized uppercase tracking-[0.04em] text-secondary">Desktop</h3>
          <div className="divide-y divide-white/[0.06] overflow-hidden rounded-[12px] border border-white/[0.07] bg-quinary">
            <PackageRow
              icon={<WindowsMark size={17} />}
              title="Windows Installer"
              detail="Windows 10/11 (64-bit) · Rust native, ringan & hemat RAM"
              filename={windowsFilename}
              sizeBytes={winSetupInfo?.size ?? 0}
              href={winSetupHref}
              loading={loading}
              onRefresh={() => void loadInfo()}
            />
            <PackageRow
              icon={<WindowsMark size={17} />}
              title="Windows Portable"
              detail="Windows 10/11 (64-bit) · Single-file Rust .exe tanpa install"
              filename={portableFilename}
              sizeBytes={winPortableInfo?.size ?? 0}
              href={winPortableHref}
              loading={loading}
              onRefresh={() => void loadInfo()}
            />
            {winPreviousInfo?.ready && winPreviousInfo.url && (
              <PackageRow
                icon={<WindowsMark size={17} />}
                title={`Windows ${winPreviousInfo.version}`}
                detail="Versi sebelumnya, dengan Listen Together, AutoMix & video musik"
                filename={winPreviousInfo.name ?? 'Wavly-Setup.exe'}
                sizeBytes={winPreviousInfo.size}
                href={winPreviousInfo.url}
                loading={loading}
                onRefresh={() => void loadInfo()}
              />
            )}
          </div>
        </section>

        {/* Mobile packages */}
        <section aria-label="Paket Mobile">
          <h3 className="mb-2 px-1 type-subhead-emphasized uppercase tracking-[0.04em] text-secondary">Mobile</h3>
          <div className="divide-y divide-white/[0.06] overflow-hidden rounded-[12px] border border-white/[0.07] bg-quinary">
            <PackageRow
              icon={<AndroidMark size={18} />}
              title="Android APK (ARM64)"
              detail="Android 8.0+ · Ringan, cocok untuk mayoritas HP"
              filename={androidFilename}
              sizeBytes={androidInfo?.size ?? 0}
              href={androidHref}
              loading={loading}
              onRefresh={() => void loadInfo()}
            />
            <PackageRow
              icon={<AndroidMark size={18} />}
              title="Android APK (Universal)"
              detail="Android 8.0+ · Kompatibel untuk perangkat 32-bit lama"
              filename={androidUniversalFilename}
              sizeBytes={androidUniversalInfo?.size ?? 0}
              href={androidUniversalHref}
              loading={loading}
              onRefresh={() => void loadInfo()}
            />
            <PackageRow
              icon={<AppleMark size={18} />}
              title="iOS App (IPA)"
              detail="iOS 16.0+ · Background audio & Lock Screen"
              filename={iosFilename}
              sizeBytes={iosInfo?.size ?? 0}
              href={iosHref}
              loading={loading}
              onRefresh={() => void loadInfo()}
            />
          </div>
        </section>

        {/* Compact tabbed installation notes */}
        <section aria-label="Panduan Instalasi">
          <div className="mb-2 flex items-center justify-between gap-3 px-1">
            <h3 className="type-subhead-emphasized uppercase tracking-[0.04em] text-secondary">Cara Install</h3>
            <div
              role="tablist"
              aria-label="Pilih platform"
              className="inline-flex rounded-[8px] border border-white/[0.07] bg-quinary p-0.5"
            >
              {(['windows', 'android', 'ios'] as PlatformKey[]).map((key) => {
                const active = guideTab === key;
                return (
                  <button
                    key={key}
                    type="button"
                    role="tab"
                    aria-selected={active}
                    onClick={() => setGuideTab(key)}
                    className={`cursor-pointer rounded-[6px] px-2.5 py-1 type-caption-1 font-medium transition-colors ${
                      active ? 'bg-white/[0.11] text-primary' : 'text-secondary hover:text-primary'
                    }`}
                  >
                    {INSTALL_GUIDES[key].label}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="rounded-[12px] border border-white/[0.07] bg-quinary px-5 py-4">
            <ol className="space-y-2.5 type-callout text-secondary">
              {INSTALL_GUIDES[guideTab].steps.map((step, idx) => (
                <li key={idx} className="flex items-start gap-3">
                  <span className="mt-0.5 grid size-5 flex-none place-items-center rounded-full bg-white/[0.06] font-mono text-[11px] tabular-nums text-secondary">
                    {idx + 1}
                  </span>
                  <span className="leading-relaxed">{step}</span>
                </li>
              ))}
            </ol>
          </div>
        </section>

        {/* Quiet web-app note */}
        <p className="px-1 type-caption-1 text-tertiary">
          Ingin tanpa unduh aplikasi? Wavly Web bisa langsung dipakai atau dipasang sebagai pintasan lewat menu browser
          (&ldquo;Install App&rdquo; / &ldquo;Add to Home Screen&rdquo;).
        </p>
      </div>
    </div>
  );
}
