# Wavly — Brand & Logo Guidelines

Dokumen ini menjadi panduan penggunaan identitas visual **Wavly** agar konsisten di seluruh platform (Web, iOS, Android, Desktop, dan media sosial).

---

## 1. Filosofi & Anatomi Logo
Logo **Wavly** memadukan dua bentuk inti dalam satu pita geometris yang mengalir:
* **Huruf "W" / Gelombang Suara (*Soundwave*):** Melambangkan aliran audio yang mulus dan dinamis.
* **Not Balok Seperdelapan (`♪`):** Menyambung mulus di sisi kanan gelombang sebagai identitas musik.
* **Lipatan 3D Halus (*Fold Shading*):** Memberikan dimensi modern tanpa terlihat berat, sekaligus tetap terbaca saat disederhanakan ke versi 1 warna (*monochrome*).

---

## 2. Variasi Lockup & Kapan Menggunakannya

| Varian | Folder | Penggunaan Utama |
| :--- | :--- | :--- |
| **Horizontal Lockup** | `svg/horizontal/`, `png/horizontal/` | Header web, navbar, dokumentasi, presentasi, video outro |
| **Stacked Lockup** | `svg/stacked/`, `png/stacked/` | Splash screen, halaman login, poster, *merchandise*, kartu vertikal |
| **Logomark (Icon Only)** | `svg/icon/`, `png/icon/` | Sidebar collapsed, avatar, watermark, indikator loading, ruang sempit |
| **Wordmark Only** | `svg/wordmark/`, `png/wordmark/` | Ketika simbol sudah tampil terpisah (misal di samping app icon) |
| **App Icon Tiles** | `svg/app-icon/`, `app-icons/` | Ikon aplikasi iOS, Android Adaptive Icon, macOS/Windows dock, PWA |

---

## 3. Sistem Warna (Color Palette)

### Warna Utama
| Nama | Hex | Penggunaan |
| :--- | :--- | :--- |
| **Obsidian** | `#0A0A0E` | Background utama dark mode |
| **Pure Black** | `#000000` | OLED pure black / hero background |
| **Pure White** | `#FFFFFF` | Logo utama & teks primer pada dark mode |
| **Charcoal** | `#0E0E12` | Logo utama & teks primer pada light mode |
| **Silver** | `#D2D2D8` | Highlight lipatan ribbon & teks sekunder halus |
| **Pearl** | `#F4F4F7` | Permukaan light mode & kartu bersih |

### Warna Aksen (*Sonic Accents*)
| Nama | Hex | Penggunaan |
| :--- | :--- | :--- |
| **Pulse Rose** | `#FA2D55` | Aksen utama, tombol *Play*, *active nav*, indikator live |
| **Electric Violet** | `#7C3AED` | Pasangan gradien untuk *brand accent*, *mesh backdrop*, banner |
| **Brand Gradient** | `#FF4D7D → #FA2D55 → #8B5CF6` | Hero icon, promo card, varian app icon berwarna |

---

## 4. Clear Space & Ukuran Minimum

* **Clear Space (Ruang Kosong):** Sisakan ruang kosong minimal sebesar **1× tinggi huruf `a`** di sekeliling logo pada keempat sisi. Jangan meletakkan teks, border, atau elemen lain masuk ke area ini.
* **Ukuran Minimum:**
  * **Horizontal Lockup:** minimal lebar `96px` (digital) / `25mm` (cetak)
  * **Stacked Lockup:** minimal lebar `72px`
  * **Icon Mark:** minimal lebar `24px` (untuk `16px` gunakan `favicons/favicon.svg` atau `favicon-16x16.png` yang sudah dioptimalkan)

---

## 5. Tipografi Pendamping
* **Wordmark:** Menggunakan kurva vektor kustom (sudah di-*outline* di semua file SVG, tidak bergantung pada font sistem).
* **UI & Display Font yang Direkomendasikan:**
  * **Display / Heading:** `Plus Jakarta Sans` atau `DM Sans` (SemiBold 600 – Bold 700, tracking `-0.02em`)
  * **Body / Player UI:** `DM Sans` atau `Inter` (Regular 400 – Medium 500)

---

## 6. Do's & Don'ts

**Lakukan (Do):**
* Gunakan `*-dark.svg` di atas background gelap (`#000000` – `#1E1E26`) dan `*-light.svg` di atas background terang (`#FFFFFF` – `#EAEAF0`).
* Gunakan `*-mono-white` atau `*-mono-black` untuk kebutuhan cetak 1 warna, stiker cutting, atau overlay foto ramai.
* Gunakan `ios-app-icon-*-1024.png` (tanpa transparansi) untuk submit App Store, dan `android-adaptive-*` untuk Android Launcher.

**Hindari (Don't):**
* Jangan meregangkan (*stretch*) atau mengubah rasio aspek logo.
* Jangan mengubah jarak atau posisi relatif antara logomark dan wordmark pada lockup resmi.
* Jangan menaruh logo putih di atas latar terang atau logo hitam di atas latar gelap.
* Jangan menambahkan *drop shadow* tebal, *stroke/outline* acak, atau memutar logo secara miring.
