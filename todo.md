# Roadmap VOAD

**Prioritas menuju stabil** — [lihat kriteria P0 dan P1](docs/stable.md). Tuntaskan keamanan kredensial, konsistensi transaksi, upgrade dan verifikasi distribusi sebelum memperluas fitur.

Lihat [panduan kontribusi](CONTRIBUTING.md) dan [hasil pengujian v1.4.56](docs/voad_1_4_56.md). Kaitkan perubahan dengan issue dan cantumkan bukti pengujian.

## P0 menuju stabil

[Rilis stabil v1.4.57](docs/v1.4.57.md) menggantikan [prarilis](docs/v1.4.57-rc.1.md). Pemeriksaan eksternal berikut tetap terbuka.

[Bukti dan langkah verifikasi](docs/p0.md) · [Board VOAD](https://bloksbgt.atlassian.net/jira/software/projects/VOAD/boards/2)

- [x] VOAD-4. Save Pwd nonaktif untuk profil baru. Uji Test, Connect, buka ulang, pencabutan, Auto Connect, ekspor, log dan workspace.
- [x] VOAD-5. Uji Windows Credential Manager, Linux Secret Service, migrasi dari v1.4.56, pembatalan impor, keyring terkunci dan pemulihan.
- [x] VOAD-6. [Oracle XE 21c](docs/security/p0-xe-15bd048.txt) lulus 8/8, termasuk putus jaringan pada fetch, DML, COMMIT dan ROLLBACK, sesi pengamat, Stop dan Esc saat row lock.
- [x] VOAD-7. Atasi crash startup Windows GNU pada kandidat. [Windows Server 2022](docs/security/p0-packages-15bd048.txt) lulus instalasi baru, upgrade dari installer v1.4.56 dengan profil sintetis, shortcut, uninstall, pemulihan profil dan worksheet, EXE, ZIP serta portable nonadmin.
- [x] VOAD-8. Tarball kandidat lulus uji HR, doctor, launcher desktop, ikon dan izin 0700/0600 pada Ubuntu 24.04 glibc 2.39.
- [x] VOAD-9. Evaluasi Authenticode kedua EXE di Windows. Timestamp DigiCert ada, sertifikat self-signed tidak mendapatkan kepercayaan penerbit.
- [x] VOAD-10. [Kandidat 15bd048](docs/security/p0-15bd048.txt) lulus verifikasi hash, isi ZIP dan pemindaian ganda atas enam berkas dengan nol deteksi.
- [x] VOAD-10. Pindai ulang [rilis publik v1.4.56](docs/security/v1.4.56-dual.txt) dengan ClamAV dan Microsoft Defender. Enam hash cocok, nol deteksi pada masing-masing pemindai.
- [x] VOAD-11. Cek pengaturan API, dokumentasikan jalur sementara di [SECURITY.md](SECURITY.md).
- [x] VOAD-12. Audit workflow PR, aturan cabang, enam PR Dependabot, 376 entri Cargo, lisensi bersarang dan riwayat aset. Tambahkan atribusi yang tidak disertakan 16 paket.
- [x] VOAD-13. Tautkan hasil CI Linux, Windows, Oracle dan distribusi untuk kandidat uji di [laporan P0](docs/p0.md). Keputusan awal untuk kandidat 15bd048 tercatat terpisah dari persetujuan rilis v1.4.57.

### Memerlukan admin atau pengujian eksternal

- [ ] VOAD-7. Di Windows klien bersih, unduh installer dan portable lewat browser. Catat SmartScreen, penerbit dan permintaan elevasi UAC tanpa melewati proteksi.
- [ ] VOAD-9. Sediakan penandatanganan produksi dengan rantai tepercaya melalui kanal aman. Verifikasi Authenticode Valid dan timestamp pada kedua EXE final.
- [x] VOAD-11. API GitHub mengonfirmasi pelaporan kerentanan privat aktif.
- [ ] VOAD-11. Akun eksternal menguji tombol dan laporan privat sintetis sampai diterima dan ditutup.
- [ ] VOAD-12. Admin memeriksa izin Actions dan perlindungan main serta tag. Konfirmasi hak distribusi materi historis sebelum promosi ulang.

### Verifikasi rilis

- [ ] VOAD-10 dan VOAD-13. Ulangi CI, XE, instalasi dan pemindaian pada versi final sesudah penandatanganan. Cocokkan hash dan bukti baru. Simpan bukti sesuai versi dan tag.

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
- [ ] Bandingkan keluaran formatter dengan korpus SQL dan PL/SQL berlisensi terbuka. Ukur input hingga frame di Windows dan periksa SmartScreen pada paket akhir.
