# Wavly Logo Kit

Paket aset logo lengkap dan siap produksi untuk **Wavly** (Web, PWA, iOS, Android, dan Social Media).

> Buka [`brand-sheet.html`](./brand-sheet.html) langsung di browser untuk melihat seluruh koleksi logo, menguji mode gelap/terang, dan menyalin kode warna.

## Struktur Folder

```text
logo-kit/
├── brand-sheet.html        # Preview interaktif seluruh aset & panduan warna
├── BRAND_GUIDELINES.md     # Pedoman penggunaan brand, clear space, do/don't
├── tokens.css              # Variabel CSS siap pakai di aplikasi web
├── tokens.json             # Design tokens JSON (Web / Tailwind / Mobile)
│
├── svg/                    # Master vektor skala tak terbatas (SVG)
│   ├── horizontal/         # Lockup horizontal (6 varian warna)
│   ├── stacked/            # Lockup vertikal/tumpuk (4 varian warna)
│   ├── icon/               # Logomark saja (5 varian warna)
│   ├── wordmark/           # Teks vektor "Wavly" saja (3 varian warna)
│   └── app-icon/           # App icon squircle, full-bleed, & Android adaptive
│
├── png/                    # Ekspor raster transparan resolusi tinggi (1024w–2048w)
│   ├── horizontal/
│   ├── stacked/
│   ├── icon/
│   └── wordmark/
│
├── app-icons/              # Ikon aplikasi siap rilis (iOS 1024 opaque, Android adaptive, 512/1024)
├── favicons/               # favicon.svg, favicon.ico (16/32/48), apple-touch-icon, PWA icons, site.webmanifest
└── social/                 # OG image (1200×630), GitHub banner (1280×640), X header (1500×500), Avatar (1000×1000)
```

## Cara Pakai Cepat (HTML / Web App)

Salin isi folder `favicons/` ke folder `public/favicons/` di proyek web-mu, lalu tambahkan di `<head>`:

```html
<link rel="icon" href="/favicons/favicon.ico" sizes="48x48" />
<link rel="icon" href="/favicons/favicon.svg" type="image/svg+xml" />
<link rel="apple-touch-icon" href="/favicons/apple-touch-icon.png" />
<link rel="manifest" href="/favicons/site.webmanifest" />
<meta name="theme-color" content="#0A0A0E" />
<meta property="og:image" content="/social/og-image-1200x630.png" />
```
