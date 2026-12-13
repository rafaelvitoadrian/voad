# Desktop VOAD v1.4.18

Basis pembanding adalah main v1.4.17, commit `3faac4e0af60d8f9fafeb8e0082518a6ae78ef82`. Aplikasi tetap memakai Rust, eframe/egui 0.38 dan glow. Sasaran utamanya adalah pengguna Oracle yang berpindah antara banyak koneksi, menulis SQL, meninjau objek dan memantau sesi. Label perintah mengikuti bahasa aplikasi yang sudah digunakan.

## Tampilan dan navigasi

| Layar | Terang | Gelap |
| --- | --- | --- |
| Database Login | [Lihat](screenshots/login.png) | [Lihat](screenshots/login-dark.png) |
| SQL Editor dan Data Grid | [Lihat](screenshots/editor.png) | [Lihat](screenshots/editor-dark.png) |

Lihat juga [Schema Browser](screenshots/schema-browser.png) dan [Session Browser](screenshots/session-browser.png). Semua contoh memakai data Sandbox.

Dialog login mengutamakan profil tersimpan dan aksi Connect. Tabel administrasi dan alat jaringan tersedia melalui Manage connections dan Advanced. Di ruang kerja, bilah paling atas memuat perintah aplikasi. Koneksi aktif menentukan isi daftar jendela. Tab dokumen berada di dalam editor, terpisah dari tab jendela. Saat ruang menyempit, kontrol tema dan toolbar dipadatkan. Panel hasil dapat diperkecil tanpa menutup dokumen.

Desain mempertahankan token yang ada, Inter untuk navigasi, font monospace untuk kode dan ikon tindakan yang sudah dipetakan ke Toad. [Referensi 21st dan alur login](database_login.md) dipakai tanpa OAuth Appllama. Tidak ada kecocokan Wabi persis yang terverifikasi. Gambar langit orisinal dimuat di latar belakang. Shader GLSL membelokkan sampel gambar di tepi panel login dan bilah utama. Bidang teks dan tabel memakai latar solid. Untuk menonaktifkan shader tentukan `VOAD_DISABLE_GLASS=1`. Untuk mematikan animasi tema tentukan `VOAD_REDUCE_MOTION=1`. Pergantian segmen langsung merespons input.

## Komponen dan tempat penggunaan

| Kode dalam src/native_ui | Pemakaian |
| --- | --- |
| design.rs, Surface dan theme.rs, ThemeTokens | Pilihan System, Light, Dark, warna semantik, font, jarak, radius, fokus, hover, gerak |
| Surface::button, theme::primary_button, destructive_button | Test dan Connect, koneksi baru, opsi, simpan berkas, parameter, operasi sesi |
| Surface::input, password dan theme::text_field | Pencarian profil, kredensial, pencarian objek, filter, dialog editor |
| Surface::card dan profile_row | Daftar koneksi, profil aktif dan favorit |
| Surface::segments, icon_button, theme::tab_strip dan modern_tab | Metode login, pilihan tema, jendela, dokumen dan panel hasil |
| design::window dan design::modal | 43 pemanggilan jendela dan 5 modal termasuk login, tutup editor, formatter, parameter dan simpan workspace |
| design::list, design::table dan render_toad_grid | Daftar objek virtual, tabel koneksi, pekerjaan SQL, sesi dan hasil alat |
| design::empty, Surface::message, theme::error_banner dan status_label | Belum ada hasil, koneksi sibuk, validasi, galat, status sesi |
| sky.rs dan sky.frag | Latar, shader dan fallback yang digunakan bersama |
| worksheet.rs dan desktop_io.rs | Dokumen SQL, panel terbagi, pengindeksan, file dan pemulihan |

## Hasil audit

Pekerjaan utama pada dokumen besar sebelumnya mencakup penataan teks, pewarnaan dan pembuatan geometri untuk baris yang tidak terlihat. Editor sekarang memprioritaskan bagian yang terlihat untuk dokumen multibaris tanpa pembungkusan mulai 64 KiB. Posisi karakter, seleksi dan teks sumber tetap global. Hasil tata letak terakhir digunakan lagi selama isi, viewport, tema, font dan lexer cocok. Navigator serta bagian yang dapat dilipat dihitung ulang saat berubah. Pembacaan, penulisan serta pencadangan SQL masuk antrean pekerja. Setiap tab menerima hasilnya sendiri dan respons baca yang terlambat tidak menimpa suntingan berikutnya.

Pemeriksaan visual mencakup keterbacaan kode dan baris tabel di kedua tema, batas area kaca, hierarki tindakan, label ganda pada hasil, kondisi kosong dan ruang kerja minimum. Perubahan tema bersama menjangkau alat yang memakai gaya standar egui. Beberapa alat khusus masih memiliki ukuran atau jarak lokal serta kontrol tersendiri. Belum ada bukti semua variasi dialog telah diperiksa satu per satu atau seluruh duplikasi sudah hilang.

