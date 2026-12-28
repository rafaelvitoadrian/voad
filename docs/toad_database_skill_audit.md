# Audit kepatuhan menu Database terhadap SKILL.md

[v1.4.56](voad_1_4_56.md) mencakup pemilihan cabang kondisi dan alias Query Builder, PDB, zona waktu Space Manager, warna ER, alternatif predikat, bind, Schema Browser dan perbandingan hasil. Lihat laporan untuk bukti per aksi dan batas uji.

[Query Builder v1.4.55](voad_1_4_55.md) menambah pengelolaan CTE, beberapa subquery dan daftar fungsi, operator serta kolom. Lihat pemetaan kontrol dan hasil pengujian desktop serta XE pada laporan tersebut.

[v1.4.54](voad_1_4_54.md) memperluas impor visual subquery, operasi PDB, pemeriksaan hak Scheduler, pengaturan halaman ER dan alternatif predikat. Lihat batas pengujian XE dan Windows sebelum menutup tugas induk.

[v1.4.52](voad_1_4_52.md) menambah ekspresi lintas skema, format ER dan PDF Unicode, izin dan kalender Space Manager, wizard PDB serta pencarian alternatif SQL. [Pemetaan 12 form dan 1.206 node](toad_database_52.tsv) memisahkan padanan parsial dan kontrol yang masih perlu dicocokkan.

[Pembaruan v1.4.51](voad_1_4_51.md) menambah desktop empat sisi, ukuran panel, preset lokal dan pemilihan tab berdasarkan hasil Query Builder. Pemetaan masih parsial untuk seluruh alur Toad.

[Pembaruan v1.4.50](voad_1_4_50.md) memeriksa [1.688 node pada 17 form](toad_database_50.tsv). Status kesetaraan sepuluh alat tetap parsial. Gunakan [checklist aktif](../todo.md) untuk sisa uji lintas produk, platform dan edisi.

Audit ini mencakup seluruh menu pada screenshot pengguna, termasuk submenu Create/Scheduler, Create/Schema, Create/Non-Schema dan Spool SQL. Baseline adalah v1.4.12 (`1c00731`), dengan aturan skill terakhir dari `b2fd168`.

**Kesetaraan penuh belum terbukti.** Seluruh 130 aksi memiliki jalur kode, tetapi jumlah jalur dan tab tidak membuktikan seluruh kontrol, opsi, ikon, state, wizard dan alur Toad telah diterapkan. Jangan memakai laporan ini untuk menyatakan semua gap ditutup.

## Inventaris yang dapat diperiksa

- [Audit per aksi](toad_database_skill_audit.tsv): 130 aksi, source form, halaman, aksi statis, ikon dan cakupan implementasi.
- [Kontrol DFM](toad_database_controls.tsv): 9.511 deklarasi kontrol/aksi dari form terkait, berikut properti, handler dan checksum source. Deklarasi di form yang dipakai beberapa alat dihitung per alat; angka ini bukan jumlah fitur unik.
- [Inventaris menu](toad_database_menu_inventory.tsv): 144 entri, termasuk 14 container dan 130 aksi.
- [Pemetaan form](toad_tool_tabs.tsv): 117 alat MDI, dengan 111 asosiasi DFM bernama. Enam asosiasi belum ditetapkan.

Bangun ulang kedua inventaris audit dengan `python3 scripts/audit-database-dfm.py <direktori-reference>`. Skrip membaca kembali arsip DFM dan memverifikasi checksum yang dicatat, bukan menafsirkan nama tab sebagai bukti implementasi. Properti inherited, kontrol yang ditambahkan saat runtime dan isi handler Pascal memerlukan bukti tambahan. Status kontrol default adalah `unverified`; itu tidak otomatis berarti kontrol tersebut tidak ada di VOAD.

## Temuan dan perbaikan dalam audit ini

