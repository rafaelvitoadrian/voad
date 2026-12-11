# Formatter: referensi QPS dan cakupan native VOAD

Baseline v1.4.14: formatter SQL mempunyai lexer Oracle dan perlindungan token; PL/SQL hanya diubah kapitalisasinya. Opsi/profil formatter belum tersedia. Perubahan formatter di `src/sql_engine/` diotorisasi oleh permintaan tugas ini; backend Oracle, store dan driver tetap di luar perubahan.

## Pemetaan sebelum implementasi

| Referensi | Alur yang dibuktikan | Implementasi dan verifikasi yang dituju |
| --- | --- | --- |
| `TFRMOPTIONS.tabFormatter`, `lblFmtOptFilename`, toolbar `bbFmtOptLoad/Save/SaveAs` | Opsi formatter mempunyai file konfigurasi aktif serta Load, Save dan Save As | Opsi native dengan profil bernama, load/save file VOAD, validasi file, Apply/OK/Cancel, preview; file bukan diklaim kompatibel format QPS. |
| `actFormatterOptions`, CHM `Editors/Formatting_Options` | Node opsi, preview, Apply/OK dan penggantian set opsi | Kelompok Keywords/Indenting/Tabs/Margin, preview draft tanpa mengubah worksheet; penyimpanan atomik profil yang tervalidasi. |
| CHM `TOAD/Format_Code`, toolbar Editor | Format seleksi atau script, Format Case Only, Formatter Options; Profile Code adalah aksi berbeda | Jalur menu/toolbar/shortcut memakai profil aktif yang sama, mempertahankan seleksi/caret/bookmark/undo. Jangan menyamakan Profile Code dengan profil pengaturan. |
| 18 file asli `ClientFiles/User Files/FormatterExamples/*.sql` | Contoh input untuk Comments, Indenting, ParamDecls, VarDecls, Params, DML dan pilihan tata letak lain | Uji pelestarian token/literal/komentar, idempotensi, blok/nested routine/exception/loop/case dan SQL bersarang. Contoh bukan pasangan output golden QPS. |

## Batas pembuktian QPS 5.439

Paket referensi yang dipulihkan memuat contoh dan bantuan, tetapi belum menyediakan executable formatter QPS 5.439 yang dapat dijalankan, source engine, spesifikasi lengkap file profil QPS atau pasangan input/output golden dari engine tersebut. DFM Options menampung UI formatter eksternal; daftar kontrol DFM utama tidak mengungkap seluruh aturan engine. Implementasi native dan fixture pelestarian token tidak membuktikan keluaran sama persis dengan QPS.

Checklist kesetaraan penuh QPS harus tetap terbuka sampai seluruh opsi/grammar/profil telah dipetakan dan dibandingkan dengan runtime/golden QPS yang benar. File profil VOAD harus diberi identitas format/versi sendiri dan menolak format tidak dikenal, bukan menerima file QPS lalu mengabaikan opsi diam-diam.

Pengguna mengonfirmasi pada 2026-12-11 bahwa runtime/profil/pasangan output QPS tambahan tidak tersedia. Pencarian Drive `QPS` tidak menemukan file, dan `Formatter` hanya menemukan dokumen audit lama. Hal ini membatasi bukti kesetaraan, bukan menghalangi pengujian fungsi native.

## Implementasi v1.4.15

