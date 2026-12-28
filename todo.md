# VOAD · progres v1.4.56 dan pekerjaan berikutnya

Audit 13 Desember 2026 atas [main f83d3a7](https://github.com/rafaelvitoadrian/voad/tree/f83d3a75ec3fcf593ac31f820e1c420680cf4eaf). Pembanding utama Toad for Oracle 14.0.75.662 x64. Kotak terbuka memerlukan verifikasi sesuai syarat di bagian akhir. Lihat progres implementasi di bawah sebelum mengambil pekerjaan.

Analisis lanjutan dari [Toad.exe 14.0.75.662](docs/toad_rea_flow.md) pada [main 1d8aba8](https://github.com/rafaelvitoadrian/voad/tree/1d8aba8b4edc8be7b63ef13a5d72c54c28f277af) memetakan jalur kode mesin. Pakai [indeks event](docs/toad_rea_handlers.tsv) untuk mencari handler spesifik. Perilaku runtime di Windows masih perlu diuji.

## Checklist progres

Centang menandai langkah yang sudah diuji dalam [v1.4.19](docs/voad_1_4_19.md) sampai [v1.4.56](docs/voad_1_4_56.md). Lihat juga [laporan v1.4.20](docs/voad_1_4_20.md). Tugas induk tetap terbuka sampai seluruh syarat verifikasinya terpenuhi.

## Prioritas hijau v1.4.56

[Langkah penggunaan, tangkapan layar dan pengujian](docs/voad_1_4_56.md). Centang berlaku untuk pekerjaan spesifik pada baris itu. Pekerjaan pengembangan yang tersisa dipisahkan dari pemeriksaan eksternal.

### Implementasi dan pengujian

- [x] Query Builder. Pilih cabang AND/OR di WHERE, ON dan HAVING. Pertahankan BETWEEN, CASE, subquery dan bagian di luar rentang edit. Uji Apply dan tolak sisipan klausa baru.
- [x] Query Builder. Pilih alias untuk satu kemunculan kolom ambigu. Tambah 54 templat ekspresi dan 4 operator. Uji perubahan hasil dari 14 menjadi 12 baris di desktop.
- [x] Database Browser. Tambah role admin pada PDB dari seed, PATH_PREFIX, beberapa pasangan konversi berkas dan validasi konflik. Uji pembuatan PDB dari seed di XE.
- [x] Space Manager. Satukan zona waktu untuk pratinjau dan job, baca ulang zona dari Scheduler dan izinkan daftar kalender bernama. Uji zona America/New_York di XE.
- [x] Tablespaces. Kenali tempfile pada pemilih berkas Schema Browser. Buat SQL penambahan dan resize, periksa perintah pada XE.
- [x] ER Diagram. Teruskan sorotan judul dan warna garis objek ke pratinjau serta PDF dalam batas halaman.
- [x] Advanced SQL Optimization. Tambah empat arah perubahan predikat numerik NOT IN dan NOT BETWEEN. Tolak kolom berbeda, bind dan NULL pada pola tersebut.
- [x] Editor. Bind DATE, TIMESTAMP dan RAW dengan validasi dan dialog yang bisa digulir. Uji round-trip ketiga tipe di XE.
- [x] Script Runner. Deteksi variabel menurut urutan SET DEFINE, DEFINE dan UNDEFINE beberapa nama.
- [x] Session Browser dan tab bersama. Navigasi dengan panah, Home dan End, tolak nama tab aktif ganda. Uji resize saat refresh.
- [x] Schema Browser. Periksa target beberapa atribut Transform sebelum menerapkan perubahan. Atur argumen posisi program Scheduler sebelum mengaktifkan job.
- [x] Code Analysis. Tambah aturan 9006–9008 dan deteksi lintas baris. Gunakan kembali regex saat analisis berikutnya.
- [x] Health Check. Bandingkan rekomendasi dan indeks hasil per ID. Tambah opsi Automation untuk melewati ekspor setelah pemeriksaan gagal atau kritis.
- [x] Explain Plan dan Spool. Tampilkan perubahan estimasi dan jumlah full scan. Uji representasi bind tanggal, timestamp dan RAW di spool.
- [x] Formatter dan Schema Compare. Tambah penanganan klausa hierarki dan analitik serta pelestarian literal q-quote saat membandingkan struktur.
- [x] Team Coding dan impor. Lihat perubahan Git terakhir per objek. Validasi NUL dan hasilkan SQL CLOB untuk nilai CSV panjang tanpa memotong karakter UTF-8.
- [x] Audit. Baca ulang 1.085 DFM dan periksa hash, hierarki, kelas, nama, action, indeks gambar, shortcut dan event. Ulangi pemetaan khusus 12 form terkait dengan 1.206 kontrol.
- [x] Jalankan 522 tes regresi dan 18 tes integrasi XE. Uji kegagalan balasan tulis, transport tanpa balasan, Stop, Esc saat row lock, cursor dan Long Ops.
- [x] Terbitkan [v1.4.56](https://github.com/rafaelvitoadrian/voad/releases/tag/v1.4.56) dan periksa CI, checksum, tanda tangan, ikon, dependensi serta [distribusi](docs/voad_1_4_56.md#distribusi).

### Pekerjaan kode yang masih terbuka

- [ ] Query Builder. Teruskan resolusi scope alias untuk CTE rekursif, korelasi bertingkat, nama berpetik dan sumber dinamis. Lengkapi konversi grafis dua arah untuk konstruksi Oracle yang masih dipertahankan sebagai teks.
- [ ] Lengkapi variasi sumber dan opsi PDB, pengelolaan Scheduler dan hak akses lintas skema, tata letak ER dan cakupan pencarian alternatif SQL di luar pola yang diuji.
- [ ] Lanjutkan E1–E3, Q1–Q6 dan S1–S4, termasuk bind OUT, debugger, alur penghentian, isolasi hasil dan interaksi semua panel saat operasi bersamaan.
- [ ] Lengkapi dialog, aksi dan privilege SB1 per tipe. Lanjutkan Import XSD, Scheduler, objek analitik, kedalaman Compare dan opsi Automation.
- [ ] Audit seluruh menu, shortcut, dialog, toolbar, pemulihan workspace dan asosiasi form tersisa. Lengkapi kasus formatter QPS 5.439 dan tangani interaksi di atas 200 ms.

- [ ] Profilkan dua sampel di atas 200 ms pada v1.4.56. Periksa pembukaan Query Builder (219,08 ms) dan Run 680 × 480 (248,17 ms) dengan [rekaman waktu](docs/qa56/timings.tsv) dan pengukuran frame terpisah.

### Verifikasi eksternal

- [ ] Bandingkan per kontrol dengan Toad 14 dan Quest pada Windows interaktif, dengan data serta hak akses identik. Periksa klik, keyboard, DPI, fokus, resize, docking dan cetak fisik.
- [ ] Jalankan matriks Oracle RAC lintas instance, snapshot dan clone PDB jarak jauh, kalender khusus lintas zona, skenario putus jaringan, autentikasi dan privilege sesuai edisi.
- [ ] Bandingkan keluaran formatter dengan korpus referensi QPS 5.439. Ukur input hingga frame di Windows dan uji installer, uninstall, shortcut serta SmartScreen.

## Selisih utama dengan Toad

Masih ada 21 ID induk terbuka. Angka ini mencakup fitur yang baru sebagian diterapkan dan fitur yang menunggu pembuktian. Setiap subtes memiliki cakupan tersendiri.

| Urutan | Area | Sisa pekerjaan |
|---|---|---|
| 0 | Audit1–3 | Tuntaskan [sepuluh aksi Database](docs/voad_1_4_50.md) beserta pembandingan runtime Toad dan Quest. |
| 1 | S1–S4 dan L1–L3 | Verifikasi pemisah di Windows, identitas child cursor, RAC lintas instance, tab panjang, fokus, DPI dan navigasi keyboard. |
| 2 | Q1–Q6 | Bandingkan F9, pemilihan Data Grid, Messages, Stop dan status per dokumen di Windows interaktif. Uji kapan operasi foreground mengunci input dan bagaimana jalur independen bekerja di koneksi lain. |
| 3 | SB1 dan Perf1 | Pencocokan form tersisa, contoh berisi data, privilege dan waktu pemuatan detail. Ukur respons visual selama fetch dan resize di Windows. |
| 4 | E1–E3 | Grup hasil simultan, desktop SQL dan PL/SQL, F5, debugger, bind, sesi terpisah dan Query Viewer mandiri. |
| 5 | Audit1–3 | Alur Query Builder, alat Database, enam asosiasi DFM, dialog dan kesetaraan formatter QPS 5.439. |

## Implementasi v1.4.55 · Query Builder

[Pemetaan Toad, cara pakai, bukti XE dan tangkapan layar](docs/voad_1_4_55.md)

- [x] Tambah dan ubah beberapa CTE, daftar kolom dan referensi. Tolak nama ganda serta penghapusan CTE yang masih dipakai. Uji penggantian sumber dan penghapusan CTE bebas.
- [x] Uji CTE rekursif dengan SEARCH DEPTH FIRST, BREADTH FIRST dan CYCLE di XE. Verifikasi hasil biasa dan pengulangan yang berakhir dengan penanda Y.
- [x] Susun beberapa predikat IN dan EXISTS, versi negatif, subquery skalar dan kondisi berkorelasi. Pertahankan prioritas AND dan OR. Bandingkan hasil sebelum dan sesudah impor di XE.
- [x] Edit item SELECT, WHERE, HAVING, ON, GROUP BY dan ORDER BY. Pisahkan argumen fungsi dari batas ekspresi. Uji CASE, BETWEEN, DECODE, NVL dan SUM OVER.
- [x] Verifikasi klik ganda untuk fungsi, seret-lepas kolom, Apply, Cancel, Undo, simpan dan pulihkan desain tanpa menjalankan SQL. Uji hasil 17 → 5 → 17 → 5 baris pada sandbox.
- [x] Jalankan empat skenario Oracle XE untuk Query Builder, meliputi alur error dan percobaan ulang, subquery lintas skema, CTE serta hasil sesudah edit dan Undo.
- [x] Verifikasi [distribusi v1.4.55](docs/voad_1_4_55.md#distribusi), CI Linux, regresi Windows, tanda tangan, checksum dan hasil contoh dua CTE pada paket Linux.
- [ ] Ulangi [pengukuran Run query](docs/voad_1_4_55.md#respons-desktop-linux) pada Windows dan telusuri waktu frame saat berbeban. Satu dari 16 percobaan pada paket Linux v1.4.55 mencapai 250,70 ms.
- [ ] Bandingkan seluruh kontrol dinamis, fungsi dan pintasan dengan Toad 14 pada Windows interaktif. Perluas model visual untuk referensi ambigu dan grup boolean bercabang. Pertahankan SQL sumber untuk pola di luar model.

## Implementasi v1.4.54 · Desain SQL, administrasi dan panel

[Catatan implementasi dan pengujian](docs/voad_1_4_54.md)

- [x] **Query Builder** Susun fungsi bersarang, JOIN dan filter internal. Impor alias implisit, UNIQUE, batas FETCH dan subquery IN atau EXISTS yang didukung. Uji buka ulang desain hasil generasi.
- [x] **Database Browser** Tambah Open Read Only dan Discard State, opsi XML AS CLONE, COPY atau NOCOPY, konversi jalur dan validasi nama DB link. Uji baca saja, hapus status dan kloning XML COPY pada XE dengan SYSDBA.
- [x] **Space Manager** Periksa role aktif dan kuota, tampilkan lima waktu eksekusi tanpa membuat job, uji Grant dan Revoke keenam izin langsung serta penolakan untuk akun tanpa GRANT OPTION.
- [x] **ER Diagram** Simpan gaya panel tabel dan ukuran kertas. Uji ukuran PDF khusus, orientasi, batas margin dan pemulihan desain lama.
- [x] **Advanced SQL Optimization** Tambah empat konversi predikat angka. Uji pembatasan bentuk dan bandingkan sampel hasil pada XE.
- [x] **Editor Q1–Q6** Uji regresi eksekusi, grid, pesan, blocking, pembatalan dan pemilik hasil. Cegah Verify lama mengambil alih hasil F9 dan status dokumen lain.
- [x] **Session Browser S2** Pisahkan rasio Locks utama, detail Locks dan Waits. Uji data kosong, pemblokir, refresh, tab ringkas dan pemulihan preferensi lama.
- [x] **Rilis v1.4.54** Verifikasi [paket dan CI](docs/voad_1_4_54.md#distribusi), 505 tes aplikasi, 315 tes driver, 265 tes Windows, checksum, tanda tangan dan ClamAV.
- [ ] **Verifikasi lanjutan** Uji interaksi berdampingan dengan Toad di Windows, RAC, snapshot, koneksi lintas server, printer dan alat Quest berlisensi. Rincian per alat di bawah.

## Implementasi v1.4.53 · Identitas visual VOAD

[Pratinjau](docs/voad_icons.png) · [Sumber, tangkapan layar dan verifikasi](docs/voad_1_4_53.md)

- [x] Buat 180 model Blender orisinal untuk dua tema. Hapus katalog dan aset Toad dari build. Verifikasi 360 PNG, pemetaan 69 aksi Database, kontras dan pemilihan tema.
- [x] Pasang logo V di login, workspace, jendela, ikon EXE multi-DPI, installer, uninstaller, pintasan dan entri desktop Linux.
- [x] Perbarui delapan tangkapan layar sandbox, termasuk Session Browser 680 × 480. Periksa piksel ikon X11 terhadap PNG aplikasi.
- [x] Verifikasi [rilis v1.4.53](docs/voad_1_4_53.md#distribusi), 259 tes Windows, 10 ukuran ikon di kedua EXE, paket Linux dan Windows, checksum serta tanda tangan.
- [ ] Periksa Explorer, Start Menu, taskbar dan pintasan setelah upgrade di beberapa skala DPI Windows.

## Implementasi v1.4.52 · Lima alat Database

[Laporan penggunaan dan batas uji](docs/voad_1_4_52.md) · [1.206 node DFM dari 12 form](docs/toad_database_52.tsv). Bagian ini memperbarui sisa pekerjaan v1.4.50–51.

- [x] **Query Builder** Susun fungsi, perhitungan, alias dan filter. Simpan dan pulihkan desain. Uji IN, NOT IN, EXISTS dan NOT EXISTS lintas dua skema XE.
- [x] **ER Diagram** Atur nama tampilan, tipe kolom dan sorotan judul. Pindahkan catatan, simpan koordinat dan ubah empat margin. Verifikasi hasil PDF A4 dan ekstraksi teks Jepang, Latin, Kiril dan Yunani.
- [x] **Space Manager** Tampilkan enam izin langsung. Uji Grant dan Revoke CREATE JOB dari login berbeda, penolakan status kedaluwarsa, jadwal BYDAY dan kegagalan kalender sebelum penggantian job di XE.
- [x] **Database Browser** Uji Create PDB dari seed, pembacaan GV$PDBS satu instance dan katalog snapshot, penolakan Open tanpa hak memadai serta SQL Open, Save State, Close dan clone lokal di XE dengan SYSDBA.
- [x] **Advanced SQL Optimization** Temukan kandidat SELECT, urutkan perkiraan biaya, pertahankan CTE, hentikan antrean dan bandingkan sampel. Uji 12 alternatif dan benchmark tiga alternatif di XE.
- [x] **Rilis v1.4.52** [Distribusi terverifikasi](docs/voad_1_4_52.md#distribusi) dengan 498 tes Linux, 255 Windows, 315 driver, 6 XE, checksum, tanda tangan dan ClamAV.
- [x] **Query Builder** Perluas impor ke beberapa subquery, CTE dan ekspresi Oracle melalui [perancang blok](docs/voad_1_4_55.md). Pembandingan Windows tetap terbuka di atas.
- [ ] **ER Diagram** Samakan gaya kanvas dengan hasil cetak, lengkapi font pengganti CJK dan uji ukuran kertas khusus di printer Windows.
- [ ] **Space Manager** Uji kalender gabungan dan zona waktu lintas DST, simulasi serta pembandingan Quest.
- [ ] **Database Browser** Uji snapshot yang berhasil, clone dari snapshot, drop, RAC multi-instance, XML NOCOPY, DB link dan opsi lanjutan wizard. XE melaporkan ORA-12754 untuk Snapshot Carousel.
- [ ] **Advanced SQL Optimization** Perluas transformasi di luar empat predikat angka dan bandingkan hasil dengan Quest berlisensi. Sampel 500 baris belum membuktikan kesetaraan penuh.
- [ ] **Desktop** Periksa ikon VOAD. Bandingkan kontrol, fokus dan shortcut dengan Toad 14 di Windows interaktif. Pengukuran respons dan QPS 5.439 masih terbuka.

## Implementasi v1.4.51 · desktop Query Builder

[Petunjuk dan bukti pengujian](docs/voad_1_4_51.md) melanjutkan prioritas sepuluh alat Database dari v1.4.50.

- [x] **Penempatan panel** Pindahkan Query Browser, Generated Query, Query Results dan Messages ke kiri, kanan, atas atau bawah. Gabungkan panel pada sisi yang sama dan pertahankan pilihan pengguna ketika jendela mengecil.
- [x] **Ukuran dan visibilitas** Geser pemisah, sembunyikan panel, tampilkan ulang atau perbesar satu panel. Uji 625 susunan pada empat ukuran serta seret dengan mouse di egui.
- [x] **Desktop bernama** Simpan, pulihkan, timpa dan hapus preset lokal dengan validasi. Pisahkan pengaturan desktop dari isi desain dan hasil.
- [x] **Eksekusi** Uji hasil, kesalahan kolom dan eksekusi ulang di sandbox dan XE. Pastikan panel yang disembunyikan tampil kembali dan isi Editor tidak berubah.
- [x] **Rilis v1.4.51** [Verifikasi distribusi](docs/voad_1_4_51.md#distribusi) mencakup 491 tes aplikasi Linux, 248 Windows, 315 driver, 2 XE, checksum, tanda tangan, DLL dan pemindaian ClamAV.
- [ ] **Query Builder berikutnya** Lihat v1.4.55 untuk desain ekspresi dan subquery lintas skema. Uji fokus, pintasan dan toolbar secara interaktif berdampingan dengan Toad 14 di Windows.

## Implementasi v1.4.50 · sepuluh alat Database

[Alur penggunaan dan batas pengujian](docs/voad_1_4_50.md) · [1.688 node DFM dari 17 form](docs/toad_database_50.tsv). Daftar ini menggantikan daftar sisa v1.4.49 untuk sepuluh alat tersebut.

### Cakupan yang diuji

- [x] **Tablespaces dan Space Manager** Pilih pemilik riwayat dari sesi terhubung di PDB yang sama. Periksa identitas, izin, jadwal mingguan, sampel awal, isolasi dan penolakan sesi hanya-baca di XE.
- [x] **ER Diagram** Kelola kategori, nama dan keanggotaan, tampilkan tetangga, simpan dan pulihkan model, judul, catatan dan posisi. Uji PDF A4 dua halaman dan mode satu halaman.
- [x] **Query Builder** Izinkan kartu ganda untuk self-join. Edit klausa pada CTE, UNION ALL, fungsi analitik dan EXISTS berkorelasi. Uji Undo, Redo, input tidak valid dan perubahan hasil di XE.
- [x] **Code Analysis** Simpan, panggil, ganti dan hapus preset aturan lokal. Cegah penimpaan tanpa konfirmasi.
- [x] **DB Health Check** Gunakan preset lokal bersama berisi daftar pemeriksaan dan ambang kapasitas. Pertahankan pengaturan khusus koneksi.
- [x] **Database Browser** Tampilkan instance, cluster dan container per koneksi terpilih. Uji ketiga query pada XE.
- [x] **Advanced SQL Optimization** Tempatkan hint pada SELECT utama setelah WITH. Pertahankan hint yang sudah ada dan tolak DML.
- [x] **Explain Plan** Cari child cursor berdasarkan SQL ID, tampilkan statistik dan muat plan child terpilih. Verifikasi di XE.
- [x] **Spool SQL to Screen** Filter label sesi dan batas durasi, salin SQL terpilih. Uji filter sebelum pembagian halaman.
- [x] **Spool SQL to File** Temukan arsip sesuai nama log dan tampilkan pratinjau terbatas. Uji nama yang tidak cocok, ukuran, kunci lokal dan rotasi.
- [x] **Rilis v1.4.50** [Verifikasi distribusi](docs/voad_1_4_50.md#verifikasi-distribusi) mencakup 486 tes aplikasi Linux, 243 Windows, 315 driver, 5 XE, checksum, tanda tangan, DLL dan pemindaian ClamAV.

### Bukti dan fungsi yang masih diperlukan untuk kesetaraan penuh

- [ ] **Space Manager** Lihat v1.4.52 untuk izin dan kalender. Bandingkan login skema langsung, inisialisasi simulasi, batas shrink per versi, cetak grafik dan integrasi Quest.
- [ ] **ER Diagram** Cocokkan format workspace, tampilan kategori, ukuran kertas, pembagian halaman, font CJK dan hasil cetak fisik Windows.
- [ ] **Database Browser dan Health Check** Uji beberapa server fisik, RAC, operasi lengkap PDB termasuk create dan snapshot, serta perbandingan laporan lintas server.
- [ ] **Code Analysis, Optimizer dan Explain Plan** Bandingkan mesin CodeXpert, pencarian alternatif Quest berlisensi, kompatibilitas XML Toad, grafik, semua opsi dan ikon.
- [ ] **Spool dan desktop** Lengkapi tipe bind dan jalur SQL internal. Verifikasi retensi, penguncian jaringan, printer, installer dan seluruh kontrol di Windows berdampingan dengan Toad 14.

## Implementasi v1.4.49 · Space Manager dan sembilan alat Database

[Alur di VOAD dan hasil uji](docs/voad_1_4_49.md) · [Pemetaan 268 kontrol dan komponen](docs/toad_space_manager_49.tsv). Daftar ini memperbarui sisa v1.4.48. Centang hanya berlaku untuk alur yang disebutkan.

- [x] **Space Manager** Buat tabel dan Oracle Scheduler di skema login, edit interval, aktifkan, jalankan job, baca hasil, buat ulang dan hapus. Uji di XE.
- [x] **Reclaim dan shrink** Hitung ujung bebas, pilih beberapa file, tinjau SQL, validasi ulang sebelum DDL, verifikasi ukuran tiap file. Uji SMALLFILE dan BIGFILE permanen serta penolakan jika ukuran berubah atau izin kurang.
- [x] **Forecast** Baca riwayat per file dan tablespace, tampilkan grafik, proyeksi regresi linear, CSV, SVG dan laporan cetak. Uji waktu tidak beraturan, tren naik, turun, datar serta sampel tidak cukup.
- [x] **Oracle Managed Files** Buat dan bersihkan SMALLFILE, BIGFILE, TEMPORARY BIGFILE dan UNDO di XE. Pastikan TEMPFILE dan UNDO tidak ditawarkan untuk shrink.
- [x] **Code Analysis** Tambah grup aturan DML, query dan PL/SQL serta pratinjau cetak hasil terfilter.
- [x] **DB Health Check** Pilih pemeriksaan per kategori dan cetak laporan atau selisih.
- [x] **Database Browser** Tambah ringkasan beberapa koneksi yang dipilih, hasil per koneksi dan cetak. Verifikasi query instance di XE.
- [x] **Advanced SQL Optimization** Bandingkan beberapa alternatif tersimpan, tandai hasil berbeda, kegagalan dan sampel paling cepat. Uji sampel di sandbox.
- [x] **Explain Plan** Muat plan cache dari SQL ID dan nomor child, tolak ID tidak valid, uji di XE. Tambah cetak dengan pilihan teks SQL.
- [x] **ER Diagram** Tambah laporan kamus kolom dan relasi dengan pratinjau cetak beberapa halaman.
- [x] **Query Builder** Petakan SELECT satu skema ke desain visual, termasuk alias dan JOIN. Pertahankan urutan kolom. Tolak bentuk yang tidak dapat dipetakan.
- [x] **Spool SQL to Screen** Cetak halaman dan hapus entri terpilih dengan konfirmasi. Uji bahwa entri lain tetap ada.
- [x] **Spool SQL to File** Kunci log sebelum rotasi dan penulisan. Uji konflik penulisan serta isi file setelah kegagalan.
- [x] **Distribusi dan Linux** [Verifikasi v1.4.49](docs/voad_1_4_49.md#verifikasi-distribusi) mencakup 477 tes Linux, 234 Windows, 315 driver, tiga tes XE, checksum, DLL, tanda tangan dan ClamAV. Biner Linux kembali berjalan langsung pada glibc 2.41.

## Implementasi v1.4.48 · sepuluh alat Database

[Alur, batas dan bukti uji](docs/voad_1_4_48.md) · [Kontrol, event dan ikon dari 10 form](docs/toad_database_48.tsv). Centang berlaku untuk bagian yang disebutkan. Untuk pekerjaan versi sebelumnya yang bertumpang tindih, gunakan daftar ini sebagai acuan.

- [x] **Tablespaces** Buat SMALLFILE TEMPORARY dan BIGFILE PERMANENT, resize, atur NEXT dan MAXSIZE, aktifkan dan matikan Auto Extend, verifikasi katalog di XE.
- [x] **Code Analysis** Tambah lima aturan lokal, pengaturan aturan, analisis dokumen terbuka, penerimaan temuan dan ekspor CSV.
- [x] **DB Health Check** Jalankan 16 pemeriksaan, atur ambang tiga pemeriksaan kapasitas, bedakan hasil tidak diperiksa dari akses ditolak, bandingkan laporan dan ekspor selisih.
- [x] **Database Browser** Baca 22 bagian di XE, tangani akses terbatas, sediakan tujuh grafik dan validasi target serta mode PDB sebelum DDL.
- [x] **Advanced SQL Optimization** Kelola alternatif SQL dan bandingkan durasi, kolom dan sampel hasil dua SELECT dengan konfirmasi.
- [x] **Explain Plan** Tambah Plain English, Graphic, MS Graphic, SVG dan simpan serta buka kembali XML VOAD.
- [x] **ER Diagram** Saring tetangga langsung dan kolom kunci, pertahankan posisi dan ekspor SVG.
- [x] **Query Builder** Buka dan simpan SQL, susun cabang dan uji UNION, UNION ALL, MINUS, INTERSECT, EXISTS dan NOT EXISTS di XE.
- [x] **Spool SQL to Screen** Tambah pencatatan katalog opsional, waktu, baris, substitusi bind skalar dan pengiriman SQL ke Editor tanpa eksekusi.
- [x] **Spool SQL to File** Rotasi log pada batas ukuran dan ekspor SQL terfilter ke berkas baru.
- [x] **Distribusi** [Rilis v1.4.48](docs/voad_1_4_48.md#verifikasi-distribusi) terverifikasi. 473 tes Linux, 315 tes driver, 230 tes Windows dan dua tes berbeda di XE lulus. Checksum, tanda tangan, dependensi DLL dan pemindaian diperiksa.

Sisa pekerjaan versi ini diperbarui pada [v1.4.49](docs/voad_1_4_49.md).

## Implementasi v1.4.47 · prioritas sepuluh menu

Lihat [pemetaan aksi, ikon, prasyarat dan batas pengujian](docs/voad_1_4_47.md). Centang hanya berlaku untuk alur yang disebutkan.

- [x] **Tablespaces** Pratinjau, Apply dan Cancel untuk Add file dan Resize. Baca ulang ukuran datafile di XE. Tampilkan kegagalan per bagian dan sampel Space History serta IO History.
- [x] **Code Analysis** Pisahkan predikat antar-statement, abaikan komentar dan literal, filter temuan, navigasi baris dan salin CSV.
- [x] **DB Health Check** Jalankan delapan pemeriksaan Oracle sesuai pilihan, pisahkan hasil tidak tersedia dan buka laporan lokal.
- [x] **Database Browser** Baca 12 bagian, tampilkan kegagalan izin per bagian, filter dan grafik SGA.
- [x] **Advanced SQL Optimization** Bandingkan estimasi dua plan Oracle, edit alternatif dan pilih SQL untuk launcher Quest.
- [x] **Explain Plan** Tampilkan hierarki, predikat, DBMS_XPLAN dan pembanding plan sebelumnya per dokumen.
- [x] **ER Diagram** Pisahkan katalog dari Query Builder, simpan posisi, tampilkan relasi dan salin Graphviz.
- [x] **Query Builder** Simpan dan pulihkan rancangan tanpa eksekusi, jalankan SELECT, tampilkan hingga 500 baris dan pesan di tab asal.
- [x] **Spool SQL to Screen** Filter, navigasi lebih dari 300 entri, salin dan konfirmasi pembersihan lokal.
- [x] **Spool SQL to File** Pisahkan tujuan file dari layar, konfirmasi append dan laporkan kegagalan penulisan.
- [x] **Distribusi** [Verifikasi v1.4.47](docs/voad_1_4_47.md#verifikasi-distribusi) mencakup 464 tes Linux, 221 tes Windows, 315 tes driver, 3 tes Oracle XE, checksum, ClamAV, DLL dan tanda tangan.
- [x] **Tindak lanjut XE** Uji TEMPFILE dan BIGFILE permanen pada v1.4.48. Sisa Audit1–3 untuk sepuluh alat dirinci di atas.

## Implementasi v1.4.46

[Laporan fitur dan batas bukti](docs/voad_1_4_46.md) · [Matriks 55 tipe](docs/schema_dialogs_1_4_46.tsv). Centang berlaku untuk langkah yang tertulis. ID induk masih terbuka sampai alur lengkap teruji.

- [x] **SB1** Tambah 16 jalur perubahan berparameter dan tiga jalur konfirmasi Drop. Matriks lokal memeriksa Create atau impor, perubahan dan Drop atau Remove untuk 55 tipe.
- [x] **SB1** Tambah serta resize datafile permanen, Drop tablespace kosong, petakan atribut Transform dan daftarkan XSD mandiri melalui CLOB. Diuji pada XE.
- [x] **SB1** Tambah pengaturan persentase Resource Plan, validasi jumlah dan sisa OTHER_GROUPS. Uji positif di edisi berfitur Resource Manager masih diperlukan.
- [x] **SB1** Clone privilege per kolom pada User dan Role serta proxy dengan daftar role. Uji pilihan ADMIN, DELEGATE dan GRANT di preview serta kondisi awal tanpa delegasi. Uji perubahan password lama dan login ulang di XE.
- [x] **SB1** Cari dan salin jalur role turunan. Pertahankan batas perubahan hanya untuk grant langsung.
- [x] **SB1** Tambah langkah identitas, definisi dan review untuk empat dialog Scheduler. Uji event AQ, kalender Jumat terakhir, job memakai jadwal bernama, prioritas, batas eksekusi dan restart di XE.
- [x] **SB1** Uji CREATE dan REPLACE hierarki tiga level, dimensi dengan atribut deskriptif, serta Analytic View dengan alias, SUM dan kalkulasi di XE.
- [x] **Q4–Q6** Terapkan kebijakan Esc pada foreground dan uji Prompt, Never dan Always. Uji lock, fetch, cancel, pemulihan setelah error, koneksi tanpa respons dan putus setelah tulis pada fixture sementara.
- [x] **S1–S4 dan L1–L3** Ikat Open Cursors ke child address bila tersedia. Simpan posisi dock, tiga splitter dan susunan tab Session Browser per workspace. Uji round-trip serta refresh tanpa mengganti sesi atau child.
- [x] **Audit1–3** Tambah agregasi, alias, DISTINCT, GROUP BY, HAVING dan batas baris di Query Builder. Tambah aturan daftar SELECT dan koma pada profil formatter. Uji 144 entri menu Database terhadap inventaris.
- [x] **Distribusi** [Verifikasi v1.4.46](docs/voad_1_4_46.md#verifikasi-distribusi) mencakup 458 tes Linux, 50 tes opt-in XE, 315 tes driver, 214 tes Windows, checksum, pemindaian, DLL, tanda tangan dan timestamp.
- [ ] **SB1** Uji langsung perubahan dan Drop SQL Profile di lingkungan berlisensi, Resource Plan dan Global di edisi yang mendukung. Lanjutkan editor Transform multiatribut, XSD dengan dependensi, XDiff, temporary datafile dan pengujian delegasi sampai hak efektif.
- [ ] **SB1** Periksa form, alur dan ikon per tipe di Windows. Lengkapi opsi Job, argumen, notifikasi, rentang waktu, tipe kalender, pengelolaan Window, atribut lanjutan dan rekonstruksi definisi analitik. Sepuluh pemetaan RHS masih terbuka.
- [ ] **Q1–Q6 dan E1–E3** Bandingkan pemilihan statement, pergantian Data Grid dan Messages, blocking, Stop, status per dokumen, bind, debugger, Explain Plan serta transaksi per tab secara interaktif dengan Toad.
- [ ] **S1–S4 dan L1–L3** Uji multi-instance RAC, seluruh panel detail dan subtab, keyboard, toolbar, Window Bar, DPI dan pemulihan semua posisi panel di desktop.
- [ ] **Audit1–3** Lengkapi Query Builder, sepuluh entri menu parsial, Options, shortcut dan menu konteks. Kesetaraan QPS 5.439 dan pengukuran 200 ms tetap terbuka. Performa ditunda sesuai arahan.

## Implementasi v1.4.45

[Dialog, batas dan uji](docs/voad_1_4_45.md) dan [matriks 55 tipe](docs/schema_dialogs_1_4_45.tsv). Prioritas tetap fitur. Jumlah jalur tidak menyatakan kesetaraan penuh.

- [x] **SB1** Tambah 11 jalur Create atau impor. Matriks otomatis mendeteksi 55 jalur, 39 perubahan berparameter dan 52 konfirmasi Drop atau Remove.
- [x] **SB1** Verifikasi pembuatan Tablespace, Operator, Indextype, Outline, Job klasik, Transform dan XML Schema pada XE. Perbaiki daftar Tablespace dan Transform.
- [x] **SB1** Impor Java Class dan Java Resource dari Oracle Directory. Baca ulang status VALID dan uji Drop di XE Full dengan JVM aktif.
- [x] **SB1** Clone User dan Role dengan pilihan grant langsung. Uji role bawaan, kuota, proxy terbatas, pengecualian role turunan dan opsi admin, serta isolasi antrean SQL.
- [x] **SB1** Tambah pilihan Global dan validasi konfirmasi serta DN. Uji kontrol egui pada tema terang dan gelap.
- [x] **SB1** Verifikasi [distribusi v1.4.45](docs/voad_1_4_45.md#verifikasi-distribusi), 67 tes Windows, checksum, DLL, tanda tangan dan timestamp.
- [ ] **SB1** Verifikasi Global pada Enterprise User Security dan Resource Plan pada edisi yang mendukung. Jalankan Accept SQL Profile hanya pada lingkungan berlisensi dengan task yang sesuai.

## Implementasi v1.4.44

[Pengelolaan User dan Role](docs/voad_1_4_44.md) dan [matriks 55 tipe](docs/schema_dialogs_1_4_44.tsv). Prioritas tetap fitur.

- [x] **SB1** Buat dan ubah User atau Role dengan password, autentikasi eksternal atau tanpa autentikasi. Verifikasi status terkunci dan password kedaluwarsa pada Create User di XE.
- [x] **SB1** Ubah tablespace, atur atau cabut kuota, pilih role bawaan dari grant langsung, berikan dan cabut proxy. Salin profil serta tablespace ke schema baru tanpa login dan grant.
- [x] **SB1** Tambahkan 17 jalur Create dan uji daftar setelah pembuatan di XE. Cakupan mencakup Constraint, Queue, Rule, Scheduler Group, Refresh Group, Database Link, SQL Translation Profile dan Audit Policy.
- [x] **SB1** Perbaiki daftar Context dan Drop SQL Translation Profile. Verifikasi matriks Create, Change dan Drop otomatis serta uji klik egui di 680 × 480 terang dan 1240 × 480 gelap.
- [x] **SB1** Verifikasi [paket v1.4.44](docs/voad_1_4_44.md#verifikasi-distribusi), 67 tes Windows, checksum, impor DLL dan tanda tangan kedua EXE.

## Implementasi v1.4.43

Prioritas SB1 tetap fitur. Lihat [alur, uji dan screenshot](docs/voad_1_4_43.md) serta [cakupan tiap tipe](docs/schema_dialogs_1_4_43.tsv).

- [x] **SB1** Pilih beberapa privilege sekaligus dan uji SELECT serta INSERT untuk dua tabel.
- [x] **SB1** Grant dan Revoke lintas objek, dengan draf per koneksi, pilihan satu tipe atau penambahan perintah tipe lain.
- [x] **SB1** Tinjau SQL gabungan, hapus satu perintah atau batalkan sebelum Apply. Periksa hasil dan refresh grid dari desktop Linux.
- [x] **SB1** Hentikan antrean saat perintah gagal atau setelah operasi aktif saat diminta. Uji ORA-00942 dan hasil parsial pada katalog XE. Perintah yang sudah commit tetap berlaku.
- [x] **SB1** Baca 520 kolom dan 520 hak kolom di XE. Batas detail 5.000, daftar kiri 2.000 per filter.
- [x] **SB1** Uji Create dan Drop 25 tipe serta perubahan 15 tipe via backend Oracle. Tambahkan inspeksi level, atribut dan pengukuran analitik.
- [x] **SB1** Uji jalur role masuk dan keluar, serta hak sistem warisan. Larang pemilihan baris warisan sebagai hak langsung.
- [x] **SB1** Evaluasi hingga sepuluh waktu kalender Schedule, Scheduler Job dan Window, serta perubahan keanggotaan Window Group.
- [x] **SB1** Verifikasi Java Source, Class dan Resource di XE Full dengan JVM aktif. Periksa nama identik, detail, Grant dan Revoke.
- [x] **SB1** Telusuri 11 kandidat di [dispatcher Toad](docs/toad_schema_dispatch.tsv). Konfirmasi Role berbagi TFRMUSEROBJECT dengan User.
- [x] **SB1** Verifikasi [regresi Windows dan paket v1.4.43](docs/voad_1_4_43.md#verifikasi-distribusi). Sebanyak 64 tes Windows lulus, termasuk klik pratinjau dan validasi formulir.
- [ ] **SB1** Periksa runtime Toad untuk [sepuluh tipe tanpa form spesifik yang teramati](docs/toad_schema_resolution.tsv). Verifikasi juga tab awal Role.

## Implementasi v1.4.42

Prioritas pengguna adalah membenahi fitur Schema Browser. Pekerjaan performa ditunda.

- [x] **SB1** Pertahankan menu [Columns dan Recipients](docs/voad_1_4_42.md) saat mencentang beberapa nama. Uji Done dan klik di luar dengan input pointer egui.
- [x] **SB1** Cari nama di daftar panjang tanpa menghilangkan pilihan dan kosongkan filter saat menu ditutup.
- [x] **SB1** Pisahkan draf tiap tab privilege dan hapus saat pilihan objek direset.
- [x] **SB1** Sertakan tes privilege pada regresi Windows. Ketiga tes baru lulus di Linux dan Windows.
- [x] **SB1** Uji alur hak gabungan dan Apply lintas objek di v1.4.43, termasuk tinjauan SQL, pembatalan, kegagalan parsial dan refresh.

## Implementasi v1.4.41

- [x] **SB1** [Grant per kolom dan penerima jamak](docs/voad_1_4_41.md) pada Table. Uji INSERT, UPDATE dan REFERENCES pada dua kolom untuk dua penerima, baca ulang grid dan periksa Revoke seluruh objek di XE 21c.
- [x] **SB1** Uji pemilihan penerima, nama berulang, kolom tidak dikenal dan pencegahan Revoke ketika Specific columns aktif. Uji pembentukan SQL Role → Granted To untuk dua penerima.
- [x] **Perf1** Siapkan TABLE_KEYS sekali di latar belakang pada sesi katalog normal, pertahankan pembacaan aktual lewat sesi pengguna dan jalur LONG lama.
- [x] **SB1** Uji [Grant dan Revoke di paket Linux](docs/voad_1_4_41.md) untuk dua kolom dan dua penerima. Verifikasi SQL View dan Role terpisah.
- [x] **Perf1** [Ukur tiga putaran per urutan dan versi](docs/qa/1.4.41/timings.tsv) setelah reset shared pool. Grid pertama Referential 1.215 → 64 ms dan Constraints 791 → 73 ms setelah persiapan.
- [ ] **Perf1** Selidiki regresi Columns 1.322 → 1.856 ms saat memilih tabel. Ukur biaya ALL_COL_PRIVS dan cek kemungkinan pemuatan saat Grants dibuka.
- [ ] **SB1** Uji View dan Role dari desktop. Queue memakai satu penerima per perintah.
- [ ] **Perf1** Uji klik sebelum persiapan selesai, batas sesi, RAC, database besar dan waktu frame di Windows.

## Implementasi v1.4.40

- [x] **Perf1** Optimalkan [pembacaan metadata pertama](docs/voad_1_4_40.md) dengan bind, prefetch, satu sumber ALL_CONSTRAINTS dan penggunaan ulang SQL saat membuka Constraints setelah Referential. Jalur pertama Constraints tetap terpisah jika belum pernah membuka Referential.
- [x] **SB1** Catat aksi, hak dan cakupan uji untuk [55 tipe objek](docs/schema_actions_1_4_40.tsv). Sediakan Grant dan Revoke pada 24 tipe dengan tab Grants.
- [x] **SB1** Periksa perubahan grid di XE 21c untuk 53 kombinasi privilege pada 21 tipe, opsi GRANT, ADMIN dan DELEGATE, serta Code Role Grants dari sisi kode, User dan Role. Uji klik Grant dan Revoke pada Table di desktop Linux.
- [x] **SB1** Uji Rename View, Sequence, Synonym privat dan Constraint, aktivasi Constraint, status Index, Scheduler Job, Queue, User, kompilasi body Type dan refresh Materialized View di XE.
- [x] **SB1** Verifikasi SQL di XE untuk Job, Run dan Stop Scheduler Job, Window dan grupnya, Refresh Group, Coalesce dan Rename Tablespace. Lihat kolom SQL pada matriks.
- [ ] **SB1** Uji klik desktop Window dan Job serta kecocokan dialog dan ikon per tipe.
- [x] **Perf1** [Ukur paket Linux](docs/qa/1.4.40/timings.tsv) tiga kali per versi setelah reset shared pool. Median grid Synonyms 338 → 145 ms, Referential 2.236 → 1.199 ms dan Constraints setelahnya 412 → 54 ms. Uji juga urutan terbalik dan shared pool terisi masing-masing sekali.
- [x] **SB1** Periksa [Grant, Cancel, Revoke dan hasil grid](docs/voad_1_4_40.md) di paket Linux, serta penolakan akun tanpa GRANT OPTION di build pengembangan.
- [x] **Perf1** Optimalkan Constraints saat dibuka paling awal. Bukti dan batas pengukuran Linux ada di v1.4.41. Pengujian Windows dan skema besar masih terbuka.

## Implementasi v1.4.39

- [x] **Perf1** Muat [Synonyms, Referential dan Constraints](docs/voad_1_4_39.md) saat dibuka sehingga Columns tidak menunggu ketiga kueri.
- [x] **SB1** Uji hasil berisi data, pemakaian ulang di Describe dan panel kanan, Refresh RHS serta API lengkap di XE 21c. Uji Cancel, error dan respons lama secara terpisah.
- [x] **Perf1** Bandingkan paket Linux sebelum dan sesudah reset shared pool XE, hitung eksekusi dengan V$SQLAREA dan uji Cancel dengan respons terlambat.
- [x] **Perf1** Kurangi biaya kueri pertama, terutama Referential setelah reset shared pool (2,02 detik pada XE uji). Lihat [v1.4.40](docs/voad_1_4_40.md).
- [ ] **Perf1** Verifikasi cache terkontrol, resize dan respons visual saat pengambilan data di Windows interaktif.

## Implementasi v1.4.38

- [x] **SB1** Pisahkan filter daftar dari [pencarian detail](docs/voad_1_4_38.md). Uji 2.003 nama, kapitalisasi dan input yang hanya cocok sebagian di XE.
- [x] **Perf1** Ukur 13 pembacaan metadata Table sebelum Columns tampil pada XE 21c lokal.
- [x] **Perf1** Pisahkan waktu tunggu Synonyms, Referential dan Constraints dari pembukaan tabel. Pengujian Windows dicatat terpisah di v1.4.39.

## Implementasi v1.4.37

- [x] **SB1 dan Perf1** Pisahkan [Script dari pemuatan awal](docs/voad_1_4_37.md) Table, View, Materialized View dan Index. Periksa jumlah GET_DDL di XE 21c, Describe, Open DDL saat F12, refresh, pembatalan dan balasan lama.
- [x] **Perf1** Ukur biaya metadata selain DDL untuk Table. Hasil dan tindak lanjut Windows dicatat di v1.4.38.

## Implementasi v1.4.36

- [x] **Perf1** Pisahkan [sorotan dan detail di paket Linux](docs/voad_1_4_36.md#verifikasi-paket) dan reproduksi objek salah pada v1.4.35. Pengujian Windows interaktif dan cache terkontrol masih terbuka.

- [x] **SB1** [Schema Browser](docs/voad_1_4_36.md) memetakan 254 posisi tab pada 43 tipe. Periksa 113 kueri Inspect dan 163 proyeksi detail hasil kosong di XE 21c.
- [x] **SB1** Uji nama berbeda kapitalisasi, Source untuk tiga objek bernama sama, pemuatan Data saat dibuka, perubahan nama tabel dua arah, Enable dan Disable Program mandiri.
- [x] **SB1** Pisahkan Role Grants dan Granted To, periksa akun terbatas dan uji Grant, Cancel serta Revoke lewat desktop pada XE. Jaga schema asal.
- [ ] **SB1** Lengkapi dialog Admin/Delegate, pohon hak interaktif, evaluasi kalender, metadata kompleks dan uji Windows per tipe termasuk Rename selain Table. Verifikasi sepuluh tipe tanpa pasangan form dan Synonym.

## Implementasi v1.4.35

- [x] **S4** Tampilkan [Long Ops](docs/voad_1_4_35.md) dengan progres bergerak, nilai selesai, kolom utama sesuai contoh, urutan numerik dan pembaruan detail satu sesi. Uji Auto Refresh, terang, gelap dan 680 × 480.
- [x] **S4** Terapkan seleksi seluruh baris, tolak hasil kosong dari sesi lama, bedakan SQL ID kosong dari teks tidak tersedia dan ambil halaman lanjutan. Verifikasi SQL aktif dan sebelumnya di XE.
- [ ] **S4** Lanjutkan pengujian pada RAC multi-instance, child cursor ganda dan Windows interaktif.

## Implementasi v1.4.34

- [x] **Login** Reproduksi [kegagalan autentikasi](docs/voad_1_4_34.md) dari v1.4.33 di XE 21c. Verifikasi Test, Connect, penolakan kata sandi salah, profil tersimpan dan query dengan akun 11G serta 11G/12C.
- [x] **Login** Tolak ukuran kunci yang tidak didukung tanpa menghentikan worker. Tambahkan alasan terkontrol ke log dan tes regresi driver ke CI.
- [ ] **Login** Verifikasi interaktif pada Windows dan server pengguna. Jangan menganggap semua error autentikasi memiliki sebab yang sama.

## Implementasi v1.4.33

- [x] **SB1** Buka [User → System Privileges](docs/voad_1_4_33.md). Uji 11 tab baca dan Refresh RHS di XE 21c. Bedakan hak langsung, warisan role, hasil kosong dan kegagalan akses. Samarkan nilai verifikasi sandi di Script.
- [x] **Perf1** Periksa [18 sampel paket Linux v1.4.33](docs/qa/1.4.33/response.tsv) dan [grid kosong pada 680 × 480](docs/qa/1.4.33/compact.png). Respons visual awal maksimum 29,45 ms. Waktu muat penuh dan pengujian interaktif Windows masih terbuka.
- [ ] **SB1** Konfirmasi form dan tab awal Role di Windows. Lanjutkan pohon role User dan opsi perubahan hak setelah v1.4.36.

## Implementasi v1.4.32

- [x] **UI** Hapus awan dan bintang dari login dan ruang kerja, termasuk pemuatan aset dan shader. Periksa [terang](docs/screenshots/login.png) serta [gelap](docs/screenshots/login-dark.png).
- [x] **SB1** Uji [Attribute Dimension dan Analytic View](docs/voad_1_4_32.md) pada XE 21c. Lima dan tujuh tab baca, tab awal, dependensi, hak akses, nilai terfilter, hasil kosong dan skrip.
- [x] **SB1** Jaga Limit bersama pilihan saat filter aktif dan hilangkan awalan ORA ganda di Data. [Bukti lama](docs/qa/1.4.31/error.png).
- [x] **Perf1** Verifikasi [39 sampel Linux](docs/qa/1.4.32/response.tsv) dan [panel sempit](docs/qa/1.4.32/compact.png). Maksimum waktu respons awal 55,62 ms.
- [x] **SB1** User → System Privileges dan akses lintas akun diuji dalam v1.4.33.
- [ ] **SB1** Periksa Compile, Rename, privilege, kalkulasi, alias dan ringkasan Analytic View serta kontrol khusus Attribute Dimension di Windows.

## Implementasi v1.4.31

- [x] **SB1** [Hierarchy](docs/voad_1_4_31.md) dengan tujuh tab dan Data aktif. Uji kedua arah dependensi, grant SELECT, filter, hasil kosong, ORA-00904 dan Refresh di XE 21c.
- [x] **SB1** Periksa Info dan Script Rule serta XML Schema dan hasil Inspect dengan objek berisi data. Uji penolakan akses tabel sumber untuk VOAD_LIMITED.
- [x] **SB1** Tampilkan error Data di panel asal, kosongkan grid lama, abaikan balasan setelah ganti objek atau tutup. Cancel saat permintaan berjalan tidak menghentikan Oracle di server.
- [x] **Perf1** Ukur delapan interaksi Hierarchy pada paket Linux dalam tiga sesi. [24 sampel](docs/qa/1.4.31/response.tsv) di bawah 200 ms.
- [ ] **SB1** Hierarchy masih perlu View/Edit Query, Rename, View/Edit Privs, ringkasan kolom dan perbandingan toolbar. Lanjutkan navigasi keyboard Jobs, Enable/Disable dan hak akses Program.

## Implementasi v1.4.30

- [x] **SB1** Uji [Program pada XE 21c](docs/voad_1_4_30.md) melalui klik biasa dan Inspect. Periksa Info, Arguments, Jobs, Grants, Script serta tab aktif setelah Refresh RHS.
- [x] **Perf1** Tampilkan nama objek dan indikator muat di panel kanan. Uji Cancel, ganti objek, tutup, respons usang dan Reload details.
- [x] **Perf1** Uji paket Linux tiga kali per versi. Median respons panel kanan 833,41 → 25,88 ms. Isi tabel tampil dalam 708,32 ms. [Data](docs/qa/1.4.30/response.tsv).
- [x] **SB1** Pada v1.4.31 label RHS Filter dan input tetap berdekatan. Menu Actions memberi ruang bagi grid pada 680 × 480. [Sebelumnya](docs/qa/1.4.30/compact.png).
- [ ] **Perf1** Ukur waktu sampai isi tabel tampil dan respons saat resize di Windows interaktif.

## Implementasi v1.4.29

- [x] **SB1** Bandingkan jalur klik dan Inspect untuk [55 tipe](docs/toad_schema_tabs.tsv). Periksa hasil 112 query baca dengan XE 21c. Tabel sekarang menampilkan primary key pada kedua jalur.
- [x] **SB1** Pulihkan metadata Program, Rule, XML Schema dan Hierarchy pada hasil kosong. Lihat [bukti dan batas](docs/voad_1_4_29.md).
Sisa pengujian empat tipe dilacak di bagian v1.4.30.

## Implementasi v1.4.28

[Bukti Editor, Session Browser dan waktu respons](docs/voad_1_4_28.md)

- [x] **Q3** Pisahkan kegagalan koneksi dari lokasi kesalahan SQL. Uji peringatan transaksi di Messages pada 680 × 480.
- [x] **L3 dan S2** Gunakan satu baris subtab SQL dan dua pemisah internal di [Session Browser](docs/session_browser.md#layout-and-refresh).
- [x] **S4** Batalkan inspeksi SQL ketika hasil refresh kehilangan pasangan sesi dan SQL ID. Uji pembacaan teks pendek dan lengkap di XE 21c.

**Berikutnya** kerjakan pemisah Locks dan Waits utama, lalu detail Locks. Untuk Editor, periksa jalur Messages dan fokus pada Windows interaktif dan bandingkan urutan pemilihan hasil dengan Toad. Poin induk di bawah mencakup pengujian lintas kondisi yang masih terbuka.

## Implementasi v1.4.27

[Bukti, pengukuran dan tangkapan layar](docs/voad_1_4_27.md) · [Batas operasi di Oracle 11g](docs/session_browser.md#oracle-11g)

- [x] **Oracle 11g · Session Browser** Ganti OFFSET dan FETCH dengan satu cursor per grid. Uji identitas non-CDB, filter, tautan blocker dan waiter, hasil kosong, akses terbatas dan pembatasan baris di XE 11.2.0.2.0.
- [x] **Oracle 11g · katalog** Uji 55 pilihan. Sebanyak 53 dapat dimuat dan dua menyebut syarat 12c+. Pulihkan XML Schema, pemilik indeks implisit, Usage untuk pemilik dan Constraints.
- [x] **Stop di Editor** Verifikasi koneksi langsung ke XE 11g. Oracle mengakui pembatalan, sesi yang sama masih memegang transaksi dan dapat melakukan rollback. Uji bahwa Cancel SQL di Session Browser pada 11g tidak memutus sesi lain.
**Ditunda sesuai arahan pengguna, di luar prioritas aktif.** Oracle 11g lanjutan. Uji 11.2.0.4, Windows interaktif dan jaringan dengan perantara. Stop untuk query CPU panjang belum terkonfirmasi lewat port Docker yang diteruskan ke 11g. Ulangi Script di instalasi dengan DBMS_METADATA sehat karena XE ini memberi ORA-39212.

## Implementasi v1.4.26

[Bukti dan tangkapan layar](docs/voad_1_4_26.md) · [Petunjuk Test, Connect dan log portable](docs/database_login.md)

- [x] **Login** Batasi satu percobaan hingga 15 detik. Uji dua tombol secara berurutan pada listener diam, soket tertutup dan tombol bisa dipakai kembali. Cegah sesi atau profil tersimpan setelah timeout.
- [x] **Diagnostik** Rekam tahap, durasi dan hasil tanpa kredensial. Uji rotasi dan penolakan protokol lama.
- [x] **Profil** Uji perpindahan dari HR bawaan ke Direct. Pertahankan profil sandbox, simpan Direct terpisah dan tampilkan hasil F9 di Data Grid.
- [x] **Oracle 11g** Uji Test dan Connect dengan service dan SID XE 11.2.0.2.0, kredensial salah, simpan dan buka kembali, SQL panjang, CLOB, ORA-00903, UPDATE dan rollback.

## Implementasi v1.4.25

[Hasil, gambar dan waktu](docs/voad_1_4_25.md) · [Kode 518d44e](https://github.com/rafaelvitoadrian/voad/commit/518d44e507abc3a95bccd11abe963fb2f0c27ad5) · [Windows](https://github.com/rafaelvitoadrian/voad/actions/runs/49229954099)

Fokus Q5. Jika balasan Oracle tertahan sementara soket tetap terbuka, hentikan penantian setelah Stop atau saat konfirmasi transaksi melewati batas. Periksa data melalui koneksi baru sebelum mengulangi perintah. Lihat [panduan Editor](docs/editor.md#fetch-and-cancellation). Lanjutkan dengan perpindahan monitor Windows, tab adaptif lain, RAC dan QPS 5.439.

## Implementasi v1.4.24

[Hasil, gambar dan waktu](docs/voad_1_4_24.md) · [Kode b844cd0](https://github.com/rafaelvitoadrian/voad/commit/b844cd03368cf12e2d02f086a709a40eb15db150) · [Windows](https://github.com/rafaelvitoadrian/voad/actions/runs/49209645780)

Fokus Q3, Q5, L3, S2 dan E2. Bedakan hasil parsial, pembatalan dan hasil transaksi yang belum diketahui. Lihat [Editor](docs/editor.md#fetch-and-cancellation) dan [Session Browser](docs/session_browser.md#layout-and-refresh). Berikutnya uji jaringan yang diam tanpa menutup soket, perpindahan antar-monitor Windows, refresh pada RAC dan alur alat yang belum memakai tab adaptif. QPS 5.439 tetap terbuka.

## Implementasi v1.4.23

[Hasil, gambar dan waktu](docs/voad_1_4_23.md) · [Kode f69a67a](https://github.com/rafaelvitoadrian/voad/commit/f69a67a8cdd518c446e83f7eb95f3238f7d1451c) · [Windows](https://github.com/rafaelvitoadrian/voad/actions/runs/49195727941)

Prioritas E1, Q5, L3 dan S3. Lihat [panduan Editor](docs/editor.md) dan [Session Browser](docs/session_browser.md). Berikutnya uji DPI dan keyboard Windows interaktif, jaringan putus saat fetch dan refresh bersamaan dengan resize. QPS 5.439 tetap terbuka.

## Implementasi v1.4.22

[Hasil, waktu dan gambar](docs/voad_1_4_22.md) · [Kode 8df69af](https://github.com/rafaelvitoadrian/voad/commit/8df69afb50748d4ed677a295f4b9a48f0b969380) · [Windows](https://github.com/rafaelvitoadrian/voad/actions/runs/49186127354)

Pengukuran teks di panel atas memperlihatkan sebagian angka jumlah baris terpotong. Grid sekarang menyediakan ruang sesuai tinggi kontrol dan jarak tema. Tes Q1 memeriksa seluruh batas teks jumlah baris di dalam panel.

## Implementasi v1.4.21

[Laporan, gambar dan waktu respons](docs/voad_1_4_21.md) · [Kode a5367d2](https://github.com/rafaelvitoadrian/voad/commit/a5367d2feee2e5af90a22634bd999c948575bffa) · [Windows](https://github.com/rafaelvitoadrian/voad/actions/runs/49184272632)

Fokus rilis ini adalah F9, posisi error Oracle, status transaksi dan pembatalan. Rincian yang sudah teruji dicentang per ID di bawah. Uji berikutnya perlu mencakup aplikasi Windows dengan input OS, putus jaringan saat DML, pemulihan workspace, popup Esc dan beberapa tingkat DPI. Lanjutkan S1–S4, L1–L3 dan Audit3 setelah verifikasi Editor.

## Implementasi v1.4.20

[Hasil uji, sampel waktu dan gambar](docs/voad_1_4_20.md) · [Implementasi 0ad0bb5](https://github.com/rafaelvitoadrian/voad/commit/0ad0bb526fb49785130381e230040b98560c21df) · [Tes Windows](https://github.com/rafaelvitoadrian/voad/actions/runs/49140691906)

Dua belas tes otomatis lulus di Windows dengan input sintetis egui. Uji interaktif Windows dan perbandingan dengan runtime Toad masih terbuka.

| ID | Perubahan dan cakupan tes | Bukti yang masih perlu dicari |
| --- | --- | --- |
| Q1–Q3 | Tes input egui memeriksa isi grid yang terlihat setelah F9 dalam sepuluh kombinasi panel dan mode eksekusi | Windows interaktif, offset error Oracle, Query Viewer dan Auto Trace |
| Q4–Q6 | Stop dapat memutus agregasi dan fetch SELECT sandbox. Dialog tetap memblokir input foreground, status tidak menggeser tab. Tes mencakup Esc, F9 ganda, pembatalan antrean dan transaksi yang tetap terbuka | Putus koneksi dan dua worksheet aktif di Windows, dua sesi dengan transaksi, semua sumber status terlambat |
| L1–L3, S1–S4 | Baris koneksi dan jendela adaptif, menu Options, pemisah terbatas dan Current Statement ringkas. Tes 680 × 480 memeriksa kedua ujung splitter dan titik tengah. Ada tes SID yang dipakai ulang dengan serial baru dan SQL lama | Uji skala 125–200%, keyboard, banyak koneksi, drag selama refresh, persistensi dan RAC |
| Perf1 | Tabel sesi diurai sekali per snapshot. Pembacaan SQLite berpindah ke worker dengan penyangga dua halaman sebelum pengiriman ke Editor | Ukur antrean UI dan memori fetch panjang, persentil Windows dan beban tinggi |

Prioritas pengguna saat ini SB1. Lanjutkan Windows Q1–Q6, S1–S4, L1–L3, E1–E3 dan Audit1–3. Kotak di bawah tetap terbuka sampai semua syarat untuk ID itu terpenuhi.

## Implementasi v1.4.19

[Laporan uji, pengukuran dan gambar](docs/voad_1_4_19.md) · [Implementasi d90d86e](https://github.com/rafaelvitoadrian/voad/commit/d90d86e2a6b34c474cc7859289b611630e6449f4)

| ID | Sudah diimplementasikan | Berikutnya |
| --- | --- | --- |
| Q1–Q3 | Reproduksi panel tertutup, buka grid saat halaman pertama termasuk nol baris, Errors → Execution, penanda dan klik ganda ke awal pernyataan | Ulangi matriks di Windows dan uji posisi di dalam pernyataan saat driver memberikan offset |
| Q4–Q6 | Dialog foreground dengan Stop, SELECT independen opsional, Esc bertingkat, status per jendela, pemeriksaan ID untuk spool dan refresh | Percepat penghentian SELECT sandbox yang sudah berjalan dan hindari pergeseran baris worksheet saat progress muncul. Uji dua sesi dengan transaksi aktif dan putus koneksi. Periksa setiap produsen status lama |
| L1–L3 | Toolbar opsional, satu grup Editor, akses koneksi lewat Session, tab aktif dan menu pencarian | Periksa banyak koneksi, nama panjang, DPI 125–200%, keyboard dan dialog lama |
| S1–S3 | Details kiri/kanan/bawah, splitter dua arah dan reset, nama, urutan serta visibilitas dengan OK atau Cancel | Utamakan dock bawah 680 × 480 yang menyisakan terlalu sedikit baris. Verifikasi persistensi Windows, resize saat refresh dan keyboard |
| E1–E3 | Dock per panel dan penyimpanan workspace, pengaman jalur threaded | Lanjutkan profil SQL/PLSQL, grup simultan, bind, script dan Query Viewer |
| S4, SB1 | Uji sesi blocker/waiter, perbaikan metadata tabel dan indeks, error terpisah dari grid kosong | Uji RAC, SID berulang, LONG dan kedua jalur detail untuk masing-masing tipe |
| Perf1 | Batasi waktu polling hasil, ukur respons desktop Linux | Profil fetch panjang, resize dan persentil latency per operasi di Windows |
| Audit1–3 | Bukti sebelumnya tetap tersedia | Alat, dialog dan kesetaraan penuh QPS 5.439 masih terbuka |

**Uji interaktif Windows Q1–Q6** memakai dua worksheet, koneksi kedua dan Session Browser. Cocokkan dengan rekaman Linux dan tes XE. ID dipertahankan ketika urutan berubah.

## P0 · Hasil query, error dan operasi yang boleh berjalan

[Acuan eksekusi](docs/toad_architecture.md#eksekusi) · [Thread dan blocking](docs/toad_architecture.md#blocking) · [Transisi hasil](docs/toad_architecture.md#hasil)

- [ ] **Q1** Reproduksi F9 dari Messages, dock kanan, panel diciutkan, ditutup, floating dan Editor layar penuh. Catat job, halaman pertama, Finished, tab yang dipilih, panel yang benar-benar terlihat dan fokus. Bandingkan threaded mati/hidup di Windows. Simpan bukti tanpa data koneksi.
  - [x] Periksa keutuhan teks di 60 kasus Windows dengan input egui. Jalankan F9 di paket Linux setelah resize ke 680 × 480 dengan panel atas.
  - [x] Pastikan seluruh teks Row 1 of 1 terlihat setelah F9 pada matriks 60 kasus egui 1440 × 900.
  - [x] Uji penggantian SQL tanpa klik ulang pada paket Linux. Dalam 21 pasangan, v1.4.20 melewatkan tiga penggantian dan v1.4.21 menampilkan seluruh hasil yang diharapkan.
  - [x] Periksa 60 kombinasi egui untuk lima dock, tiga keadaan panel, layar penuh dan threaded. Periksa nilai grid, caret dan fokus setelah Finished.
  - [x] Uji F9 pada lima kondisi panel dengan threaded aktif dan nonaktif di egui, termasuk runner Windows.
- [ ] **Q2** Tampilkan Data Grid otomatis di dokumen asal untuk SELECT biasa, termasuk nol baris dengan header. Cocokkan Page pertama VOAD dengan [keputusan pada Finished](docs/toad_rea_flow.md#hasil) di Toad. Uji Query Viewer aktif, Auto Trace, DML dan PL/SQL secara terpisah. Ungkap panel dan tab aktif sekali. Pertahankan caret, dock, pilihan manual sesudahnya dan fokus pengguna yang sudah pindah dokumen. Uji refresh, restore dan hasil terlambat.
  - [x] Uji Query Viewer, Auto Trace, DML dan PL/SQL di XE. Uji tab pilihan manual saat halaman kedua dan ketiga tiba di sandbox.
  - [x] Buka Data Grid otomatis pada worksheet asal untuk SELECT berisi data maupun hasil kosong dengan header.
- [ ] **Q3** Ganti log campuran dengan diagnostik terstruktur. Gagal F9 membuka Messages → Errors → Error (n) → Execution dengan Type, Message, kode dan pesan Oracle. Tandai baris SQL yang tepat dan arahkan klik ganda ke sumber. Sukses, durasi, pembatalan dan refresh alat lain tidak masuk Errors. Uji gagal → sukses → gagal, karakter Unicode, seleksi parsial dan [ORA-00903 di baris kedua](docs/toad_rea_flow.md#error).
  - [ ] Cocokkan menu Messages dengan TMESSAGESFRAME, termasuk Copy, Save, Group, Restore List Defaults dan cakupan Ignore. Uji navigasi klik ganda setelah perubahan sumber.
  - [x] Tampilkan peringatan transaksi lengkap di 680 × 480 tanpa gulir horizontal. Bedakan gangguan koneksi dari penanda sintaks. Uji [pesan awal](docs/qa/1.4.25/debug-timeout.png) dan [bagian yang tersembunyi](docs/qa/1.4.25/debug-scroll.png).
  - [x] Bedakan kegagalan fetch setelah 500 baris dari kesalahan sintaks. Tampilkan Fetch tanpa penanda baris SQL yang keliru, pertahankan grid parsial hanya-baca dan hapus status parsial setelah F9 berhasil.
  - [x] Uji ORA-00904 dalam seleksi parsial dengan komentar dan karakter multibyte di XE. Cocokkan baris dan indeks karakter sumber.
  - [x] Uji ORA-00903 di baris kedua, sukses, lalu gagal kembali di XE. Pisahkan Errors dari status sukses.
- [ ] **Q4** Uji [dialog modal foreground dan jalur latar](docs/toad_rea_flow.md#blocking) lintas dokumen, alat dan koneksi. Bedakan penolakan busy dari antrean. Cegah Run ganda dan tindakan transaksi yang berkonflik sampai selesai. Tampilkan antrean, Fetching dan Cancel pending. Repaint, Stop dan operasi independen tetap merespons. Pisahkan jeda UI, antrean koneksi dan lock Oracle.
  - [x] Verifikasi dua transaksi di XE dengan blocking_session, penolakan F9 ganda dan Commit selama menunggu lock. Uji antrean terpisah di sandbox.
  - [x] Blokir F9 ganda saat foreground dan verifikasi dua worksheet sandbox bisa membaca secara independen saat threaded aktif.
- [ ] **Q5** Bedakan Esc di popup, Stop job, pembatalan refresh dan Cancel SQL sesi lain. Terapkan Prompt / Always / Never sesuai konteks. Uji batal saat antre, execute, fetch dan putus koneksi. Jangan mengulang DML/DDL atau menganggap transaksi sudah rollback.
  - [x] [Uji XE 11g](docs/voad_1_4_27.md) dengan sembilan skenario putus balasan dan delapan skenario soket diam. Periksa hasil dari sesi kedua, termasuk COMMIT yang sudah tersimpan walau klien tidak menerima balasan. Uji Stop langsung terpisah dari perantara jaringan.
  - [x] Reproduksi Cancel pending di paket Linux v1.4.24 dan periksa berakhirnya penantian setelah Esc pada v1.4.25 dengan balasan COMMIT tertahan. Uji pemulihan SELECT tanpa transaksi pada build pengembangan.
  - [x] Tahan balasan XE dengan soket terbuka pada delapan skenario. Verifikasi batas 15 detik setelah Stop dan 60 detik untuk konfirmasi transaksi, penutupan soket lokal, penolakan pengulangan serta isi tabel dari sesi pengamat.
  - [x] Putuskan balasan setelah 65 baris fetch saat INSERT belum di-commit di XE. Tolak tindakan transaksi lanjutan. Hentikan F5 dan batch saat koneksi hilang. Uji kehilangan balasan COMMIT saat WHENEVER SQLERROR EXIT serta jumlah baris dari koneksi pengamat.
  - [x] Tandai grid parsial saat Stop di tengah fetch tanpa menambahkan Errors. Abaikan halaman yang terlambat.
  - [x] Esc menutup menu tab hasil sebelum Editor memproses pintasan dokumen. Uji regresi Find dan dialog bertumpuk serta paket Linux.
  - [x] Putuskan balasan INSERT F9, SELECT saat ada transaksi, ROLLBACK, COMMIT dan PL/SQL pada XE. Cek baris dari sesi kedua. Blokir transaksi lanjutan dan eksekusi ulang otomatis pada sesi yang hasilnya tidak pasti.
  - [x] Batalkan DELETE sebelum dijalankan di sandbox. Di XE, cocokkan hasil UPDATE yang selesai setelah Esc dengan data sesi dan pastikan kueri berikutnya berfungsi.
  - [x] Hentikan agregasi, antrean dan fetch sandbox. Uji pembatalan Oracle XE tanpa kehilangan transaksi.
- [ ] **Q6** Pisahkan pemilik status per koneksi, jendela, dokumen dan request. Hasil lama, error spool, F6 dan refresh otomatis Session Browser tidak boleh mengganti status Editor. Tolak hasil setelah tutup, pindah sesi, reconnect atau buka ulang tab yang sama.
  - [x] [Paket Linux v1.4.27](docs/voad_1_4_27.md) dengan XE 11g. Sesudah F5, pilih sesi, F6, ganti tema dan resize, kembali ke Editor. Teks SQL, baris hasil dan status fetch tetap sesuai. Uji balapan antar-request tetap terbuka.
  - [x] Uji halaman lama, Explain yang terlambat, status transaksi setelah pindah tab serta pemutusan dan pembukaan ulang sesi sandbox.
  - [x] Uji penolakan event job dan error spool usang serta pemisahan status antarjendela.

## P0 · Ruang kerja dan Session Browser

[Struktur jendela](docs/toad_architecture.md#jendela) · [Detail Session Browser](docs/toad_architecture.md#sesi) · [Uji tampilan](docs/toad_architecture.md#uji)

- [ ] **L1** Hilangkan tombol permanen + New connection dan Connect Sandbox (HR) setelah login. Pertahankan akses lewat perintah Session/login. Satukan toolbar yang mengulang aksi, izinkan sembunyi/tampilkan/reset dan pindahkan kelebihan aksi ke menu. Run dan Stop harus selalu terjangkau.
  - [x] Hilangkan tombol koneksi permanen setelah login dan pertahankan akses lewat menu Session.
- [ ] **L2** Pisahkan Window Bar alat dari dokumen Editor. Dua worksheet tidak boleh muncul dua kali sebagai dua baris identik. Pertahankan nama, ikon, dirty/recovered, close, urutan, navigasi keyboard dan restore. Ukur tinggi isi sebelum/sesudah pada gambar kerja yang sama.
  - [x] Tampilkan dua worksheet dalam satu grup Editor tanpa menggandakan tab di Window Bar.
- [ ] **L3** Pakai satu komponen tab adaptif untuk koneksi, alat, worksheet, hasil, browser dan dialog. Tab aktif terlihat, label panjang punya tooltip, tombol tutup tidak terpotong, overflow dapat dicari dengan keyboard. Pertahankan tema VOAD, kurangi bingkai bertumpuk dan hindari scrollbar yang memakan satu baris penuh.
  - [x] Pertahankan subtab SQL aktif dalam satu baris dengan menu pencarian. Tampilkan subtab di atas untuk Open Cursors dan di bawah untuk Current Statement.
  - [x] Pakai tab adaptif pada Script Output. Di 680 × 480, cari Grids dengan keyboard dan Enter, lalu bedakan hasil parsial dan hasil lengkap menurut baris skrip.
  - [x] Satukan pemilih tab koneksi, jendela, worksheet, hasil, halaman objek dan Session Browser. Uji filter, ID asal, panah, Enter dan pencarian tanpa kecocokan.
  - [x] Pertahankan tab aktif dan sediakan pencarian tab pada bilah adaptif yang sudah dimigrasikan.
- [ ] **S1** Pulihkan default daftar kiri dan detail kanan pada profil baru. Sediakan Flip atas–bawah, pilihan sisi detail kiri/kanan dan pemindahan dock yang jelas. Bedakan fitur tambahan VOAD dari perilaku Toad yang terbukti. Jangan menimpa layout tersimpan.
  - [x] Uji posisi detail kiri, kanan dan bawah serta posisi kanan pada profil baru.
- [ ] **S2** Perbaiki splitter dua arah dengan area tarik terlihat, kursor resize, batas minimum kedua panel, reset dan simpan rasio per orientasi. Uji drag sampai batas dan resize saat refresh. Current Statement tetap memperlihatkan SQL, subtab dan aksi lewat overflow.
  - [x] Pisahkan rasio Open Cursors dan detail Waits. Uji batas drag, klik ganda untuk reset, migrasi preferensi, tampilan pendek dan pergantian panel.
  - [x] Sesuaikan pemisah internal Locks utama (dfsSplitter5), detail Locks (dfsSplitter6) dan Waits utama (dfsSplitter3). Uji saat hasil kosong, ada pemblokir, dan sampel baru tiba.
  - [x] Tekan F5/F6 berulang saat koneksi monitor XE sibuk. Ubah ukuran sambil menyeret pemisah bawah. Pertahankan SQL yang sedang ditinjau dan periksa SQL baru pada SID serta serial yang sama. Uji input egui pada skala 100, 125, 150 dan 200 persen.
  - [x] Periksa Current Statement dan SQL actions dengan detail kiri, kanan dan bawah di 680 × 480. Uji F5, resize sesudah refresh dan F6 di sandbox.
  - [x] Uji tarik dua arah, reset dan penyimpanan rasio di Linux. Pastikan baris sesi dan SQL terlihat di kedua batas pada 680 × 480.
- [ ] **S3** Lengkapi Configure Detail Tabs dengan grid nama awal/nama baru/visibilitas, urut, naik/turun/awal/akhir, semua/default, pulihkan per aspek, OK/Cancel dan scroll. Bedakan tab aktif dan tab wajib. Uji buka ulang, batal dan keyboard pada jendela pendek.
  - [x] Uji Only Session, Show all, simpan urutan dengan OK dan buka kembali.
  - [x] Uji Ctrl+↑/↓, Ctrl+T/B dan Esc pada draf Configure Detail Tabs. Periksa Current Statement, gulir ke baris terakhir dan buka ulang pada 680 × 480.
  - [x] Uji ganti nama, urutan, sembunyikan tab, simpan, batal dan buka kembali di Linux.

## P1 · Alur per tab dan per sesi

[Panel Editor](docs/toad_architecture.md#panel) · [Matriks objek](docs/toad_schema_tabs.tsv) · [Layar lain](docs/toad_architecture.md#cakupan)

- [ ] **E1** Terapkan profil desktop SQL dan PL/SQL per jenis dokumen, Show/Dock Site per panel, kelompok, split, posisi, rotasi, multiline, Lock results tab, simpan dan pulihkan. Uji Data Grid dan Messages pada sisi berbeda.
  - [x] Uji dan perbaiki rasio dock atas dan bawah pada 680 × 480 dengan 75 baris komentar. Pertahankan grid dan jumlah baris. Uji tinggi panel atas yang diubah pengguna saat kembali ke 1440 × 900. [Kondisi awal](docs/qa/1.4.22/compact.png).
  - [x] Pulihkan dock panel hasil dan verifikasi grid setelah panel tersembunyi, diciutkan atau mengambang.
- [ ] **E2** Cocokkan seleksi/caret F9, snippet Shift+F9, bind IN/OUT, compile, verify, Explain, `EDIT`, debugger dan F5. Skrip punya Output, Errors dan grid per SELECT. Uji substitusi, lokasi error per file, Stop, History dan sesi skrip.
  - [x] Pakai tab adaptif Script Output. Bedakan grid parsial pada SELECT pertama dari grid lengkap SELECT berikutnya, termasuk saat dock kanan di jendela pendek.
  - [x] Uji bind bertipe, penghentian skrip dan pemulihan setelah error pada Oracle XE.
- [ ] **E3** Audit sesi utama/terpisah/threaded untuk Explain, opsi commit per tab/semua, startup script dan Query Builder. Lengkapi Query Viewer sebagai panel dan jendela, filter, SQL/Error, kembali ke pemilik dan pembatalan tepat sasaran.
- [ ] **S4** Verifikasi empat halaman utama, sebelas detail dan subtab dengan nol/satu/banyak sesi, refresh F5/F6, filter, RAC, privilege terbatas, dan SID digunakan ulang. Ikuti [peta refresh dan tiga engine](docs/toad_rea_flow.md#sesi). Bedakan hasil yang diabaikan, pembatalan refresh dan Cancel SQL. Pisahkan hasil cursor aktual dari Explain estimasi. Jangan jalankan tindakan administratif pada sesi pengguna.
  - [x] Uji refresh Open Cursors, Full SQL in Grid dan SQL ID yang sama di sesi berbeda. Buang balasan inspeksi lama jika target sudah tidak tersedia.
  - [ ] Bedakan child cursor dengan SQL ID sama dalam satu sesi. Verifikasi identitas dan rencana aktual saat child berganti atau kedaluwarsa.
  - [x] Uji blocker dan waiter di XE serta penolakan SQL lama saat SID digunakan ulang dengan serial berbeda pada tes regresi.
  - [x] XE 11g dan 21c memuat 13 preset, empat halaman utama, 11 detail, teks cursor dan statistik. Uji 0, 1, 64, 65, 130 dan 230 sebagai batas baca untuk 200 baris.
- [ ] **SB1** Telusuri 55 tipe Schema Browser dari klik biasa dan Inspect secara terpisah. Pulihkan tab awal, urutan dan aksi khusus per tipe. Bedakan kosong, gagal dan privilege kurang. Reproduksi LONG / buffer underflow sebelum menutup isu.
  - [x] Bandingkan kedua jalur Constraints pada paket Linux. Verifikasi jenis dan nama primary key yang sama setelah refresh serta resize di XE 21c.
  - [x] Verifikasi 112 query Inspect di XE 21c. Tujuh berisi data, 105 kosong. Bandingkan Constraints tabel dengan hitungan Oracle dan jenis P pada primary key. Pertahankan uji negatif ORA-00942 dan koneksi asal.
  - [ ] Periksa keutuhan metadata khusus LONG, ANYDATA, XMLTYPE dan objek bersarang. Periksa pembatasan kolom dan LOB besar. Lengkapi tab dan alur per tipe, mulai dari Role.
  - [x] Uji daftar 55 tipe di XE serta detail tabel dan indeks yang tercantum di laporan v1.4.19.
  - [x] Uji kategori khusus 12c+, indeks kunci gabungan dan kolom LONG diikuti label serta angka di XE 11g dan 21c. Uji paket terpotong di driver.
- [ ] **Perf1** Ukur input sampai frame tersaji ≤200 ms per interaksi saat fetch, refresh dan resize. Batasi kerja per frame, antrean halaman, format SQL, penyimpanan preferensi dan biaya daftar besar berdasarkan profil. Catat memori serta waktu database terpisah.
  - [ ] Pisahkan waktu sorotan tabel dari waktu detail siap di Schema Browser. Saat menunggu, tampilkan nama objek dan status pemuatan. Uji pembatalan, pindah objek dan respons lama. Ukur di XE dan Windows dengan cache dingin dan hangat.
  - [x] Catat sampel awal paket Linux untuk [Editor dan Session Browser](docs/voad_1_4_28.md) serta [Schema Browser](docs/voad_1_4_29.md).
  - [x] Ukur [respons visual F9 dan Esc](docs/voad_1_4_25.md) pada dua paket Linux dengan Oracle XE di 680 × 480.
  - [x] Bandingkan [54 sampel per versi](docs/voad_1_4_24.md) pada paket Linux v1.4.23 dan v1.4.24. Periksa 20 pasangan F9 gagal dan sukses, F5, kedua grid dan sepuluh gerakan pemisah Session Browser.
  - [x] Ukur ulang [47 sampel di v1.4.22](docs/voad_1_4_22.md) dan periksa gambar setelah 20 pasangan F9 gagal dan berhasil.
  - [x] Bandingkan [47 sampel per versi](docs/voad_1_4_21.md) untuk dock, F9, input dan tema di Linux v1.4.20 dan v1.4.21.
  - [x] Bandingkan 52 sampel per versi pada paket Linux, termasuk p95 F9 gagal dan sukses.

## P2 · Cakupan lanjutan

- [ ] **Audit1** Lengkapi alur Query Builder dan alat Database di tab masing-masing. Verifikasi enam asosiasi DFM yang belum pasti, lalu audit aksi bersyarat, wizard, edit, save, cancel, error dan restore. Lanjutkan [backlog lintas versi](docs/toad_remaining_gaps.md) dan [AGENTS](AGENTS.md).
- [ ] **Audit2** Uji login, workspace, Options, pemulihan, dialog, context menu, toolbar, alat eksternal dan seluruh jenis tab terhadap [indeks DFM](docs/toad_forms.tsv). Catat temuan per komponen dan tandai yang belum bisa diuji.
  - [ ] Uji pergantian profil HR sandbox ke Direct. Instance Name dapat tetap berisi ORCL1 di bagian more meski Host dan Service Name diganti. Uji nama kosong, XE dan profil dengan instance khusus sebelum mengubah perilaku.
- [ ] **Audit3** Kesetaraan penuh [QPS 5.439](docs/toad_formatter_qps_audit.md) tetap terbuka. Indikator error di baris SQL dan komentar timestamp saja tidak membuktikan formatter setara.

**Syarat menutup tugas** — catat commit, langkah positif dan negatif, hasil aktual, bukti Windows dan Oracle XE disposable sesuai fitur, gambar terang/gelap, pengukuran, serta batas verifikasi. Jangan centang dari nama kontrol atau tes parser saja. Audit dokumentasi saja tidak memerlukan rilis aplikasi.