| Area | Temuan baseline | Perubahan | Batas bukti |
| --- | --- | --- | --- |
| Ikon menu | Hanya Editor dan Schema Browser memakai ikon menu. | 69 aksi menggunakan model Blender VOAD berdasarkan ID perintah. Menu tanpa ImageIndex mempertahankan gutter kosong. | Periksa status hover dan nonaktif pada tiap skala DPI. |
| Ikon tab alat | Sebagian besar memakai ikon Diagnose/Create/Compare generik. | Tab alat memakai model VOAD untuk perintah yang sama. 42 nama form dipertahankan sebagai metadata. | Verifikasi asosiasi form dan posisi kontrol yang belum diketahui. |
| Menu | Schema Browser membungkus menjadi dua baris di Desktop. | Lebar mengikuti teks, gutter ikon seragam, caption tidak membungkus. | Periksa menu panjang dan posisi submenu pada ukuran pendek secara terpisah. |
| NLS Parameters | Tiga grid baca; Edit dan klik ganda tidak tersedia. | Toolbar Change Session/Refresh/Edit; pilih atau klik ganda parameter; dialog nilai; OK/Cancel; refresh setelah simpan; metadata modifiability; filter instance pada halaman Instance. | Session/Instance/Database berasal dari DFM dan CHM. Dialog nilai NLS yang tepat belum dikaitkan ke resource tersendiri. RAC memerlukan fixture beberapa instance. |
| Oracle Parameters | Form Operation generik dengan parameter/nilai/scope. | Grid, filter, pilihan instance, undocumented parameters dan Change Setting dengan Current/New Setting, Comment, SESSION/SYSTEM, Memory/SP File/Both, RAC, Reset, OK/Cancel. | Mengikuti TFRMORAINIT dan TFRMORAINITUPDATE. Nilai tampilan, seluruh state versi Oracle, reset SPFILE dan RAC harus diperiksa sesuai fixture. |
| Audit SQL / Sys Privs | Statement dan privilege digabung ke satu hasil UNION dengan nama kolom hasil pertama. Judul tab terpotong menjadi ` Sys Privs`. | Dua grid terpisah dengan caption yang menyatakan jenis auditing; judul tab diperbaiki. | Pada XE kedua dictionary view mempunyai lima kolom dan UNION baseline valid. Perbaikan ini mempertahankan identitas jenis data, bukan klaim bahwa UNION selalu menimbulkan ORA-01789. Dialog auditing penuh masih terbuka. |
| Oracle Thin | Baseline CLI v1.4.12 gagal pada `ALTER SESSION SET nls_date_format='YYYY-MM-DD'` dengan `invalid length indicator: 8`. | Parser mengenali server-side piggyback dan framing pasangan keyword/value. Pesan DML tidak dikenal menghasilkan error protokol yang jelas. | Reproduksi memakai fixture baru sebelum driver diubah. Ini tidak membuktikan semua masalah handshake, termasuk uji worker yang sebelumnya gagal, sudah selesai. |

Sejak [v1.4.53](voad_1_4_53.md), semua ikon berasal dari Blender. Lihat [peta perintah](voad_icon_routes.tsv) dan [checksum PNG](../assets/icons/manifest.json). DFM membantu mengenali aksi, urutan dan status kontrol. Tidak ada gambar Toad dalam build.

## Pemetaan alur parameter

| Kontrol/sumber | Padanan VOAD | Skenario yang diperlukan |
| --- | --- | --- |
| TFRMNLSPARAMS `tbSelSession`, `tbRefresh`, `tbEdit` (17/88/93) | Toolbar ikon asli, pemilihan koneksi dan tab parameter per koneksi | Ganti koneksi, kembali ke alat asal, refresh F5, Edit nonaktif tanpa pilihan/read-only/parameter tetap |
| `gridSessionView.OnCellDblClick` dan pilihan baris | Data Grid, identitas parameter berdasarkan nama dan instance | Klik ganda membuka nilai yang tepat sesudah sort/filter; jangan memakai indeks baris hasil sebelumnya |
| `PageControl1`: Session, Instance, Database | Halaman dengan hasil sendiri dan instance filter | Memuat nilai nyata, hasil kosong, privilege kurang dan perpindahan halaman |
| TFRMORAINIT `eFilter`, `cbHidden`, `cboInstance`, `gridParamsView` | Filter lokal, query hidden, pilihan instance dan grid | Pilihan tersembunyi tidak boleh tetap menjadi target Edit; query hidden dapat ditolak Oracle bila privilege tidak cukup |
| TFRMORAINITUPDATE `mmoCurrentSetting`, `mmoNewSetting`, `cboBoolean`, `eComment` | Nilai awal read-only, input nilai menurut tipe dan komentar | Simpan nilai benar; boolean/integer/size tidak sah ditolak; error menyimpan mempertahankan draft dan pilihan |
| `cbSession`, `cbSystem`, `rbMemory`, `rbSPFile`, `rbBoth`, `rgRAC`, `cbReset` | Scope/Apply/RAC/Reset | Hanya scope yang dapat diubah; reset SPFILE tidak boleh ikut mengubah SESSION; tidak mengklaim RAC diuji dari satu XE |
| `Button1` OK, `Button2` Cancel | Operasi nyata atau buang draft; footer tetap dapat dijangkau | Save lalu readback, Cancel tidak menjalankan SQL, Escape membatalkan draft, Ctrl+F4/Tab tidak menutup atau berpindah di balik dialog |
| Respons async | State berdasarkan koneksi, tool dan request | Hasil tidak masuk Editor; tab ditutup menolak hasil terlambat; restore tidak menerapkan draft |

Kode berada pada `src/native_ui/database_tools/parameters.rs` dan `src/db/database_tools/parameters.rs`. Perbaikan driver dibatasi pada framing respons yang diperlukan alur ini. Rujukan framing tambahan adalah implementasi thin Oracle python-oracledb commit `91355e451d771dc6783a477256fe2a69be6dbd51`, `messages/base.pyx`; sumber itu dipakai sebagai referensi protokol, bukan sebagai komponen runtime VOAD.

## Gap yang tetap terbuka menurut kelompok

