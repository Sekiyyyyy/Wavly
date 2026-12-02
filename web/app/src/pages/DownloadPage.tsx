import {
  CheckCircle2,
  Download,
  Globe,
  Info,
  Laptop,
  Package,
  ShieldCheck,
  Smartphone,
  Sparkles,
  Waves,
} from 'lucide-react';
import { useMemo, useState } from 'react';
import { PageHeader } from '@/components/PageHeader';
import { LogoMark } from '@/components/icons/LogoMark';
import { SonicWaveVisualizer } from '@/components/SonicWaveVisualizer';
import { config } from '@/config';
import { useDirectProxy } from '@/lib/directProxy';
import { usePlayer } from '@/state/player';

type DeviceKind = 'windows' | 'android' | 'other';

function detectDevice(): DeviceKind {
  if (typeof navigator === 'undefined') return 'other';
  const ua = navigator.userAgent.toLowerCase();
  if (ua.includes('android')) return 'android';
  if (ua.includes('windows') || ua.includes('win64') || ua.includes('win32')) return 'windows';
  return 'other';
}

function DownloadAction({
  href,
  filename,
  label,
  meta,
  primary,
  onUnavailable,
}: {
  href: string;
  filename: string;
  label: string;
  meta: string;
  primary?: boolean;
  onUnavailable: () => void;
}) {
  const base = primary
    ? 'wavly-gradient-bg text-white shadow-[var(--wavly-glow-shadow)] hover:scale-[1.01] active:scale-[0.99]'
    : 'border border-divider bg-quinary text-primary hover:border-key/40 hover:bg-quaternary';

  const content = (
    <>
      <Download size={16} strokeWidth={2.3} className="flex-none" />
      <span className="min-w-0 flex-1 text-left">
        <span className="block type-body-emphasized leading-tight">{label}</span>
        <span className={`block type-caption-1 leading-tight ${primary ? 'text-white/80' : 'text-secondary'}`}>{meta}</span>
      </span>
    </>
  );

  if (href) {
    return (
      <a
        href={href}
        download={filename}
        target="_blank"
        rel="noopener noreferrer"
        className={`flex w-full items-center gap-3 rounded-[14px] px-4 py-3 transition-all duration-150 ${base}`}
      >
        {content}
      </a>
    );
  }

  return (
    <button
      type="button"
      onClick={onUnavailable}
      className={`flex w-full cursor-pointer items-center gap-3 rounded-[14px] px-4 py-3 transition-all duration-150 ${base}`}
    >
      {content}
      <span
        className={`flex-none rounded-pill px-2.5 py-0.5 type-caption-2 uppercase tracking-[0.06em] ${
          primary ? 'bg-white/20 text-white' : 'bg-quaternary text-secondary'
        }`}
      >
        Soon
      </span>
    </button>
  );
}

