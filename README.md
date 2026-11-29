<div align="center">

# ⚡ POS System Pro Max `v2.3.0`

**Sistem Point of Sale (POS), Inventaris FEFO, Akuntansi Laba Rugi & AI Asisten Bisnis Berperforma Tinggi**  
*Native Rust (Axum + SQLx) • React 19 (Meta Astryx Design System) • Android APK + Bluetooth ESC/POS Printer*

[![Release](https://img.shields.io/badge/Release-v2.3.0-111827?style=for-the-badge&logo=github&logoColor=white)](https://github.com/Dzakiudin/Web-Based-POS-System/releases/latest)
[![Rust](https://img.shields.io/badge/Backend-Rust_%2B_Axum_0.7-EA580C?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![React](https://img.shields.io/badge/Frontend-React_19_%2B_TS_5-2563EB?style=for-the-badge&logo=react&logoColor=white)](https://react.dev/)
[![PostgreSQL](https://img.shields.io/badge/Database-PostgreSQL-336791?style=for-the-badge&logo=postgresql&logoColor=white)](https://www.postgresql.org/)
[![Android](https://img.shields.io/badge/Mobile-Android_Capacitor_8-16A34A?style=for-the-badge&logo=android&logoColor=white)](https://capacitorjs.com/)
[![Security](https://img.shields.io/badge/Security-Hardened_%26_Audited-059669?style=for-the-badge&logo=shield&logoColor=white)](#-keamanan--reliabilitas-enterprise)

<p align="center">
  <a href="#-galeri-tampilan-aplikasi">Galeri Screenshot</a> •
  <a href="#-fitur-unggulan-v230">Fitur Unggulan</a> •
  <a href="#-keamanan--reliabilitas-enterprise">Keamanan & Audit</a> •
  <a href="#-arsitektur-sistem">Arsitektur</a> •
  <a href="#-instalasi--menjalankan">Instalasi</a> •
  <a href="#-android-apk--printer-thermal-bluetooth">Android & Printer</a> •
  <a href="#-kredensial-default">Akun Demo</a>
</p>

</div>

---

## 🖼️ Galeri Tampilan Aplikasi

### 💻 Tampilan Desktop (`1440×900`)

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/desktop-dashboard.png" alt="Dashboard Bisnis Desktop" width="100%" />
      <br />
      <strong>Dashboard Bisnis & KPI Real-Time</strong><br />
      <sub>Ringkasan omzet harian, transaksi aktif, stok rendah, dan penjualan terbaru</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/desktop-pos.png" alt="Kasir POS Desktop" width="100%" />
      <br />
      <strong>Kasir POS Cepat & Smart Cart</strong><br />
      <sub>Katalog visual, barcode scanner, diskon grosir otomatis, & rekomendasi cross-sell</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/desktop-ai.png" alt="AI Asisten Owner Desktop" width="100%" />
      <br />
      <strong>AI Asisten Bisnis Owner</strong><br />
      <sub>Analisis omzet, stok kritis, kasbon & bundling dalam Bahasa Indonesia (Offline + LLM)</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/desktop-reports.png" alt="Laporan Penjualan & Laba Rugi Desktop" width="100%" />
      <br />
      <strong>Laporan Keuangan, Grafik & Laba Rugi (P&amp;L)</strong><br />
      <sub>Tren pendapatan, snapshot HPP historis, OpEx, jam ramai & export PDF</sub>
    </td>
  </tr>
</table>

### 📱 Tampilan Mobile & Android APK (`390×844`)

<table>
  <tr>
    <td width="25%" align="center">
      <img src="docs/screenshots/mobile-dashboard.png" alt="Dashboard Mobile" width="100%" />
      <br />
      <strong>Dashboard Mobile</strong><br />
      <sub>Edge-to-edge + Bottom Nav</sub>
    </td>
    <td width="25%" align="center">
      <img src="docs/screenshots/mobile-pos.png" alt="Kasir POS Mobile" width="100%" />
      <br />
      <strong>Kasir Mobile</strong><br />
      <sub>Ramah sentuhan satu tangan</sub>
    </td>
    <td width="25%" align="center">
      <img src="docs/screenshots/mobile-ai.png" alt="AI Asisten Mobile" width="100%" />
      <br />
      <strong>AI Asisten Owner</strong><br />
      <sub>Tanya performa toko kapan saja</sub>
    </td>
    <td width="25%" align="center">
      <img src="docs/screenshots/mobile-inventory.png" alt="Manajemen Stok & FEFO Mobile" width="100%" />
      <br />
      <strong>Stok &amp; Batch FEFO</strong><br />
      <sub>Pantau stok &amp; kedaluwarsa 30 hari</sub>
    </td>
  </tr>
</table>

---

## ✨ Fitur Unggulan (`v2.3.0`)

### 🤖 1. AI Asisten Owner & Market Basket Analytics *(Baru di v2.3.0)*
- **Chat Bisnis Bahasa Indonesia:** Tanya langsung omzet hari ini, laba bersih, produk terlaris, stok menipis, atau status piutang — didukung **Local Smart Engine 100% offline/gratis** serta integrasi opsional **Google Gemini, OpenAI/Groq/DeepSeek, dan Ollama lokal**.
- **Cross-Sell & Bundling Otomatis (Market Basket Analysis):** Saran *upsell* otomatis di halaman Kasir saat produk masuk keranjang, deteksi produk *slow-moving*, serta prediksi hari habis stok.
- **Deteksi Anomali Kasir & Alert Telegram/WhatsApp:** Laporan tutup shift otomatis ke Telegram Owner beserta peringatan dini jika terjadi selisih laci kas atau frekuensi void/refund mencurigakan.

### 🛒 2. Kasir POS Ultra-Cepat & Harga Grosir
- **Checkout Multi-Metode:** Mendukung **Tunai (Cash)**, **QRIS**, **Kartu Debit/Kredit**, **Transfer Bank / E-Wallet**, dan **Kasbon (Piutang Pelanggan)** dengan batas kredit otomatis.
- **Mesin Diskon & Grosir Lengkap:** Mendukung harga paket/kardus (`BUNDLE_PRICE`), harga grosir per pcs (`UNIT_PRICE`), beli X gratis Y (`BUY_X_GET_Y`), promo kategori, diskon berbasis tier member, dan kupon voucher kode unik.
- **Anti-Double Charge (`Idempotency-Key`):** Aman dari duplikasi transaksi maupun pemotongan stok ganda saat jaringan seluler/ngrok tidak stabil.
- **Barcode Deep Lookup (10 Sumber + Scrapling):** Cari info nama, merek, kategori, dan foto produk otomatis dari barcode makanan/minuman dengan cache PostgreSQL lokal.
- **Hold/Resume Order & Shortcut Keyboard:** `F1` cari produk, `F2` bayar, `F4` tahan transaksi, ditambah efek audio feedback tactile.

### 📦 3. Supplier, Purchase Order (PO) & Batch Kedaluwarsa (FEFO) *(Baru di v2.3.0)*
- **Manajemen Supplier & PO:** Buat Purchase Order, terima barang (*Receive PO*) yang otomatis menambah stok, menghitung **HPP rata-rata tertimbang (*Weighted Average Cost*)**, dan mencatat batch kedaluwarsa.
- **Pelacakan Batch FEFO (*First Expired, First Out*):** Pemotongan stok otomatis dari batch paling cepat kedaluwarsa saat checkout, dilengkapi peringatan 30 hari & badge notifikasi header.

### 📒 4. Kasbon / Piutang Pelanggan & Laporan Laba Rugi (P&L) *(Baru di v2.3.0)*
- **Buku Piutang & Cicilan:** Checkout metode Kasbon dengan validasi *credit limit* berbasis row-lock database, pencatatan cicilan otomatis masuk ke laci kas shift aktif, serta tombol **Tagih via WhatsApp**.
- **Pengeluaran Operasional (OpEx) & P&L Akurat:** Catat biaya listrik, gaji, sewa, perlengkapan, dll., dan pantau **Laba Bersih** real-time menggunakan **snapshot HPP historis** pada setiap transaksi agar laporan masa lalu tidak bergeser saat harga kulakan berubah.

### 🖨️ 5. Printer Thermal Bluetooth ESC/POS Native Android *(Baru di v2.3.0)*
- **Cetak Struk Langsung Tanpa Dialog Browser:** Plugin native Java (`BluetoothPrinterPlugin`) untuk printer thermal Bluetooth **58mm & 80mm** langsung dari aplikasi Android APK, dengan fallback cetak thermal standar di browser desktop.

### 💵 6. Shift Kasir, CRM Loyalitas & Audit Trail
- **Shift Kasir & Rekonsiliasi Laci:** Saldo awal, kas masuk/keluar operasional, estimasi kas live, selisih fisik, dan ringkasan laporan shift.
- **CRM Member & Poin:** Tier otomatis (*Bronze*, *Silver*, *Gold*, *Platinum*), poin loyalitas, riwayat pembelian, dan proteksi soft-delete pelanggan.
- **Void & Refund Transaksional:** Pengembalian otomatis stok produk, stok varian, batch FEFO, poin loyalitas, serta pembatalan kasbon terkait secara atomik dalam satu transaksi database.

---

## 🛡️ Keamanan & Reliabilitas Enterprise

POS System Pro Max `v2.3.0` telah melewati **Audit 10-Fase menyeluruh** (Keamanan, Database, Performa, Reliabilitas, DevOps & Pengujian):

| Lapisan Proteksi | Implementasi Terverifikasi |
| :--- | :--- |
| **Autentikasi & RBAC** | JWT HS256 dengan **verifikasi status aktif (`isActive`) & role/permission live ke DB** setiap request; proteksi *privilege escalation* akun `OWNER`/`ADMIN`; scoping transaksi per kasir (`transaction.view_own`) |
| **Perlindungan Secret** | Zero hardcoded credentials di repository; `aiApiKey` & `telegramBotToken` di-mask (`••••••••xxxx`) dan **tidak pernah disimpan di `localStorage`**; `SafeImage` bebas kebocoran header `Authorization` ke host eksternal |
| **Network & Input Hardening** | CORS allowlist ketat (`ALLOWED_ORIGINS` + localhost/Capacitor/LAN); header `Content-Security-Policy`, `Permissions-Policy`, `X-Frame-Options: DENY`, `nosniff`; proteksi SSRF pada custom AI Base URL; verifikasi **magic bytes** upload gambar (PNG/JPEG/WebP) |
| **Integritas Finansial DB** | Transaksi ACID PostgreSQL, `FOR UPDATE` row locking untuk limit kasbon & batch FEFO, FK `ON DELETE RESTRICT` untuk mencegah penghapusan ledger piutang, snapshot `costPrice` di `sale_details`, `Idempotency-Key` pada `POST /api/sales` |
| **Performa & Kualitas** | `bcrypt` via `tokio::task::spawn_blocking`, bounded rate-limiter anti-OOM, shared `reqwest::Client`, async static I/O, CSS ter-minifikasi (`54.49 kB` gzip), **0 npm production vulnerabilities**, **0 Rust compiler warnings**, CI Quality Gate GitHub Actions |

---

## 🧰 Arsitektur Sistem

```mermaid
flowchart TD
    Web["Web Browser (Desktop / Mobile)"] -->|"HTTPS / HTTP + JWT Bearer"| Axum["Rust Axum Server (:5000)"]
    APK["Android Capacitor 8 APK"] -->|"HTTPS / LAN"| Axum
    APK -->|"Native Bridge"| BT["BluetoothPrinterPlugin (ESC/POS 58/80mm)"]
    APK -->|"Native Bridge"| OTA["AppInstallerPlugin (OTA Update)"]

    Axum -->|"RustEmbed SPA + Gzip/Brotli"| SPA["React 19 + Meta Astryx UI"]
    Axum -->|"Live Auth + RBAC + Security Headers"| Handlers["17 Domain API Modules"]
    Handlers -->|"SQLx Pool (ACID + Indexes)"| PG[("PostgreSQL (pos_db)")]
    Handlers -->|"Subprocess + Cache"| PY["Python Scrapling Barcode Lookup"]
    Handlers -->|"Shared reqwest TLS Pool"| EXT["Gemini / OpenAI / Ollama / Telegram"]
```

| Lapisan | Teknologi |
| :--- | :--- |
| **Backend & Embedded Host** | Rust (Edition 2021), **Axum 0.7**, **Tokio 1**, **SQLx 0.8**, **Tower-HTTP**, **RustEmbed 8**, `rust_decimal` |
| **Frontend Web / SPA** | **React 19**, **TypeScript 5.9**, **Vite 7**, **Tailwind CSS 3**, **@astryxdesign/core**, Recharts, jsPDF, html5-qrcode |
| **Android Native** | **Capacitor 8**, Custom Java Plugins (`BluetoothPrinterPlugin`, `AppInstallerPlugin`) |
| **Database** | **PostgreSQL 16 / 17 / 18** dengan auto-migration idempotent & indeks performa |
| **CI / Quality Gate** | GitHub Actions ([ci.yml](.github/workflows/ci.yml) + [build-apk.yml](.github/workflows/build-apk.yml)) |

---

## ⚙️ Instalasi & Menjalankan

### Prasyarat
- **PostgreSQL 16+** aktif (port default `5432` atau `5433`)
- **Rust Toolchain** (`rustc` & `cargo` via [rustup.rs](https://rustup.rs/))
- **Node.js 20+** & `npm`

### 1. Clone & Konfigurasi Environment
```bash
git clone https://github.com/Dzakiudin/Web-Based-POS-System.git
cd Web-Based-POS-System
cp .env.example .env
```
Sesuaikan nilai di file `.env` lokal Anda:
```env
DATABASE_URL=postgresql://postgres:password_anda@127.0.0.1:5433/pos_db
JWT_SECRET=ganti_dengan_secret_acak_panjang_minimal_32_karakter
PORT=5000
ALLOWED_ORIGINS=http://localhost:5000,https://domain-anda.com
```

### 2. Siapkan Database & Seed Data Demo 100 Hari *(Opsional)*
```sql
CREATE DATABASE pos_db;
```
```bash
psql "$DATABASE_URL" -f seed_100days.sql
```
*(Menyediakan data demo realistis: ~2.700+ transaksi, 100+ sesi shift, katalog produk, kategori, dan member loyalitas).*

### 3. Build Frontend & Jalankan Server Rust
```bash
# Build SPA produksi
cd client
npm ci
npm run build
cd ..

# Build & jalankan binary native Rust (embed client/dist otomatis)
cd server-rust
cargo test
cargo run --release
```
Akses aplikasi di browser: **`http://localhost:5000`**

> **Pengguna Windows (Siap Pakai):** Unduh `pos-system-windows-x64.exe` dari halaman [GitHub Releases](https://github.com/Dzakiudin/Web-Based-POS-System/releases/latest), letakkan bersama `.env`, lalu jalankan lewat `run.bat`. Untuk backup harian otomatis dengan retensi 30 hari, jalankan `backup-db.bat`.

---

## 📱 Android APK & Printer Thermal Bluetooth

1. Unduh file APK rilis terbaru (`toko-aznun-v2.3.0.apk`) dari [GitHub Releases](https://github.com/Dzakiudin/Web-Based-POS-System/releases/latest) dan instal di perangkat Android.
2. Aplikasi mendukung **OTA In-App Update** otomatis saat versi baru dirilis.
3. **Setup Printer Thermal Bluetooth (58mm / 80mm):**
   - Pasangkan (*pair*) printer thermal Bluetooth melalui pengaturan Bluetooth HP Android Anda.
   - Buka menu **Pengaturan -> Printer Thermal Bluetooth**, tekan **Pindai Printer Paired**, pilih printer Anda, lalu tekan **Tes Cetak Struk**.

---

## 🔑 Kredensial Default

| Peran | Username | Password Default | Cakupan Hak Akses |
| :--- | :---: | :---: | :--- |
| **Owner / Administrator** | `admin` | `admin123` | Akses penuh seluruh modul, AI Asisten, Laporan P&L, Karyawan, Pengaturan & Audit Log |
| **Kasir (Cashier)** | `user1` | `123456` | POS Kasir, Shift Kas, Cetak Struk, Lihat Transaksi Sendiri |

> **Catatan Produksi:** Segera ganti password default setelah login pertama kali melalui menu **Karyawan**.

---

## 🗺️ Struktur Direktori

```text
Web-Based-POS-System/
├── .github/workflows/          # CI Quality/Security Gate (ci.yml) & Signed Android APK (build-apk.yml)
├── client/                     # Frontend React 19 + TypeScript + Meta Astryx + Capacitor 8 Android
│   ├── android/                # Native Android project + BluetoothPrinterPlugin & AppInstallerPlugin
│   ├── src/
│   │   ├── components/         # Layout, Sidebar, PageHeader, SafeImage (LRU), Modal, Toast
│   │   ├── pages/              # 19 halaman: Dashboard, Kasir, AI Asisten, PO, Kasbon, OpEx/P&L, FEFO, dll.
│   │   └── lib/                # Axios, StoreSettings, Thermal ESC/POS & Bluetooth Printer bridge
│   └── vite.config.ts
├── server-rust/                # Backend Rust (Axum 0.7 + SQLx 0.8 + RustEmbed)
│   ├── src/
│   │   ├── handlers/           # 17 modul domain (sale, ai, supplier, debt, expense, stock, settings, user, dll.)
│   │   ├── middleware/         # Live JWT + DB isActive verification & RBAC guard
│   │   ├── models/             # Strongly-typed DTOs & rust_decimal models
│   │   ├── error.rs            # Sanitasi error HTTP & pemetaan SQLSTATE PostgreSQL
│   │   └── main.rs             # Axum router, auto-DDL/indexes, CORS allowlist, CSP & /api/health readiness
│   └── Cargo.toml
├── docs/screenshots/           # Screenshot Desktop & Mobile resmi untuk dokumentasi
├── backup-db.bat               # Script backup PostgreSQL aman (.env + PowerShell + retensi 30 hari)
├── run.bat                     # Launcher produksi Windows + optional ngrok tunnel
├── seed_100days.sql            # Dataset demo realistis 100 hari
└── README.md
```

---

<div align="center">

**POS System Pro Max `v2.3.0`**  
*Secure by Design • Native Speed • Built for Real Retail Operations*

</div>