| Kelompok | Aksi | Pekerjaan yang belum dapat dinyatakan setara |
| --- | ---: | --- |
| Editor, Schema Browser | 2 | Gap terperinci pada audit Editor, object actions dan layout masing-masing. |
| Administer | 8 | Audit Objects mempunyai 87 deklarasi termasuk bulk/selected audit options yang belum sama; Redo Log Manager memerlukan toolbar group/member, clear/archive/standby; ASM memerlukan seluruh aksi administrasi dan data ASM nyata. Parameter ditangani dalam audit ini dengan batas di atas. Tablespaces tetap memakai audit khusus. |
| Compare | 6 | Compare Data mempunyai 149 deklarasi: Select Tables/Columns, Row by Row, Minus, Matches, Synchronization dan opsi. Hasil perbandingan yang benar belum menggantikan seluruh wizard Toad. |
| Create | 51 | Form Table saja memiliki 255 deklarasi dan 21 halaman. Form Create generik belum mencakup seluruh column editor, constraint, physical/storage/partition, schema/object picker dan opsi masing-masing tipe. |
| Diagnose | 11 | Halaman query diagnosis belum menggantikan seluruh filtering, toolbar, tindakan, grafik, konfigurasi dan analisis Toad; beberapa memerlukan privilege/pack/ASM. |
| Export | 8 | Export Utility Wizard memiliki 74 deklarasi/10 halaman. Pemanggilan `exp` atau generator file tidak membuktikan Next/Back/Finish dan seluruh seleksi/opsi sudah sama. |
| Import | 6 | SQL*Loader Wizard memiliki 151 deklarasi/9 halaman. Import Table Data masih menghasilkan INSERT; belum menjadi seluruh proses import, pemetaan kolom dan penanganan error per baris Toad. |
| Monitor | 13 | Metadata snapshot/probe belum setara seluruh browser, grafik/history, kontrol sampel, filter dan aksinya. AWR/ADDM/ASH/StatsPack memerlukan lingkungan yang sesuai. |
| Optimize | 14 | Advisor/optimizer handoff belum membuktikan seluruh opsi/alur Toad atau mesin Quest berlisensi; rebuild/redefinition dan jadwal resource memerlukan seluruh state wizard. |
| Report | 9 | Generator dokumen dan query report belum setara desain report, pemilihan objek, master/detail, grafik dan print flow lengkap. |
| Spool SQL | 2 | [v1.4.48](voad_1_4_48.md) mencakup Editor, sebagian SQL internal, bind skalar opsional dan rotasi berkas. Cakupan driver lengkap masih terbuka. |

## Verifikasi dan keterbatasan

Tes unit baru memeriksa pemetaan indeks/PNG asli, nilai bertipe, read-only, state scope/reset, Cancel/Escape tanpa eksekusi, draft saat error, pemilihan sesudah refresh, modal yang menahan shortcut MDI dan workspace tanpa draft. Tes protokol memeriksa framing pasangan keyword/value, posisi pesan berikutnya, respons terpotong dan opcode tidak dikenal.

Uji opt-in `oracle_parameter_edit_save_failure_and_refresh` memeriksa ketiga halaman NLS, SESSION save/readback/restore, format tidak sah dengan sesi yang tetap dapat dipakai, SYSTEM MEMORY save/readback/restore, read-only dan dua grid audit. Jangan menganggap tes ini membuktikan SPFILE/reset, RAC, hidden parameters, setiap privilege/versi Oracle ataupun seluruh menu Database.

Windows Toad 14 yang dapat dijalankan, instance ASM/RAC, Oracle Enterprise dengan pack yang sesuai, utilitas Oracle serta produk Quest berlisensi tidak tersedia pada fixture Linux XE ini. DFM dan bantuan membuktikan struktur serta alur yang terdokumentasi, bukan seluruh handler dan perilaku runtime produk tersebut. Catatan Desktop dan hasil pemeriksaan build ditambahkan setelah pelaksanaan, tidak diisi dari jumlah tes atau rendering tanpa panic.

## Status serah terima 2026-12-10

344 tes aplikasi dan 311 tes library driver lulus. Dua uji Oracle parameter lulus untuk sesi, SYSTEM MEMORY, hidden parameters sebagai SYSDBA, SPFILE save/reset/restore. Replay DFM 4/4. Clippy tetap 34 warning binary/33 test yang sudah ada. Uji Desktop mengonfirmasi NLS save/error/cancel, Ctrl+F4 modal guard, refresh sesudah error, tiga halaman NLS, Oracle Parameters filter, keyboard Tab menuju grid dan kembali ke Edit, SYSTEM MEMORY 300→301→300, error ORA-00942 hidden parameters sebagai SYSTEM lalu refresh pulih, serta pemisahan workspace read-only.

Pengujian Desktop belum selesai: edit disabled pada workspace read-only, pemilihan Change Session, layout baru pada ukuran sekitar 680×480, label kiri setelah perbaikan terakhir, komentar di UI dan penutupan OS saat dialog terbuka perlu dilanjutkan. Jangan mengubah status ini menjadi selesai dari hasil unit test. Tidak ada klaim seluruh menu mengikuti skill. Belum membuat rilis baru untuk snapshot audit ini; v1.4.12 tetap rilis terakhir.