- `FormatterOptions`: Upper/Lower/Preserve, 1–16 spasi atau tab per level, SQL projection width 40–240, THEN pada baris terpisah dan pelestarian blank line. Projection width bukan implementasi seluruh aturan right margin QPS.
- Profil bernama: buat dari profil terpilih, rename, hapus dengan perlindungan profil terakhir, preview draft, Apply/OK yang menyimpan sebelum mengaktifkan, Cancel ke konfigurasi terakhir yang diterapkan. Profil aktif bertahan setelah aplikasi dibuka kembali.
- Load/Save/Save As: JSON VOAD beridentitas `voad-formatter-profiles`, version 1, batas 1 MiB, penolakan field/versi tidak dikenal dan nilai tidak sah. Kegagalan load/save mempertahankan profil/draft. Penulisan file memakai file sementara, sync dan rename. File chooser berupa dialog filename native egui; MRU dan integrasi file chooser OS Toad belum direplikasi.
- Mesin PL/SQL menata blok/routine bersarang, IF/ELSIF/ELSE, LOOP, CASE, EXCEPTION dan DML/query di dalam blok. Lexer dan pemeriksaan token mencegah perubahan token; literal multiline tidak diindentasi ulang. Blok/kurung tidak lengkap yang terdeteksi dipertahankan. Ini bukan parser/validator lengkap seluruh grammar Oracle.
- Editor menu/context menu/toolbar/shortcut memakai profil aktif dengan seleksi/caret/bookmark/undo yang sudah ada. Session Browser Current Statement memakai opsi sama dan mengosongkan cache format saat opsi berubah; SQL asli untuk eksekusi/handoff tidak diganti.
- Ikon Load/Save/Save As cocok dengan DFM `bbFmtOptLoad=15`, `bbFmtOptSave=27`, `bbFmtOptSaveAs=16`, image list `frmBitmaps.img20x20`. Header IL membuktikan 945 gambar 16×16; nama image list tidak dipakai untuk menebak ukuran. Checksum dicatat dalam `assets/toad/icons/formatter_manifest.json`.

## Verifikasi

18 input FormatterExamples asli dan checksum disimpan di `tests/fixtures/formatter/toad/`. Tes memeriksa seluruh token tetap sama serta format kedua identik; tidak melabeli input contoh ini sebagai output golden QPS. Tes lain memeriksa nested routine/handler/loop/case, SQL bersarang, komentar, q-quote multiline, Unicode, CRLF, invalid input, case-only, profil, load/save/rename/delete/cancel dan seleksi Editor dengan statement tetangga tetap utuh.

Uji opt-in `oracle_formatter_preserves_nested_plsql_and_executable_sql` menjalankan blok asli serta hasil dua profil di Oracle XE disposable. Perhitungan lokal mempunyai assertion server; query asli dan hasil format harus mengembalikan nilai yang sama. SQL sintaks tidak sah ditolak dan sesi kemudian tetap dapat menjalankan query. Tidak menggunakan worksheet produksi pengguna.

Pemeriksaan akhir: 358 tes aplikasi lulus, 19 opt-in dikecualikan dari suite biasa; tes Oracle formatter di atas dijalankan terpisah dan lulus. Check, Clippy dan Windows GNU check lulus tanpa warning baru (check/Windows 5 warning lama; Clippy aplikasi 34 dan test 33). Replay parser DFM 4/4 lulus; checksum 18 input asli cocok.

Desktop Linux: menu Format → Formatter Options, pembuatan profil Company/lowercase/indent 2, Apply/OK, format seleksi via Ctrl+Shift+F dan Undo, Save As dengan readback file, Load file invalid tanpa kehilangan draft, restart dengan profil tetap aktif, Rename/Delete draft, perlindungan profil terakhir, Cancel yang memulihkan Company, serta OK/Cancel kembali ke Editor semula tanpa worksheet baru. Light/Dark diperiksa normal dan 680×478; scroll footer serta modal file dan Escape berfungsi. Session Browser memakai profil sama pada kode/cache, tetapi pergantian profil pada Current Statement belum diperiksa manual di Desktop pada tugas ini. Ini bukan pemeriksaan runtime QPS Windows.

## Yang belum selesai

Seluruh opsi alignment deklarasi/parameter, placement comma/operator/parenthesis, styles, margin/wrapping lanjutan, komentar, lexer-specific rules, batch Format Files, MRU, import/export profil QPS, seluruh grammar DDL/PLSQL dan kesetaraan output QPS 5.439 tetap terbuka. `Profile Code` untuk instrumentasi bukan profil pengaturan dan tidak boleh diklaim selesai dari pengelolaan profil ini. Struktur subset opsi native belum sama dengan keseluruhan panel formatter eksternal Toad.