/** Built-in Wavly Download Portal for Windows (.exe) and Android (.apk). */
export default function DownloadPage() {
  const device = useMemo(() => detectDevice(), []);
  const playing = usePlayer((s) => s.status === 'playing' || s.status === 'buffering');
  const directProxy = useDirectProxy();
  const [noticePlatform, setNoticePlatform] = useState<'windows' | 'android' | null>(null);

  const windowsFilename = `Wavly-${config.appVersion.windows}-Setup.exe`;
  const portableFilename = `Wavly-${config.appVersion.windows}-Portable.exe`;
  const androidFilename = `Wavly-${config.appVersion.android}.apk`;

  const deviceLabel =
    device === 'windows' ? 'Detected: Windows PC' : device === 'android' ? 'Detected: Android' : 'Web Browser';

  const windowsCard = (
    <article
      key="windows"
      className={`wavly-sonic-card relative flex flex-col rounded-[20px] p-6 transition-all ${
        device === 'windows' ? 'ring-1 ring-key/50' : ''
      }`}
    >
      <div className="flex items-start justify-between gap-3">
        <div className="flex items-center gap-3.5">
          <div className="grid size-12 flex-none place-items-center rounded-[14px] wavly-gradient-bg text-white shadow-[var(--wavly-glow-shadow)]">
            <Laptop size={24} strokeWidth={2.1} />
          </div>
          <div>
            <h2 className="type-title-2 text-primary">Wavly for Windows</h2>
            <p className="type-callout text-secondary">
              v{config.appVersion.windows} · Windows 10 / 11 (64-bit)
            </p>
          </div>
        </div>
        {device === 'windows' && (
          <span className="inline-flex items-center gap-1 rounded-pill border border-key/35 bg-nav-selected px-2.5 py-1 type-caption-2 text-key uppercase tracking-[0.06em]">
            <Sparkles size={11} />
            Recommended
          </span>
        )}
      </div>

      <p className="mt-4 type-body-reduced text-secondary">
        Aplikasi desktop mandiri dengan built-in Direct Stream Proxy — tanpa browser tambahan, tanpa ekstensi, dan langsung jalan
        dari koneksi internet lokalmu.
      </p>

      <ul className="mt-4 space-y-2 type-callout text-secondary">
        <li className="flex items-center gap-2">
          <CheckCircle2 size={15} className="flex-none text-key" />
          <span>Built-in Direct Stream Proxy (stabil tanpa timeout server)</span>
        </li>
        <li className="flex items-center gap-2">
          <CheckCircle2 size={15} className="flex-none text-key" />
          <span>Tersedia versi Installer (Setup) &amp; Portable (tanpa install)</span>
        </li>
        <li className="flex items-center gap-2">
          <CheckCircle2 size={15} className="flex-none text-key" />
          <span>Obsidian &amp; Sonic Glass UI + Local Library privat di perangkat</span>
        </li>
      </ul>

      <div className="mt-6 flex flex-col gap-2.5">
        <DownloadAction
          href={config.windowsSetupUrl}
          filename={windowsFilename}
          label="Download Windows Installer (.exe)"
          meta={`${windowsFilename} · ~113 MB`}
          primary
          onUnavailable={() => setNoticePlatform('windows')}
        />
        <DownloadAction
          href={config.windowsPortableUrl}
          filename={portableFilename}
          label="Download Windows Portable (.exe)"
          meta={`${portableFilename} · ~106 MB · Langsung klik jalan`}
          onUnavailable={() => setNoticePlatform('windows')}
        />
      </div>

      {noticePlatform === 'windows' && (
        <div className="mt-4 flex items-start gap-2.5 rounded-[12px] border border-key/30 bg-nav-selected p-3.5 type-callout text-primary">
          <Info size={16} className="mt-0.5 flex-none text-key" />
          <div className="space-y-1">
            <p className="font-semibold">Tautan unduhan Windows belum ditautkan</p>
            <p className="text-secondary">
              Upload file <code className="text-primary">{windowsFilename}</code> &amp;{' '}
              <code className="text-primary">{portableFilename}</code> ke storage file (misal Google Drive / Cloudflare R2 /
              hosting pribadi), lalu isi <code className="text-primary">VITE_WINDOWS_SETUP_URL</code> dan{' '}
              <code className="text-primary">VITE_WINDOWS_PORTABLE_URL</code> di Environment Variables Vercel.
            </p>
          </div>
        </div>
      )}
    </article>
  );

  const androidCard = (
    <article
      key="android"
      className={`wavly-sonic-card relative flex flex-col rounded-[20px] p-6 transition-all ${
        device === 'android' ? 'ring-1 ring-key/50' : ''
      }`}
    >
      <div className="flex items-start justify-between gap-3">
        <div className="flex items-center gap-3.5">
          <div className="grid size-12 flex-none place-items-center rounded-[14px] bg-[linear-gradient(135deg,#7c3aed,#fa2d55)] text-white shadow-[var(--wavly-glow-shadow)]">
            <Smartphone size={24} strokeWidth={2.1} />
          </div>
          <div>
            <h2 className="type-title-2 text-primary">Wavly for Android</h2>
            <p className="type-callout text-secondary">
              v{config.appVersion.android} · Android 8.0+ (Universal APK)
            </p>
          </div>
        </div>
        {device === 'android' && (
          <span className="inline-flex items-center gap-1 rounded-pill border border-key/35 bg-nav-selected px-2.5 py-1 type-caption-2 text-key uppercase tracking-[0.06em]">
            <Sparkles size={11} />
            Recommended
          </span>
        )}
      </div>

      <p className="mt-4 type-body-reduced text-secondary">
        Aplikasi native Android berbasis Jetpack Compose &amp; Media3 untuk pemutaran audio mulus di latar belakang, lirik
        sinkron per-kata, dan kontrol penuh.
      </p>

      <ul className="mt-4 space-y-2 type-callout text-secondary">
        <li className="flex items-center gap-2">
          <CheckCircle2 size={15} className="flex-none text-key" />
          <span>Native Media3 Hi-Res audio &amp; pemutaran layar mati</span>
        </li>
        <li className="flex items-center gap-2">
          <CheckCircle2 size={15} className="flex-none text-key" />
          <span>Automix beat-matching, lirik real-time &amp; Listen Together</span>
        </li>
        <li className="flex items-center gap-2">
          <CheckCircle2 size={15} className="flex-none text-key" />
          <span>Mendukung Android Auto, Cast &amp; Wear OS companion</span>
        </li>
      </ul>

      <div className="mt-6 flex flex-col gap-2.5">
        <DownloadAction
          href={config.androidApkUrl}
          filename={androidFilename}
          label="Download Android App (.apk)"
          meta={`${androidFilename} · ARM64 / Universal`}
          primary
          onUnavailable={() => setNoticePlatform('android')}
        />
      </div>

      {noticePlatform === 'android' && (
        <div className="mt-4 flex items-start gap-2.5 rounded-[12px] border border-key/30 bg-nav-selected p-3.5 type-callout text-primary">
          <Info size={16} className="mt-0.5 flex-none text-key" />
          <div className="space-y-1">
            <p className="font-semibold">Tautan unduhan Android APK belum ditautkan</p>
            <p className="text-secondary">
              Upload file <code className="text-primary">{androidFilename}</code> ke storage file (misal Google Drive /
              Cloudflare R2 / hosting pribadi), lalu isi <code className="text-primary">VITE_ANDROID_APK_URL</code> di
              Environment Variables Vercel.
            </p>
          </div>
        </div>
      )}
    </article>
  );

  const orderedCards = device === 'android' ? [androidCard, windowsCard] : [windowsCard, androidCard];

  return (
    <div className="mx-auto max-w-[calc(1040px+2*var(--body-gutter))] pb-[120px]">
      <PageHeader title="Download Portal" />

      <div className="mx-(--body-gutter) mt-4 space-y-6">
        {/* Hero Banner */}
        <section className="wavly-sonic-card relative overflow-hidden rounded-[22px] px-7 py-6 shadow-glass max-sm:px-5 max-sm:py-5">
          <div
            aria-hidden="true"
            className="pointer-events-none absolute -top-20 -left-12 size-64 rounded-full bg-[radial-gradient(circle,rgba(250,45,85,0.22),transparent_68%)]"
          />
          <div
            aria-hidden="true"
            className="pointer-events-none absolute -right-16 -bottom-24 size-72 rounded-full bg-[radial-gradient(circle,rgba(124,58,237,0.24),transparent_68%)]"
          />
          <SonicWaveVisualizer
            active={playing}
            mode="hero"
            className="pointer-events-none absolute inset-0 size-full opacity-80"
          />

          <div className="relative z-1 flex flex-wrap items-center justify-between gap-4">
            <div className="min-w-0 flex-1">
              <div className="inline-flex flex-wrap items-center gap-2">
                <span className="inline-flex items-center gap-2 rounded-pill border border-divider bg-quinary px-3 py-1">
                  <LogoMark size={15} variant="accent" />
                  <span className="type-caption-2 font-semibold tracking-[0.08em] text-secondary uppercase">
                    Wavly Download Portal
                  </span>
                </span>
                <span className="inline-flex items-center gap-1.5 rounded-pill border border-key/30 bg-nav-selected px-3 py-1 type-caption-2 text-key">
                  <Waves size={12} />
                  <span>{deviceLabel}</span>
                </span>
              </div>

              <h2 className="mt-3 type-[800_28px/34px] tracking-[-0.025em] text-primary max-sm:type-[800_22px/28px]">
                Dengarkan Wavly di <span className="wavly-gradient-text">Windows &amp; Android</span>.
              </h2>
              <p className="mt-1.5 max-w-[600px] type-body-reduced text-secondary">
                Unduh langsung dari portal ini tanpa ekstensi browser, tanpa login wajib, dan tanpa database server. Semua
                library tersimpan aman di perangkatmu sendiri.
              </p>
            </div>
          </div>
        </section>

        {/* Platform Cards */}
        <section className="grid grid-cols-2 gap-5 max-md:grid-cols-1" aria-label="Platform Downloads">
          {orderedCards}
        </section>

        {/* Web Player Info Bar */}
        <section className="flex flex-wrap items-center justify-between gap-4 rounded-[16px] border border-divider bg-quinary px-5 py-4">
          <div className="flex items-center gap-3.5">
            <div className="grid size-10 flex-none place-items-center rounded-[11px] bg-quaternary text-primary">
              <Globe size={20} strokeWidth={2} />
            </div>
            <div>
              <h3 className="type-title-3-emphasized text-primary">Wavly Web Player (Sedang Aktif)</h3>
              <p className="type-callout text-secondary">
                Bisa juga dipasang langsung sebagai pintasan aplikasi dari menu browser (&ldquo;Install App&rdquo; /
                &ldquo;Add to Home Screen&rdquo;).
              </p>
            </div>
          </div>
          {directProxy.available && (
            <span className="inline-flex items-center gap-1.5 rounded-pill border border-green/35 bg-green/10 px-3 py-1 type-callout-emphasized text-green">
              <span className="size-1.5 rounded-full bg-green" />
              <span>Direct Stream Active</span>
            </span>
          )}
        </section>

        {/* Installation Guide */}
        <section className="grid grid-cols-2 gap-5 max-md:grid-cols-1" aria-label="Panduan Instalasi">
          <div className="rounded-[16px] border border-divider bg-quinary p-5">
            <div className="flex items-center gap-2 text-primary">
              <Package size={17} className="text-key" />
              <h3 className="type-title-3-emphasized">Cara Install di Windows</h3>
            </div>
            <ol className="mt-3 list-decimal space-y-1.5 ps-5 type-callout text-secondary">
              <li>
                Unduh <strong className="text-primary">Installer (.exe)</strong> atau versi{' '}
                <strong className="text-primary">Portable (.exe)</strong>.
              </li>
              <li>
                Jika muncul peringatan Windows SmartScreen, klik <strong className="text-primary">More info</strong> lalu{' '}
                <strong className="text-primary">Run anyway</strong>.
              </li>
              <li>Buka Wavly — langsung siap putar musik tanpa konfigurasi apa pun.</li>
            </ol>
          </div>

          <div className="rounded-[16px] border border-divider bg-quinary p-5">
            <div className="flex items-center gap-2 text-primary">
              <ShieldCheck size={17} className="text-key" />
              <h3 className="type-title-3-emphasized">Cara Install di Android</h3>
            </div>
            <ol className="mt-3 list-decimal space-y-1.5 ps-5 type-callout text-secondary">
              <li>
                Unduh file <strong className="text-primary">.apk</strong> lalu ketuk dari notifikasi browser atau File Manager.
              </li>
              <li>
                Jika diminta izin keamanan, aktifkan <strong className="text-primary">Install unknown apps</strong> untuk
                browser yang dipakai.
              </li>
              <li>
                Ketuk <strong className="text-primary">Install</strong> dan buka aplikasi Wavly.
              </li>
            </ol>
          </div>
        </section>
      </div>
    </div>
  );
}
