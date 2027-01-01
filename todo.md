# Roadmap VOAD

**Prioritas menuju stabil** — [lihat kriteria P0 dan P1](docs/stable.md). Tuntaskan keamanan kredensial, konsistensi transaksi, upgrade dan verifikasi distribusi sebelum memperluas fitur.

Lihat [panduan kontribusi](CONTRIBUTING.md) dan [hasil pengujian v1.4.56](docs/voad_1_4_56.md). Kaitkan perubahan dengan issue dan cantumkan bukti pengujian.

## Kontribusi pertama

- [ ] Tambahkan contoh SQL orisinal untuk ekspresi CASE bertingkat di `tests/fixtures/formatter.sql` dan jalankan `cargo test corpus_tests`.
- [ ] Dokumentasikan penggunaan pencarian tab dengan keyboard pada ukuran 680 × 480 menggunakan HR sandbox.
- [ ] Uji navigasi Session Browser di Linux menggunakan data contoh dan laporkan masalah fokus dengan langkah reproduksi.

## Pekerjaan kode yang masih terbuka

- [ ] Query Builder. Teruskan resolusi scope alias untuk CTE rekursif, korelasi bertingkat, nama berpetik dan sumber dinamis. Lengkapi konversi grafis dua arah untuk konstruksi Oracle yang masih dipertahankan sebagai teks.
- [ ] Lengkapi variasi sumber dan opsi PDB, pengelolaan Scheduler dan hak akses lintas skema, tata letak ER dan cakupan pencarian alternatif SQL di luar pola yang diuji.
- [ ] Lanjutkan Editor dan Session Browser, termasuk bind OUT, debugger, alur penghentian, isolasi hasil dan interaksi semua panel saat operasi bersamaan.
- [ ] Lengkapi dialog, aksi dan privilege Schema Browser per tipe. Lanjutkan Import XSD, Scheduler, objek analitik, kedalaman Compare dan opsi Automation.
- [ ] Audit seluruh menu, shortcut, dialog, toolbar, pemulihan workspace dan navigasi. Lengkapi kasus formatter SQL dan PL/SQL dan tangani interaksi di atas 200 ms.

- [ ] Profilkan dua sampel di atas 200 ms pada v1.4.56. Periksa pembukaan Query Builder (219,08 ms) dan Run 680 × 480 (248,17 ms) dengan [rekaman waktu](docs/qa56/timings.tsv) dan pengukuran frame terpisah.

## Verifikasi eksternal

- [ ] Uji kontrol VOAD dan integrasi eksternal pada Windows interaktif, dengan data serta hak akses identik. Periksa klik, keyboard, DPI, fokus, resize, docking dan cetak fisik.
- [ ] Jalankan matriks Oracle RAC lintas instance, snapshot dan clone PDB jarak jauh, kalender khusus lintas zona, skenario putus jaringan, autentikasi dan privilege sesuai edisi.
- [ ] Bandingkan keluaran formatter dengan korpus SQL dan PL/SQL berlisensi terbuka. Ukur input hingga frame di Windows dan uji installer, uninstall, shortcut serta SmartScreen.
