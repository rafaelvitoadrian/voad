# MEMORY.md — Voad Full Engineering Memory & Handoff (for ChatGPT / Codex)

> **v1.4.56** — Tag 07e99b6 dan [paket rilis](docs/voad_1_4_56.md#distribusi) terverifikasi. Jangan ulangi rilis. [Alur dan pengujian](docs/voad_1_4_56.md). Baca [prioritas hijau](todo.md#prioritas-hijau-v1456). Pertahankan seleksi per rentang di query_branches, validasi draf sebelum Apply, privilege langsung dan zona waktu Scheduler. Tes XE memakai kontainer sekali pakai. Bukti DFM dan pengujian Toad interaktif terpisah.

> **v1.4.55** — Tag b56ca71 dan [paket rilis](docs/voad_1_4_55.md#distribusi) terverifikasi. Jangan ulangi rilis. [Query Builder](docs/voad_1_4_55.md) memakai dua model. Pemetaan tabel hanya jika prioritas boolean tetap sama. Gunakan perancang blok untuk CTE dan ekspresi Oracle kompleks. Pertahankan rentang teks, draf atomik, alias, konteks query dan hasil di koneksi asal. Jalankan tes blocks termasuk submodul tools. Perbandingan runtime Toad Windows tetap terbuka.

> **v1.4.54** — Tag f35302e dan [paket rilis](docs/voad_1_4_54.md#distribusi) terverifikasi. Jangan ulangi rilis. [Perubahan dan batas pengujian](docs/voad_1_4_54.md). Query Builder memakai impor terbatas per blok. Pertahankan SQL sumber jika konversi tidak aman. Periksa hak langsung dan role secara terpisah di Space Manager. Tiga rasio internal Locks dan Waits tersimpan. Hasil Verify tunduk pada ID dokumen, revisi permintaan dan teks awal. Lanjutkan dari [checklist](todo.md).

> **v1.4.53** — Tag de0c84b dan [paket rilis](docs/voad_1_4_53.md#distribusi) terverifikasi. Jangan ulangi rilis. Semua ikon harus berasal dari [model Blender VOAD](docs/voad_1_4_53.md), termasuk desktop. Instruksi lama terkait pemakaian gambar Toad telah diganti. Gunakan DFM untuk pemetaan fungsi saja. [Katalog](src/voad_icons.rs), [aksi Database](docs/voad_icon_routes.tsv) dan [checklist](todo.md). Pertahankan tema polos terang dan gelap. Uji tampilan shell Windows secara terpisah.

> **v1.4.52** — Tag a0d9a5b terverifikasi. Jangan ulangi rilis. [Verifikasi paket dan CI](docs/voad_1_4_52.md#distribusi). [Lima alat Database](docs/voad_1_4_52.md), [12 form](docs/toad_database_52.tsv) dan [prioritas tersisa](todo.md). Query Builder menyimpan ekspresi berdasarkan instans tabel. ER memakai margin mm dan catatan lokal. Space Manager menjalankan izin dari koneksi administrator terpisah, mengevaluasi jadwal sebelum mengganti job. Database Browser memerlukan CDB root dan otorisasi sesuai operasi. XE satu instance menolak snapshot dengan ORA-12754. Pencarian optimizer memakai EXPLAIN PLAN sebelum benchmark opsional. Tes oracle_*52 dibatasi ke fixture XE sementara port 11548. Jangan jalankan pada koneksi pengguna.

> **v1.4.51** — Tag 1dcea28 terverifikasi. Jangan ulangi rilis. [Desktop Query Builder](docs/voad_1_4_51.md) mengikuti TFMQUERYBUILDER. Empat panel tanpa floating, ukuran relatif dan tab saat sempit. Simpan tata letak lokal melalui Desktop, desain SQL melalui Design. Uji oracle_docking51 memakai VOAD_QA sementara. Jangan memulihkan eksekusi atau hasil bersamaan dengan desktop. Lanjutkan dari [backlog](todo.md) untuk desain ekspresi grafis lintas skema dan pembandingan langsung di Windows.

> **v1.4.50** — Tag 2591289 terverifikasi. Jangan ulangi rilis. [Sepuluh alat Database](docs/voad_1_4_50.md), [17 form](docs/toad_database_50.tsv) dan [daftar aktif](todo.md). Gunakan koneksi pemilik di database dan PDB yang sama untuk Space Manager. Jangan alihkan shrink dari sesi asal. Uji di XE sementara. Query Builder memiliki kartu terpisah untuk self-join serta editor klausa berbasis rentang sumber. ER menyimpan model lokal terpisah dari layout lama. Reproduksi multi-instance, printer fisik, Quest dan Toad 14 Windows masih diperlukan. Jangan menyamakan pemetaan DFM dengan verifikasi runtime.

> **v1.4.49** — Tag 014269f terverifikasi. Jangan ulangi rilis. Pertahankan runner distribusi Ubuntu 24.04 untuk glibc 2.39. [Implementasi Space Manager](docs/voad_1_4_49.md), [268 node DFM](docs/toad_space_manager_49.tsv) dan [checklist](todo.md). Gunakan XE sementara. Skema login memiliki VOAD_SM_HISTORY dan VOAD_SM_COLLECT. Jangan menerapkan shrink pada data pengguna untuk menguji. Jangan replay DDL setelah gangguan. Pembedaan SQL sumber dan desain visual wajib dipertahankan. Paritas alat Quest dan runtime Windows belum dapat disimpulkan dari tes XE.

> **v1.4.48** — Tag 803d047 terverifikasi. Jangan ulangi rilis. Biner Linux membutuhkan glibc 2.43. [Sepuluh alat Database](docs/voad_1_4_48.md), [1.518 node DFM](docs/toad_database_48.tsv) dan [pekerjaan terbuka](todo.md). XE menguji 22 bagian Browser, 16 pemeriksaan, TEMPFILE, BIGFILE dan enam operasi query. Jangan uji PDB pada sistem pengguna. Pisahkan validasi PDB dari eksekusi di root. XML plan khusus VOAD. Sampel 500 baris tidak membuktikan ekuivalensi. Audit1–3 masih terbuka. Lanjutkan dengan Toad 14 di Windows dan instalasi Quest berlisensi.

> **v1.4.47** — Tag 6e62828 terverifikasi. Jangan ulangi rilis. Prioritas pengguna adalah [sepuluh aksi Database](docs/voad_1_4_47.md). Lihat [checklist](todo.md) dan status partial di inventaris. Pisahkan bukti XE, egui, Windows dan produk Quest. Optimizer kini berupa MDI per koneksi. Query Builder dan ER memakai katalog tersendiri. Spool layar dan file terpisah. Jangan menyamakan estimasi biaya dengan waktu eksekusi.

> **v1.4.46** — Tag 1e7e76d terverifikasi. Jangan ulangi rilis. [Cakupan dan uji](docs/voad_1_4_46.md), [matriks 55 tipe](docs/schema_dialogs_1_4_46.tsv) dan [pekerjaan terbuka](todo.md#implementasi-v1446). Jalur parameter dan konfirmasi Drop ada pada semua tipe. Uji XE tidak membuktikan EUS, Tuning Pack, Resource Manager atau RAC lintas instance. QPS 5.439 dan sepuluh form RHS Toad tetap terbuka. Pengukuran 200 ms ditunda.

> **v1.4.45** — Tag baa1b09 terverifikasi. Jangan ulangi rilis. [Create, impor dan Clone](docs/voad_1_4_45.md), [matriks 55 tipe](docs/schema_dialogs_1_4_45.tsv). SB1 masih terbuka. 55 jalur Create atau impor, 39 perubahan berparameter, 52 konfirmasi Drop atau Remove. Clone grant langsung memakai batch terpisah. Jangan replay setelah kegagalan parsial. Global dan Resource Plan ditolak XE dengan ORA-00439. SQL Profile memerlukan lisensi. Lihat todo.md untuk batas dan prioritas.

> **v1.4.44** — Tag 0f37071 terverifikasi. Jangan ulangi rilis. [Akun dan dialog Schema Browser](docs/voad_1_4_44.md), [matriks 55 tipe](docs/schema_dialogs_1_4_44.tsv). SB1 masih terbuka. Create 44, perubahan berparameter 39, Drop 48. Clone settings hanya menyalin profil dan tablespace. Prioritaskan fitur, tunda optimasi. Lihat todo.md sebelum mengedit.

> **v1.4.43** — Tag 13cac1a terverifikasi. Jangan ulangi rilis. [Schema Browser](docs/voad_1_4_43.md) dan [matriks 55 tipe](docs/schema_dialogs_1_4_43.tsv). Fokus fitur SB1, performa ditunda. Jangan ulangi batch DDL setelah gagal. Hak Java Class memakai nama tanpa awalan dan perlu filter TYPE. Gunakan XE Full dengan JAVAVM VALID. [Role berbagi TfrmUserObject](docs/toad_schema_resolution.tsv), sepuluh tipe lain belum punya bukti form RHS khusus. Lanjutkan dari todo.md. Kesetaraan QPS 5.439 tetap terbuka.

> **v1.4.42** — Tag f5af13d terverifikasi. Jangan ulangi rilis. [Pemilih jamak dan draf privilege](docs/voad_1_4_42.md). Arahan terbaru memprioritaskan fitur dan menunda optimasi. Lanjutkan SB1. Pertahankan draf per tab dan batas reset per objek. Done hanya menutup menu.

> **v1.4.41** — Tag b32608b terverifikasi. Jangan ulangi rilis. Selanjutnya profilkan regresi Columns 1.322 → 1.856 ms dan perbaiki menu pilihan yang menutup setelah tiap centang. [Kolom, penerima jamak dan persiapan TABLE_KEYS](docs/voad_1_4_41.md). Persiapan melalui editor_catalog boleh gagal. Jangan tampilkan data sesi katalog, selalu baca ulang saat klik. REVOKE Oracle mencakup seluruh objek. Jangan ubah pilihan kolom menjadi pencabutan menyeluruh secara otomatis.

> **v1.4.40** — Tag c4800c6 terverifikasi. Jangan ulangi rilis. [Schema Browser](docs/voad_1_4_40.md) dan [matriks aksi untuk 55 tipe](docs/schema_actions_1_4_40.tsv). Pertahankan pemisahan jalur Constraints pertama, kursor TABLE_KEYS setelah Referential, LONG 11g dan pembatasan per koneksi. Grant dan Revoke ada di src/native_ui/schema_privileges.rs. Uji XE 21c mencakup 21 dari 24 tipe dengan Grants. Java butuh JVM Oracle. Median grid Linux setelah reset shared pool untuk Synonyms 145 ms, Referential 1.199 ms dan Constraints setelahnya 54 ms. Constraints dibuka pertama 723 ms pada satu sampel. Jangan tutup SB1 atau Perf1 berdasarkan jumlah kueri atau form.

> **v1.4.39** — [Metadata saat tab dibuka](docs/voad_1_4_39.md). Tag deb2466 terverifikasi. Jangan ulangi rilis. Synonyms, Referential dan Constraints memakai lazy_grid untuk Schema Browser. Jaga get_object_detail lengkap, pemakaian bersama Describe dan penolakan hasil lama berdasarkan sesi, objek dan halaman.

> **v1.4.38** — [Pencarian detail dan biaya metadata](docs/voad_1_4_38.md). Tag 1053e97 terverifikasi. Jangan ulangi rilis. Pertahankan pemisahan Selection::Detail dan List. Selanjutnya periksa Synonyms saat cache terisi serta Referential dan Constraints pada pembacaan pertama. Verifikasi Windows interaktif tetap terbuka.

> **v1.4.37** — [Script sesuai permintaan](docs/voad_1_4_37.md). Tag 6ca149a terverifikasi. Jangan ulangi rilis. Schema Browser memakai get_browser_detail. Pertahankan get_object_detail lengkap untuk pemanggil lain. XE mengonfirmasi 0 → 1 → 1 panggilan GET_DDL. Periksa biaya metadata lain secara terpisah.

> **v1.4.36** — [Schema Browser](docs/voad_1_4_36.md). Tag 5b889b9 terverifikasi. Jangan ulangi rilis. Lihat src/db/oracle_thin/schema.rs dan src/db/schema_catalog.rs. Sepuluh tes XE 21c lulus. Jangan menyamakan daftar tab dengan kesetaraan aksi. Role tidak boleh mengubah schema ke SYS.

> **v1.4.35** — [Session Browser](docs/voad_1_4_35.md). Rilis 7361c24 terverifikasi. Jangan ulangi tag. Lulus 429 tes reguler Linux, empat tes XE 21c dan 51 tes otomatis Windows. Long Ops memakai grid bersama. Jaga seleksi SQL dengan SessionKey dan nomor permintaan. Uji SQL aktif, SQL sebelumnya dan balasan kosong terlambat sebelum mengubah refresh.

> **v1.4.34** — [Perbaikan login](docs/voad_1_4_34.md). Tag 4715bf2 terverifikasi. Jangan ulangi rilis. Paket Linux lulus Test, Connect dan F9 pada XE 21c. Ukuran AUTH_SESSKEY dan jenis verifier harus ditangani terpisah. Uji XE 21c dengan akun 11G saja dan akun 11G/12C. Jangan mencatat isi tantangan, kredensial atau pesan mentah ke login.log.

> **v1.4.33** — [User dan System Privileges](docs/voad_1_4_33.md). Rilis 1daf2bc terverifikasi. Jangan ulangi tag. Lulus 426 tes Linux, 49 tes otomatis Windows dan enam tes XE 21c. Gunakan identitas SESSION_USER untuk memilih USER_* atau DBA_*. Uji hak langsung, warisan melalui role, data kosong, akses lintas akun dan Script tersamarkan. Lanjutkan Role dan alur yang masih terbuka di [todo](todo.md).

> **v1.4.32** — [Latar polos dan Schema Browser](docs/voad_1_4_32.md). Rilis 11b35aa terverifikasi, jangan ulangi tag. Lulus 426 tes reguler Linux, 49 tes otomatis Windows dan lima tes XE terpisah. Pertahankan warna polos tanpa gambar latar pada semua tema sesuai arahan pengguna. Attribute Dimension dibuka pada Info, Analytic View pada Columns. Gunakan ALL_ANALYTIC_VIEW_COLUMNS. Sisa kontrol dan pengujian di [todo](todo.md).

> **v1.4.31** — [Schema Browser](docs/voad_1_4_31.md). Rilis 369ab66 terverifikasi, jangan ulangi tag. Lulus 424 tes reguler Linux, 47 tes otomatis Windows serta empat tes XE 21c. Hierarchy memakai ALL_HIER_COLUMNS dan Data aktif. GET_DDL untuk Rule memakai PROCOBJ, XML Schema memakai XMLSCHEMA dengan URL. Lanjutkan Attribute Dimension, Analytic View dan kontrol khusus sesuai [todo](todo.md).

> **v1.4.30** — [Schema Browser](docs/voad_1_4_30.md). Rilis 71210fe terverifikasi. Lulus 422 tes Linux, 45 tes otomatis Windows dan empat tes XE 21c terpisah. Jangan ulangi tag. Prioritas SB1. Program punya lima tab baca dan uji XE 21c. Cancel membuang hasil, pembacaan aktif tetap diselesaikan. Lanjutkan Hierarchy, Rule, XML Schema dan akses terbatas di [todo](todo.md).

> Rilis terverifikasi [v1.4.29](docs/voad_1_4_29.md) di 4c7736b dan [v1.4.28](docs/voad_1_4_28.md) di ec27318. Jangan ulangi tag. Di v1.4.29 lulus 421 tes reguler Linux, 38 otomatis Windows dan sembilan tes XE 21c terpisah. Periksa waktu tunggu detail tabel serta jaga pemisahan hasil Inspect saat pindah koneksi.

> **v1.4.29** — [Schema Browser](docs/voad_1_4_29.md) dan [matriks](docs/toad_schema_tabs.tsv). Inspect memakai schema_actions, sedangkan klik biasa memakai get_object_detail. Uji oracle_inspect_catalog_result_shapes_and_table_key di XE 21c. Tujuh query berisi data, 105 kosong. Pilih kolom eksplisit di ALL_CONSTRAINTS, ALL_SCHEDULER_PROGRAM_ARGS, ALL_RULES dan ALL_XML_SCHEMAS. Pakai HIER_NAME untuk ALL_HIERARCHIES. Jangan menyimpulkan 55 tipe tuntas. Lanjutkan [todo](todo.md) tanpa melanjutkan pekerjaan 11g.

> **v1.4.28** — [Checklist](todo.md), [Session Browser](docs/session_browser.md) dan [Editor](docs/editor.md). Arahan aktif menghentikan pekerjaan 11g. Dahulukan pemisah Locks dan Waits utama, detail Locks, child cursor, Windows interaktif untuk Q1–Q6 dan kedua jalur detail Schema Browser. QPS 5.439 masih terbuka. Bedakan detail Waits di Sessions dari halaman utama Waits. Untuk koneksi putus gunakan klasifikasi session_lost sebelum pesan diubah menjadi teks. Pertahankan Fetch dan jumlah baris bila hasil parsial sudah diterima.

> [Bukti v1.4.27](docs/voad_1_4_27.md) · [da5f0d4](https://github.com/rafaelvitoadrian/voad/commit/da5f0d44648151086a88079255cb20a65c3278d5). Lulus 416 tes aplikasi, 313 tes driver, 34 tes otomatis Windows, CI dan Release. Paket, tanda tangan dan ClamAV diperiksa. Uji paket Linux dan XE 11g mencakup login, F9, Session Browser, F5, F6 dan kembali ke grid. Q5 lolos uji balasan hilang maupun tertahan pada 11g. Stop untuk query CPU lewat port Docker serta DDL 11g masih terbuka. Jangan ulangi rilis ini.

> **v1.4.27** — [Checklist](todo.md) dan [Session Browser](docs/session_browser.md). Di XE 11g gunakan CON_ID 0, identitas lengkap dan satu cursor per grid. Pertahankan perbedaan Stop di Editor, pembatalan refresh dan Cancel SQL terhadap sesi lain. Jangan mengganti Cancel SQL dengan Kill. Verifikasi Stop lewat koneksi langsung dan melalui perantara secara terpisah. Pekerjaan berikutnya mencakup Windows interaktif, 11.2.0.4, RAC dan QPS 5.439.

> [Bukti v1.4.26](docs/voad_1_4_26.md) · [b597711](https://github.com/rafaelvitoadrian/voad/commit/b597711210e38747d1d55fe3812c87b5b69062fb). CI, Windows, paket bertanda tangan, ClamAV dan checksum sudah diperiksa. Uji paket Linux membuka Editor lewat Direct ke XE 11.2 dan menjalankan F9. Jangan ulangi rilis ini.

> **v1.4.26** — [Database Login](docs/database_login.md) dan [checklist](todo.md). Timeout 15 detik meliputi resolusi sampai sesi siap. Jangan pindahkan simpan profil dan publikasi sesi ke worker yang bisa kedaluwarsa. Log portable ada di `voad-data/logs/login.log`. XE 11.2.0.2.0 memakai protokol 314 dan TTC 6. Periksa juga ukuran potongan, format eksekusi serta kode error pendek saat mengubah driver. Uji SID memakai `oracle_11g_login_sid_query_error_chunks_and_rollback`. Katalog khusus 12c+, Stop pada query berat di 11g, Windows interaktif dan QPS 5.439 masih terbuka.

> [Bukti v1.4.25](docs/voad_1_4_25.md) · [518d44e](https://github.com/rafaelvitoadrian/voad/commit/518d44e507abc3a95bccd11abe963fb2f0c27ad5). Lulus 411 tes reguler, sembilan tes XE dan 34 tes Windows. CI, Release, checksum, tanda tangan, timestamp, impor DLL dan ClamAV terverifikasi. Jangan ulangi rilis ini. Prioritas Q3 agar peringatan transaksi langsung terbaca pada 680 × 480. Periksa Instance Name tersembunyi saat berganti dari HR sandbox ke Direct.

> **v1.4.25** — [Checklist](todo.md). Q5 menangani soket yang diam. Di bawah kunci sesi, hentikan penantian 15 detik sesudah Stop dan batasi konfirmasi COMMIT/ROLLBACK 60 detik sejak pemanggilan. Lepaskan operasi sebelum membuang transport tanpa logoff. Jangan ulangi transaksi yang belum terkonfirmasi. Uji XE dengan relay lokal di `oracle_editor_silent_reply_ends_wait_and_closes_transport`. Lanjutkan verifikasi Windows interaktif dan DPI, tab adaptif, RAC serta QPS 5.439.

> [Bukti v1.4.24](docs/voad_1_4_24.md) · [b844cd0](https://github.com/rafaelvitoadrian/voad/commit/b844cd03368cf12e2d02f086a709a40eb15db150). Lulus 408 tes reguler, delapan tes XE dan 34 tes otomatis Windows. CI, Release, checksum, tanda tangan, timestamp, impor DLL dan ClamAV terverifikasi. Jangan ulangi rilis ini.

> **v1.4.24** — [Checklist](todo.md). Gunakan status Fetch untuk kegagalan setelah halaman pertama. Grid parsial hanya-baca, pembatalan terpisah dari error. F5 dan batch harus berhenti jika sesi terputus. Jika balasan COMMIT hilang, periksa database melalui koneksi baru. Session Browser menahan teks selama F6 untuk target yang sama dan menggabungkan F5 identik. Uji XE memakai loopback, tabel sekali pakai dan koneksi monitor terisolasi. Lanjutkan uji jaringan diam, input Windows fisik, RAC dan QPS 5.439.

> [Bukti v1.4.23](docs/voad_1_4_23.md) · [f69a67a](https://github.com/rafaelvitoadrian/voad/commit/f69a67a8cdd518c446e83f7eb95f3238f7d1451c). Lulus 406 tes reguler, tujuh tes XE dan 32 tes otomatis Windows. CI, Release, checksum, tanda tangan, timestamp, impor DLL dan ClamAV terverifikasi. Jangan ulangi rilis ini.

> **v1.4.23** — [Checklist aktif](todo.md). Panel atas dan bawah memakai ukuran terpisah di jendela pendek. Gunakan `theme::pick_tab` untuk pencarian dan pertahankan ID saat memfilter. Jangan ulangi operasi tulis setelah balasan Oracle hilang. Pesan “Transaction outcome unknown” berarti sambung ulang secara manual dan periksa dampak di database sebelum mencoba lagi. Uji XE dengan relay lokal dan tabel sekali pakai ada di `oracle_editor_lost_write_reply_never_replays_or_resolves_on_another_session`. Lanjutkan uji Windows interaktif, DPI, refresh saat resize, putus ketika fetch dan QPS 5.439.

> **v1.4.22** — Panel atas menggunakan tinggi kontrol dan jarak tema untuk menyisakan ruang jumlah baris. Tes 60 kasus memeriksa batas teks lengkap, isi grid, kursor dan fokus. Lanjutkan [todo.md](todo.md) dengan uji jendela Windows nyata, DPI dan transaksi saat putus jaringan.

> [Bukti v1.4.22](docs/voad_1_4_22.md) · [8df69af](https://github.com/rafaelvitoadrian/voad/commit/8df69afb50748d4ed677a295f4b9a48f0b969380). Lulus CI, rilis, 403 tes reguler dan 19 tes Windows. Lima checksum, tanda tangan, timestamp, impor sistem dan ClamAV terverifikasi. Periksa E1 untuk rasio panel atas pada 680 × 480. Jangan ulangi rilis ini.

> [Hasil v1.4.21](docs/voad_1_4_21.md) · [a5367d2](https://github.com/rafaelvitoadrian/voad/commit/a5367d2feee2e5af90a22634bd999c948575bffa). CI, Release, lima checksum, dua tanda tangan, timestamp, ClamAV dan impor DLL terverifikasi. Lulus 403 tes reguler, tujuh tes XE dan 19 tes otomatis Windows. Jangan ulangi rilis ini.

> **v1.4.21** — Lanjutkan [Q1–Q6](todo.md) dari matriks 60 kasus, uji dua koneksi dengan lock dan pengujian seleksi Unicode. Posisi parse Oracle pada SQL yang dikirim memakai byte UTF-8. Jangan terapkan offset dari fetch atau SQL internal ke worksheet. Di XE, Esc saat UPDATE menunggu lock dapat terlambat. Tahan dialog sampai hasil diterima. Jika UPDATE selesai, periksa transaksi. Jangan otomatis menjalankan ulang DML atau menganggap rollback terjadi. Uji fisik Windows, jaringan putus, replay workspace dan QPS 5.439 masih terbuka.

> **v1.4.20** — [Pekerjaan berikutnya](todo.md). Uji Windows interaktif untuk F9, Esc dan dock 680 × 480. SELECT sandbox kini membaca per halaman dan dapat dibatalkan saat agregasi. Status berjalan tidak menggeser worksheet. Session Browser menghemat ruang, menyimpan tabel per snapshot dan diuji terhadap SID yang digunakan ulang. Uji lebih lanjut untuk reconnect, RAC, DPI dan QPS 5.439 masih diperlukan.

> [Hasil rilis v1.4.20](docs/voad_1_4_20.md) · [0ad0bb5](https://github.com/rafaelvitoadrian/voad/commit/0ad0bb526fb49785130381e230040b98560c21df) · [Windows](https://github.com/rafaelvitoadrian/voad/actions/runs/49140691906). CI, rilis, lima checksum, dua tanda tangan, timestamp dan DLL terverifikasi. Lulus 398 tes reguler, 21 opt-in selama pengembangan dan 12 tes sintetis di Windows. Dalam 52 sampel paket Linux, Esc menutup dialog dalam 78,35 ms dan worksheet kedua menampilkan hasil dalam 50,63 ms. Untuk fixture utPLSQL, sisipkan baris kosong setelah anotasi suite dengan SQLBLANKLINES ON dan bangun ulang cache anotasi. Jangan ulangi rilis ini.

> **v1.4.19** — Mulai dari [todo.md](todo.md). Uji perilaku di Windows untuk Q1–Q6, L1–L3 dan S1–S3. Editor kini membuka panel pemilik dan memisahkan diagnostik F9. Status dipisah per jendela. Session Browser memiliki pengaturan sisi, rasio dan nama tab. Bandingkan dengan [analisis Toad.exe](docs/toad_rea_flow.md), [indeks event](docs/toad_rea_handlers.tsv) dan [audit arsitektur](docs/toad_architecture.md). QPS 5.439 tetap terbuka.

> [Laporan dan sampel v1.4.19](docs/voad_1_4_19.md) · [d90d86e](https://github.com/rafaelvitoadrian/voad/commit/d90d86e2a6b34c474cc7859289b611630e6449f4). CI dan Release berhasil. Lima checksum, tanda tangan self-signed, timestamp dan impor sistem terverifikasi. 391 tes reguler dan 12 opt-in XE lulus selama pengembangan. Maksimum 67,48 ms pada 29 sampel paket Linux. Prioritas lanjutan meliputi dock bawah 680 × 480, pembatalan agregat sandbox, status saat reconnect dan uji Windows. Jangan ulangi rilis ini.

> **Purpose**: Single source of truth containing everything done so far, every bug found & fixed, user preferences, real Oracle testing evidence, extracted Toad 14.0 assets/references (also uploaded to Google Drive folder `Toad`), and the exact next task to execute.

---

## 1. Project Identity & User Preferences
- **Repo**: `https://github.com/rafaelvitoadrian/voad` (public, branch `main`, version `v1.4.35`)
- **Goal**: 100% feature & visual parity with **Toad for Oracle 2020 R2 (14.0.75.662 x64)** in **100% Pure Native Rust Desktop** (`eframe` / `egui` / `glow`).
- **User Rights**: User explicitly stated they have full rights & authorization to replicate Toad including its visual theme and icon assets.
- **Hard Architecture Requirements**:
  - **100% Pure Native Rust Desktop** (`eframe 0.38` + `egui 0.38` + `glow`).
  - **ZERO WebView** (no `wry`, no `tao`, no Edge/WebView2, no Chromium, no HTML/CSS/JS).
  - **ZERO TCP Ports** (no `axum`, no `localhost:7878`, no HTTP server).
  - **ZERO External DLLs on Windows** (`x86_64-pc-windows-gnu` imports ONLY standard Windows system DLLs: `kernel32`, `user32`, `gdi32`, `opengl32`, `shell32`, `ole32`, `ws2_32`, etc.) so `voad-vX.Y.Z-windows-x64-portable.exe` works as a **single standalone `.exe`**.
  - **ZERO Raw JSON in UI**: Every menu/tab must render proper native Toad Data Grids, Key-Value property grids, or code editors — never `serde_json::to_string_pretty`.
- **User Workflow Preferences**:
  - **Full fidelity requirement**: The user requires matching Toad icons, control appearance/layout and complete usage flows, including edit and all other actions available in the reference. Use original icon mappings and verify Add/Edit/Apply/Save/Delete/Cancel, dialogs, menus and conditional states where applicable. Existing read-only output, a tab or a SQL preview does not mean the full feature is implemented. The canonical SKILL.md contains these requirements; explicit user-directed theme exceptions do not authorize changes to icons or functionality.
  - **Required skill**: Read [SKILL.md](SKILL.md) at the start of every VOAD request and before implementation; check its latest GitHub version when available without overwriting local work. The user requires studying DFM and actual Toad workflows, using the correct MDI/dialog structure, and executing features in their own tools. A route, floating shell or SQL template requiring execution in Editor is not completion. AGENTS.md makes this reading mandatory; `.agents/skills/voad-toad-dfm/SKILL.md` is the discoverable entrypoint.
  - **Default**: Always **commit, push `main`, tag (`vX.Y.Z`), and let GitHub Actions publish the Release** once tests & build pass.
  - **Language**: Reply in **Indonesian**, concise and direct.
  - **Quality Bar**: Never deliver half-baked ("asal jadi") UI shells — implement full Toad functionality for every module AND write both **positive and negative unit tests**.

---

## 2. Real User Environment & Live Oracle Findings
- User tests Windows `.exe` (both Portable & Installed) against a **real Oracle 23.26 database**: `VITO@192.168.100.106:1521/TOBA`.
- Confirmed in user's Toad Session Browser screenshot: `VOAD-V1.2.0-WINDOWS-X64-PORTABLE.EXE` connects live to `VITO@192.168.100.106:1521/TOBA`!
- **Critical Bugs Found & Fixed in `src/db/oracle_thin.rs`**:
  1. **`v$version` non-DBA drop on connect**: `oracle-rs 0.1.7` closes the TCP socket when Oracle sends a Marker Reset after `ORA-00942` (e.g. non-DBA user `VITO` querying `v$version`). Fixed by reading version from `conn.server_info().await` during handshake (no `v$version` query on connect) and querying `SYS_CONTEXT('USERENV', 'INSTANCE_NAME') FROM DUAL`.
  2. **Dead socket stuck on `connection closed unexpectedly`**: Added `OracleConnectParams` + `reconnect_locked()` auto-reconnect in `OracleThinBackend` so any dropped/reset socket automatically reconnects (and retries once if the socket was stale before the query).
  3. **`OracleDate { year: 2026, month: 10, day: 29, hour: 18, minute: 9, second: 26 }` debug dump**: Fixed in `oracle_thin.rs` via `format_oracle_date()` -> `YYYY-MM-DD HH:MM:SS` and `format_oracle_timestamp()` -> `YYYY-MM-DD HH:MM:SS[.ffffff] [±HH:MM]`.
  4. **Session Browser & Tablespaces live Oracle queries (just upgraded in `oracle_thin.rs`)**:
     - `get_sessions`: now queries `v$session` (with `preset:active`, `preset:user`, `preset:wait_lock`, `preset:toad` + text search), `v$lock` (human-readable lock modes `Row-S`/`Row-X`/`Share`/`Exclusive`), `v$transaction JOIN v$rollname` (`rbs_usage`), and `v$session_wait` (`waits`).
     - `get_session_detail(sid)`: now queries ALL 11 Toad detail tabs (`session_kv`, `process_kv`, `io` from `v$sess_io`, `waits` from `v$session_event`, `current_statement` from `v$sql`, `open_cursors` from `v$open_cursor`, `access` from `v$access`, `locks` from `v$lock`, `rbs_usage` from `v$transaction`, `long_ops` from `v$session_longops`, `statistics` from `v$sesstat JOIN v$statname`).
     - `session_action`: supports `kill`, `disconnect`, `cancel_sql`, `trace_on` (`DBMS_MONITOR.SESSION_TRACE_ENABLE`), `trace_off` (`DBMS_MONITOR.SESSION_TRACE_DISABLE`).
     - `get_tablespaces`: now queries ALL 5 Toad tabs (`space` with computed `TOTAL_MB`, `USED_MB`, `FREE_MB`, `PCT_USED` + `USER_TABLESPACES` fallback for non-DBA users; `files` from `dba_data_files`; `objects` from `dba_segments`; `free_space` from `dba_free_space`; `io_stats` from `v$filestat JOIN v$datafile`).

---

## 3. Release History & Current Codebase Layout
- `v1.4.17`: Closed Editor behavior/display/lexer/autosave-recovery checklist in `docs/toad_remaining_gaps.md` backed by 37/37 DFM controls (`TFRMOPTIONS.dfm` 22/22, `TFORMCONFIGURELEXERS.dfm` 10/10, `TFORMTOADEDITOR.dfm` 5/5) + 2 newly extracted Toad icons (`icon_119` Increase Indent, `icon_120` Decrease Indent; 85 indexed icons SHA-256 verified): Smart Tabs (`Spaces`/`Tab`/`Smart`, `tab_stops`, Auto Indent, `Tab`/`Shift+Tab` block indent/unindent, Smart Home/End), lossless PL/SQL/SQL Code Folding (4 Toad gutter styles + Fold All/Unfold All), Word Wrap (`Character`/`Whitespace`/`Word` + logical line numbers + `↩` wrap indicator), Autosave & Recovery (`editor_recovery.json` atomic persistence + Recovery banner/modal), Lexer/Styling configuration (`TFORMCONFIGURELEXERS` modal + Options -> Editor + Restore Defaults), and Whitespace (`·`/`→`), EOL (`¶`), Indentation Guides, and Right Edge (`None`/`Line`/`Background`). Verified with 374 passed tests (+6 new), 0 new Clippy/Windows warnings, Light/Graphite Dark + 680×480 checks, and Linux Xvfb launch.
- `v1.4.16`: Closed two Editor/Schema Browser gaps from `docs/toad_remaining_gaps.md` backed by `TFORMFINDDIALOG.dfm` (23/23), `TREPLACEFORM.dfm` (3/3), `TFRMOBJECTS.dfm` (25/25), and 12 newly extracted 16×16 Toad `TFRMBITMAPS` icons (83 indexed icons SHA-256 verified): (1) Full Toad Find/Replace (`src/native_ui/find_replace.rs` + `editor.rs`: regex + inline validation, whole words only, direction, origin, wrap around, display count, Stay on top, Replace with template vs literal, interactive Prompt on replace, Find All jump list, history dropdowns, Save/Load/Edit macro persistence); (2) Schema Browser (`src/native_ui/schema_browser_prefs.rs` + `schema_browser.rs`: 4 LHS styles Dropdown/TabbedSingle/TabbedMulti/TreeView, Saved Filters + Quick Filter history, Back/Forward/Browse Up navigation, isolated Refresh RHS, Clear all filters, F12 RHS visibility toggle, Configure LHS Object Types / RHS Tabs, Users to Load, Icon Legend, RHS grid filter, Data Clear Filter & row limit). Verified with 368 passed tests (+10 new), 0 new Clippy/Windows warnings, Light/Graphite Dark + 680×480 layout checks, and Linux Xvfb launch.
- `v1.4.12`: Corrected the Database tool presentation: 117 independent MDI tools (97 v1.4.11 workflows, six diagnostics and fourteen Create/Compare/Import/Export actions). Diagnostics refresh into their own grids, with DFM-based ASM/NLS/SGA pages. Per-tool state, close/cancel, request routing, workspace restore and password exclusion are tested. [Tool tab scope and evidence](docs/toad_tool_tabs.md).
- `v1.4.11`: DFM-derived Database menu with 130 action routes, 97 native database workflows, Editor SQL spooling and positive/negative coverage. Oracle XE validates object creation, catalog reads, parameter changes, privileges, audit, index monitoring, size estimates and a Data Pump export/import round trip. [Per-action scope and verification limits](docs/toad_database_menu.md). Licensed Oracle features and full Delphi dialog parity remain unverified.
- `v1.4.10`: Selection-aware SQL formatting in the Editor and Session Browser, TTC error details after marker reset, and the [Editor and Session Browser audit](docs/toad-editor-session-audit.md).
- `v1.4.9`: Live Compare, Team Coding, utPLSQL, Automation, metadata-driven query design, debugger shortcuts, Code Insight settings, Schema Browser actions and a Quest SQL Optimizer handoff. [Workflow verification](docs/workflow-parity.md).
- `v1.4.8`: Centralized native theme tokens, compact Results, typed worksheet controls, Highlight Snippet, SQL Recall navigation, bookmarks, Quick Describe, and a more context-aware Code Insight pick list. [Editor shortcut audit](docs/toad_editor_shortcuts.md).
- `v1.4.7`: Graphite Dark and Light themes, improved native Data Grid and SQL line numbers, and DFM-aligned typed worksheet tab creation.
- `v1.4.6`: Responsive Database Login, collapsible Editor Results, native context actions and a [DFM popup inventory](docs/toad_context_menus.md).
- `v1.4.5`: Shared native data grids across modules, Toad-style main and Editor split-button toolbars, workspace save and restore, and a [DFM toolbar inventory](docs/toad_toolbar.md).
- `v1.4.4`: Native Editor Data Grid paints only visible rows and columns, with Toad Classic header and row selector, keyboard navigation, cell copy, and existing Oracle fetch, exports, and row editing.
- `v1.4.3`: Login dialog spacing, fixed action button alignment and visible bulk transfer arrows.
- `v1.4.2`: Toad Login, Add/Edit Login Record and Add Login Records layouts, extracted Toad toolbar assets, encrypted password restoration on selection and restart, LDAP alias resolution, Oracle role authentication flags and XE login coverage. [Database Login](docs/database_login.md).
- `v1.0.0`: Initial Rust + Axum web UI + Portable/Installer/Signing/ClamAV CI/CD.
- `v1.1.0`: Portless `tao` + `wry` WebView (rejected by user because still WebView & needed `WebView2Loader.dll`).
- `v1.2.0`: **100% Pure Native Rust Desktop** (`eframe`/`egui`/`glow`), zero WebView, zero ports, zero external DLLs, `MAINICON` from `Toad.exe`, `oracle_thin.rs` auto-reconnect fix.
- `v1.2.1`: Batch 1 — Toad Classic flat theme (`#F3F3F3` chrome, `#FFFFFF` grids, `#0078D7` Toad Blue selection), **29 real 16×16 Toad icons** extracted from `Toad.exe` `TFRMBITMAPS` (with 1-bit transparency mask), zero raw JSON across all menus, sortable native Toad Data Grids, Jump Search (`Ctrl+J`).

- `v1.3.0` adds connection-specific MDI window state, the Session Browser controls, Editor keyboard and data-grid workflows, editable Schema Browser data, and Tablespaces DDL generation.

### Key Files
- `Cargo.toml`: `eframe 0.38` (`glow`, `default_fonts`, `clipboard`, `x11`, `wayland`), `egui_extras 0.38`, `image 0.25`, `oracle-rs 0.1.7`, `rusqlite 0.35`, `tokio 1`, `aes-gcm 0.10`, `clap 4`.
- `src/main.rs`: Native desktop entry (`#![windows_subsystem = "windows"]` on Windows release + `AttachConsole` for CLI `doctor`/`tnsping`/`exec`) + unit tests.
- `src/native_ui.rs` and `src/native_ui/`: Complete `eframe::App` GUI (uses `egui 0.38` `fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame)` and `egui::Panel::{top,bottom,left}` + `egui::CentralPanel::default().show(ui, ...)`).
- `src/toad_icons.rs`: 29 real Toad 16×16 PNG icons + `toad_logo.png` embedded via `include_bytes!`.
- `src/db/mod.rs`: `OracleBackend` trait + `SessionManager`.
- `src/db/oracle_thin.rs`: Pure-Rust Oracle Thin driver backend (`oracle-rs`) with auto-reconnect, `OracleDate`/`OracleTimestamp` formatting, and live `V$`/`DBA_*` queries.
- `src/db/sandbox.rs`: Built-in SQLite Oracle-compatible `ORCL_SANDBOX` (`HR`/`SCOTT`, 55 object types).
- `src/sql_engine.rs`: SQL comment stripper, statement splitter, SQL formatter, case transform, `make_code`/`strip_code`, bind variable extractor, Navigator AST builder, Rule Universe Code Analysis (McCabe/Halstead/MI).
- `src/store.rs`: Local SQLite store (`connections` with AES-GCM password encryption, `sql_recall`, `spool`, `snippets`, `options`, `health_runs`, `workspaces`, `favorites`).
- `src/tns.rs`: `tnsnames.ora` / `sqlnet.ora` / `ldap.ora` parser/editor + real TCP `tnsping`.
- `src/paths.rs`: Portable (`--portable`, `VOAD_PORTABLE=1`, `voad.portable`, or `*portable*.exe` -> `./voad-data`) vs Installed (`%APPDATA%\Voad` / `~/.voad`).
- `assets/windows/`: `voad.ico` (real Toad `MAINICON`), `voad.rc` (PE `VS_VERSION_INFO`), `voad.manifest` (`asInvoker`, Win10/11, PerMonitorV2).
- `assets/toad/`: `toad_main.ico`, `toad_logo.png`, `terd_{key,fk,index}.ico`, `icons/*.png` (29 real Toad 16×16 icons).
- `installer/windows/voad.nsi`, `scripts/package-windows-release.sh`, `.github/workflows/{ci,release}.yml`.
- `docs/toad_reverse_engineering_spec.md`, `docs/voad_vs_toad_gap_analysis.md`.

---

## 4. Extracted Toad 14.0 Reference Material (Google Drive `Toad` Folder)
- **Google Drive Folder `Toad`**: ID `1jk7RhwstQWHjLnxc1Sqi11mypD8P90aQ`
- Original installer: `Toad_for_Oracle_2020R2_x64_Full.exe` (file ID `137f1kYyWnfBawqWqVshbcrPauurZmkNZ`)
- **Uploaded Reference Bundle in Drive `Toad/Voad_Extracted_References`** (`https://drive.google.com/drive/folders/1_U5n5HUGGfj0Hei30uzCFG_QjgCn2iUk`):
  - `MEMORY.md` & `AGENTS.md` — full engineering memory & agent rules.
  - `toad_reverse_engineering_spec.md` — full reverse-engineered Toad 14.0 architecture, active tabs, menus, login flow, DFM analysis.
  - `voad_vs_toad_gap_analysis.md` — module-by-module VOAD vs TOAD 14.0 gap matrix.
  - `dfm_parser.py` — Delphi `TPF0` DFM binary parser used on the 1,085 Toad forms.
  - `rea_desktop_evidence.json` — REA PE/desktop evidence record.
  - `toad_1085_dfms.tar.gz` (2.7 MB) — **ALL 1,085 extracted Delphi `TPF0` DFM forms** from `Toad.exe`.
  - `toad_client_files.tar.gz` (1.6 MB) — **ALL Toad `ClientFiles/`** (`RuleSets/`, `ScriptMgr/`, `unixjobs/`, `User Files/`).
  - `toad_all_945_icons.tar.gz` (296 KB) — **ALL 945 transparent 16×16 PNG icons** from `TFRMBITMAPS` + `action_image_index_map.json` (170 `TAction -> ImageIndex` mappings).
  - `toad_reference_pack.tar.gz` (7.9 MB) — `RuleUniverse.xml`, `DatabaseProbe.txt`, `data_gen*.pk*`, `utPLSQL/`, `docs/`, and the 29 curated toolbar icons.

---

## 5. Voad v1.3.0

- Each `session_id` owns a `ConnectionWorkspace`. A successful login creates `Editor 1`. Window tabs carry the connection's SQL, grid and browser state. Background results use the originating session and editor or request ID.
- Session Browser has four main tabs, eleven detail tabs, timed refresh, fetch control, presets and search. The current SQL can be formatted, copied, explained, or sent to an editor. The action bar supports Kill, Disconnect, Cancel SQL, and trace ON/OFF.
- Editor keyboard shortcuts cover execution, explain, describe, SQL Recall, formatting, case conversion, search and replace, line navigation, autocomplete, named SQL, new editor and fullscreen. SQLite stores snippets and named SQL. Grid exports support CSV, JSON, and INSERT statements, with a native long-text viewer for CLOBs.
- Schema Browser queries 55 categories and exposes persistent favorites, invalid-object compilation, confirmed Drop and Truncate, and WHERE-filtered data. Update and Delete identify a row by its complete primary key. Oracle edits remain part of the connection's transaction.
- Tablespaces renders the five storage views, including temporary files and the current user's metadata fallback. Resize and Add Datafile generate SQL for an Editor tab.
- Verification includes positive and negative unit tests, egui shortcut and workspace tests, and a live Oracle XE 21c smoke test covering the Thin driver, CLOBs, catalog categories, composite keys, trace and storage queries.

## 6. Voad v1.3.1

- Session Browser groups Oracle sessions and parallel workers by program, user, instance and other columns. Custom filters and layout preferences persist locally. The four top tabs and eleven detail tabs use Oracle dynamic performance views. The selection and action identity includes instance, container, SID and serial.
- Current Statement and Open Cursors show full SQL when available, cached cursor plans and SQL metrics. Session actions revalidate the target, and SQL cancellation additionally checks the active SQL ID. See `docs/session_browser.md` for test coverage and remaining Toad differences.
- The native window title follows the current connection and active tool. Menus, window tabs and toolbar controls use square borders and original Toad icons.

### Disposable Oracle test fixture

The opt-in `oracle_release_smoke` test uses a development PDB. Give the test owner `CREATE SESSION`, `CREATE TABLE`, `CREATE PROCEDURE`, `SELECT_CATALOG_ROLE`, `AUDIT_VIEWER`, `ALTER SYSTEM`, and execute permission on `SYS.DBMS_MONITOR`. Create `VOAD_RELEASE_TEST(ID NUMBER, SEQ NUMBER, NAME VARCHAR2(100), DETAILS CLOB, PRIMARY KEY(ID, SEQ))` in the owner's schema. Insert a row with `ID=1`, `SEQ=1`, and a 2,000-character CLOB. A second user with only `CREATE SESSION` exercises the limited-access path.

Set `VOAD_TEST_ORACLE_HOST`, `VOAD_TEST_ORACLE_PORT`, `VOAD_TEST_ORACLE_SERVICE`, `VOAD_TEST_ORACLE_USER`, `VOAD_TEST_ORACLE_PASSWORD`, `VOAD_TEST_LIMITED_USER`, and `VOAD_TEST_LIMITED_PASSWORD` for the disposable PDB, then run `cargo test oracle_ -- --ignored --test-threads=1 --nocapture`. Run the two tests sequentially because they use the same fixture table.

## 7. Voad v1.4.0

The Editor streams Oracle cursor batches to a virtualized native grid. The Query Viewer tracks statement and script jobs, and Cancel Query interrupts the active TTC operation while retaining the Oracle session. Read-only queries can run on independent Oracle sessions. Code Insight uses a separate catalog connection, understands aliases, and inserts suggestions at the caret. See [Editor workflows and tests](docs/editor.md).

## 8. Voad v1.4.1

The statement pane retains its default split height. Grid navigation draws its controls directly, and a new execution dismisses Code Insight.

## Serah terima audit Database 2026-12-10

Baca SKILL.md dari GitHub pada setiap tugas. Audit lengkap terbaru: docs/toad_database_skill_audit.md, TSV per 130 aksi dan 9511 deklarasi kontrol. Banyak wizard/alur tetap belum setara; jangan mengklaim seluruh menu selesai. Perubahan snapshot menambah 69 ikon menu asli, 42 ikon form asli, Edit parameter NLS/Oracle, keyboard grid, isolasi halaman dan perbaikan framing server-side piggyback Thin. Baseline v1.4.12 benar-benar gagal ALTER SESSION nls_date_format dengan invalid length indicator:8; diperbaiki sesudah reproduksi pada XE baru. 344 tes aplikasi, 311 tes driver, 2 uji Oracle parameter dan replay 4/4 lulus; lihat audit untuk batas Desktop. Snapshot ini kemudian dirilis sebagai v1.4.13 atas permintaan pengguna, dengan batas Desktop tertulis dalam catatan rilis. Fixture password/SQLite tidak disertakan paket. Buat fixture baru.

## Editor / Schema Browser setelah v1.4.13

Daftar gap pengguna disimpan di `docs/toad_remaining_gaps.md`, termasuk bukti DFM/CHM, pekerjaan dan sisa batas. Native Find/Replace sekarang dialog dengan scope Global/Selected text, invalidasi scope saat dokumen diubah, replacement literal, undo/redo dan pemulihan fokus. Jangan mengklaim seluruh opsi/macros dialog Toad sudah sama. Inspect katalog membaca grid di RHS Schema Browser dengan Refresh/Close dan isolasi workspace/request; bukan worksheet. Columns memakai proyeksi scalar tanpa DATA_DEFAULT LONG. Klik objek biasa masih dapat gagal `buffer underflow` pada get_object_detail lama; daftar objek dan katalog LONG belum terbukti lengkap. Jalur Inspect tidak memanggil detail lama secara tidak perlu.

Verifikasi: 350 tes aplikasi, 18 opt-in diabaikan oleh suite biasa; satu tes Oracle XE inspeksi dijalankan terpisah dan lulus. Check/Clippy/Windows GNU tanpa warning baru, replay DFM 4/4. Desktop menguji Replace All seleksi, Undo, scope usang, F9 pada input dialog, Escape, refresh/close inspeksi dan draft Editor tetap utuh; Light/Dark normal dan 680×478. Runtime Toad Windows dan seluruh 55 tipe objek belum diuji. Tidak ada perubahan pada src/db, vendor, store atau sql_engine untuk pekerjaan ini.

## Formatter native v1.4.15 — QPS penuh tetap terbuka

Tugas pengguna mengotorisasi perubahan formatter di `src/sql_engine/`, bukan backend Oracle/driver/store. Baca `docs/toad_formatter_qps_audit.md` dan checkbox terpisah di `docs/toad_remaining_gaps.md`. Formatter native menambah profil bernama tersimpan, New/Rename/Delete, draft preview, Apply/OK/Cancel dan file Load/Save/Save As VOAD. Opsi: keyword Upper/Lower/Preserve, indent 1–16 spasi/tab, THEN terpisah, blank lines dan SQL projection width. Editor dan Session Browser memakai profil aktif sama; SQL asli untuk eksekusi/handoff tetap utuh. PL/SQL menata blok/routine, IF/ELSIF/ELSE, LOOP, CASE, EXCEPTION dan query/DML di dalam blok. 18 contoh asli Toad disertakan sebagai input pelestarian token/idempotensi dengan checksum, bukan output golden QPS.

Pengguna menjawab tidak tersedia runtime, profil asli atau pasangan input/output tambahan QPS 5.439. Jangan mengubah checklist kesetaraan penuh QPS menjadi selesai. Seluruh aturan, grammar, alignment/wrapping, profil QPS, MRU, batch Format Files dan UI formatter eksternal Toad belum direplikasi. Profil JSON VOAD bukan format QPS; versi/field/nilai tidak dikenal ditolak. Audit membedakan implementasi native, uji Oracle, Desktop dan kesetaraan yang belum dibuktikan.

Verifikasi formatter: 358 tes aplikasi, 1 tes Oracle formatter opt-in terpisah, replay 4/4 dan check/Clippy/Windows tanpa warning baru. Desktop: profil/create/apply/format-selection/undo/file save/invalid load/restart/rename/delete/cancel; Light/Dark normal dan680×478, modal file/Escape, footer scroll dan kembali ke Editor tanpa worksheet baru. Session Browser profile cache disambungkan pada kode, belum diuji pergantian profil secara manual pada tugas ini. Backend/driver/store tidak berubah.

## Pratinjau Database Login sebelum persetujuan kedua

Basis main v1.4.17, 3faac4e0af60d8f9fafeb8e0082518a6ae78ef82. Pengguna menyetujui review awal. Gunakan 21st untuk inspirasi visual dan tinggalkan OAuth Appllama. Pencarian tidak menghasilkan Wabi persis. Lihat docs/database_login.md untuk sumber, perubahan alur login, fallback dan pengukuran. Perubahan lokal belum dirilis. Setelah persetujuan kedua, lanjutkan ke semua layar, pertahankan fitur, data, native egui/glow, ukur ulang kinerja dan dokumentasikan pemakaian komponen. Editor dokumen 50.000 baris masih prioritas utama, maksimum awal 665,79 ms. Kesetaraan QPS 5.439 tetap terbuka.

Build release Linux sukses. 380 tes lulus, 19 diabaikan, replay DFM 4/4, check Linux dan Windows GNU serta Clippy berhasil dengan peringatan yang sudah ada. Pengujian Xvfb Sandbox mencakup tema, pencarian, TNS/Direct/LDAP, opsi, validasi, pengelolaan profil, uji HR dan sambung ke Editor 1, serta fallback solid. Maksimum 144,66 ms dalam 32 sampel pada 20 interaksi login. Windows interaktif, Oracle nyata dan seluruh alur lintas layar belum diverifikasi pada tahap ini.

## v1.4.18 — persetujuan kedua dan desktop

Pengguna menyetujui pratinjau Database Login. Tahap berikutnya menggunakan desain yang sama untuk seluruh shell native, editor, browser, jendela, modal, tabel dan alat. Empat skill desain dibaca sebelum pekerjaan lanjutan. Ikuti SKILL.md bagian 10. Lihat [laporan dan batas pengujian](docs/desktop_redesign.md) serta [tabel per interaksi](docs/desktop_timings.tsv).

Pemeriksaan Linux dan Windows GNU, build Linux dan Clippy berhasil dengan peringatan lama. 384 tes standar lulus. Seluruh 19 tes opt-in kemudian lulus secara terpisah di Oracle XE 21, utPLSQL, RMAN dan CUPS lokal. Replay 4/4. Ada 491 sampel visual pascaperubahan dari sejumlah build pengembangan, maksimum 190,44 ms. Uji salin SQL 50.000 baris cocok byte per byte. Login TNS, eksekusi dan pemulihan setelah ORA-00942 diuji langsung di UI Linux pada XE. Tetap uji Windows interaktif, edisi Oracle lain, jalur berat dan dialog khusus. Kesetaraan penuh QPS 5.439 tetap terbuka.

CI dan Release v1.4.18 dari bd78d34 berhasil. Kelima checksum sesuai, tanda tangan self-signed dan timestamp kedua EXE terverifikasi menggunakan sertifikat rilis. Impor DLL hanya sistem. Paket Linux meminta GLIBC_2.43. Pada Debian 13 gunakan runtime terpisah untuk verifikasi. Uji ulang paket resmi mencatat 25 sampel editor dengan maksimum 61,61 ms. Lihat docs/desktop_redesign.md. Jangan mengulang rilis v1.4.18 untuk pembaruan laporan ini.
