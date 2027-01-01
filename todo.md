# Roadmap VOAD

**Prioritas menuju stabil** — [lihat kriteria P0 dan P1](docs/stable.md). Tuntaskan keamanan kredensial, konsistensi transaksi, upgrade dan verifikasi distribusi sebelum memperluas fitur.

Lihat [panduan kontribusi](CONTRIBUTING.md) dan [hasil pengujian v1.4.56](docs/voad_1_4_56.md). Kaitkan perubahan dengan issue dan cantumkan bukti pengujian.

## P0 menuju stabil

[Bukti dan langkah verifikasi](docs/p0.md) · [Board VOAD](https://bloksbgt.atlassian.net/jira/software/projects/VOAD/boards/2)

- [x] VOAD-4. Save Pwd nonaktif untuk profil baru. Uji Test, Connect, buka ulang, pencabutan, Auto Connect, ekspor, log dan workspace.
- [x] VOAD-5. Implementasi penyimpanan OS dan migrasi dengan persetujuan ulang. Uji keyring Linux, kegagalan baca dan pembatalan impor.
- [x] VOAD-5. Tes penyimpanan OS dan regresi pada [Windows](https://github.com/rafaelvitoadrian/voad/actions/runs/53174909571) serta [Linux](https://github.com/rafaelvitoadrian/voad/actions/runs/53174755583) lulus pada a159665.
- [x] VOAD-6. Uji lokal isolasi status, fetch terputus dan Esc. Siapkan skrip regresi XE yang membatasi host.
- [x] VOAD-7 dan VOAD-8. Tambahkan skrip pemeriksaan portable serta tarball. Uji tarball pengembangan Linux pada Debian 13.
- [x] VOAD-9 dan VOAD-10. Tambahkan pemeriksaan penerbit, timestamp, Defender dan kesamaan isi ZIP. Uji kegagalan dengan pemindai simulasi.
- [x] VOAD-12. Audit izin workflow dalam repo, inventaris deklarasi lisensi dan sertakan notices di skrip paket.
- [x] VOAD-13. Catat keputusan sementara **tunda stabil**.

### Bukti eksternal yang belum lengkap

- [ ] VOAD-5. Upgrade nyata dari v1.4.56 dan pemulihan saat vault dikunci.
- [ ] VOAD-6. Oracle sekali pakai dengan observer, putus jaringan saat fetch, DML, COMMIT dan ROLLBACK, Stop dan Esc saat row lock.
- [ ] VOAD-7. Windows bersih, installer, portable, ZIP, upgrade, backup, uninstall, shortcut, SmartScreen dan nonadmin.
- [ ] VOAD-8. Tarball final pada desktop bersih glibc 2.39 dan izin bawaan.
- [ ] VOAD-9. Penerbit tepercaya, timestamp dan rantai kedua EXE di Windows.
- [ ] VOAD-10. Laporan ClamAV dan Defender terbaru pada paket final yang sama.
- [ ] VOAD-11. Aktivasi pelaporan privat oleh admin, tombol dan laporan uji akun eksternal. API integrasi ditolak 403.
- [ ] VOAD-12. Pengaturan Actions, proteksi main, lisensi bersarang dan asal materi historis.
- [ ] VOAD-13. Tinjau satu kandidat beserta CI Windows, Linux dan semua bukti di atas sebelum keputusan akhir.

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