## Pengukuran input ke frame

[Tabel per interaksi](desktop_timings.tsv) mencakup seluruh 310 label awal dan 12 tambahan. Gunakan maksimum untuk memeriksa batas 200 ms. Sel kosong menandai ketiadaan sampel pembanding.

| Interaksi pada 50.000 baris | Maksimum awal (ms) | Maksimum baru (ms) |
| --- | ---: | ---: |
| Tempel | 581,20 | 44,11 |
| Ketik di akhir | 485,29 | 79,83 |
| Backspace di akhir | 498,71 | 46,30 |
| Sisip di tengah baris | 557,18 | 96,95 |
| Hapus di tengah baris | 552,10 | 47,44 |
| Pilih semua | 665,79 | 36,51 |

Sebelum perubahan ada 13 dari 478 sampel di atas 200 ms. Di rangkaian pengukuran sesudah perubahan, 0 dari 491 sampel melewati batas. Maksimum 190,44 ms terjadi saat menutup menu workspace. Ada regresi pada maksimum Backspace 10.000 baris dari 77,10 ke 158,58 ms. Mediannya turun dari 75,76 ke 38,20 ms.

**Metode.** Lingkungan Linux Xvfb 24 bit, 1440 × 900 dan 680 × 460, kuota empat CPU, OpenGL perangkat lunak dengan tiga thread, profil HR pada ORCL_SANDBOX. Aplikasi native tidak menggunakan web-vitals. Jam monoton dimulai sebelum pengiriman input XTest. Area respons diambil berulang dengan jeda 1 ms sampai jumlah piksel yang berubah di kanal hijau mencapai ambang untuk kontrol tersebut. Batas observasi 1,7 detik. Angka mengukur respons pertama pada framebuffer virtual, bukan INP browser, pemindaian layar fisik atau waktu operasi Oracle selesai. Kursor dan perubahan lain dalam area sampel dapat memengaruhi waktu.

Versi awal menggunakan paket Linux resmi. Sampel baru berasal dari beberapa build Linux teroptimasi selama pengembangan, dengan LTO dimatikan dan 16 unit codegen. Login dan rute menu diukur sebelum optimasi editor terakhir. Area pengamatan mengikuti posisi kontrol baru. Connect Sandbox HR beralih dari toolbar ke profil tersimpan. Pengukuran jalur yang berubah tidak sepenuhnya sebanding. Pengamatan tanpa sinyal visual dan klik salah tujuan tidak dihitung sebagai keberhasilan. Percobaan diulangi pada kontrol yang terkonfirmasi.

**Uji tekanan.** Tempel baris `SELECT 123 AS val FROM DUAL;` diikuti LF sebanyak 10.000 kali, lalu pilih semua dan ganti dengan 50.000 baris. Ketik dan hapus di akhir serta di dalam baris, tampilkan Code Insight, pilih semua, kosongkan dokumen lalu tutup tab. Sebelum perbaikan tombol pengubah fisik, Ctrl+A pernah memerlukan 440,79 ms. Sebelum penggunaan ulang tata letak terakhir, mengetik mencapai 442,09 ms dan Backspace mencapai 258,26 ms. Tabel memuat pengukuran ulang editor setelah kedua perubahan. Dalam pemeriksaan terpisah, isi clipboard diganti lebih dulu lalu Ctrl+C menghasilkan 1.450.000 byte yang sama persis dengan sumber. Tidak ada perubahan visual terukur untuk Ctrl+C sehingga durasinya tidak dilaporkan.

## Cakupan verifikasi dan pekerjaan tersisa

- Build Linux, pemeriksaan Linux dan target Windows GNU serta Clippy berhasil. 384 tes lulus, 19 dilewati. Empat kasus parser DFM lolos replay. Dari 117 referensi form yang ditelaah, 111 cocok berdasarkan hash. Enam lainnya belum terkonfirmasi.
- Rangkaian desktop mencakup 130 tujuan [menu Database](toad_database_menu_inventory.tsv), login, editor, Schema Browser, Session Browser, menu, dialog, resizing, tema, dan grid hasil. Kueri gabungan tabel contoh menghasilkan delapan kelompok departemen. Pengujian analisis grid mencakup Group by, Pivot counts, Selected range dan Print Preview. Membuka dialog ekspor atau pratinjau tidak membuktikan pencetakan atau ekspor semua format.
- Tidak ada pengujian interaktif Windows atau Oracle nyata dalam sesi ini. Tes integrasi yang memerlukan basis data, alat eksternal dan antrean cetak tetap terpisah. Jalur pembungkusan baris, baris tunggal sangat panjang, Unicode kompleks, pemformatan besar dan beberapa preferensi sinkron masih perlu diuji beban. Sampel ini belum membuktikan batas absolut pada semua mesin, ukuran data dan interaksi.
- Kesetaraan penuh QPS 5.439 dan pekerjaan fungsional dalam backlog Toad tetap terbuka.
