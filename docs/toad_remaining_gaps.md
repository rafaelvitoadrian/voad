# Sisa gap Toad — setelah snapshot v1.4.13

Snapshot rilis: `e05d34c`, tag `v1.4.13`. Daftar ini menyimpan cakupan yang diminta pengguna; belum berarti seluruhnya sudah diterapkan. Rincian bukti per aksi ada pada [audit Database](toad_database_skill_audit.md), [inventaris kontrol](toad_database_controls.tsv), dan [audit Editor/Session Browser](toad-editor-session-audit.md).

| Bagian | Yang masih belum lengkap |
| --- | --- |
| Administer | Audit Objects: pengaturan massal/per baris. Redo Log Manager: group/member, clear, archive, standby. ASM: seluruh aksi administrasi dan verifikasi pada ASM nyata. |
| Compare | Pemilihan tabel/kolom, opsi Row by Row/Minus, Matches/Differences dan seluruh alur Synchronization. |
| Create — 51 aksi | Form khusus: editor kolom, constraint, physical attributes, storage, partitioning, pemilih objek dan opsi per tipe. 51 adalah jumlah aksi menu, bukan jumlah fitur yang seluruhnya belum berfungsi. |
| Diagnose | Filter, toolbar, tindakan, grafik, konfigurasi dan kedalaman analisis tiap alat. Hasil query saja belum memenuhi seluruh alur Toad. |
| Export | Seleksi objek, opsi, nama file, Next/Back/Finish, progress dan pemulihan setelah kegagalan. |
| Import | Impor langsung, pemetaan kolom, error per baris dan wizard SQL*Loader. Import Table Data masih menghasilkan INSERT. |
| Monitor | Browser, grafik/history, sampling, filter/tindakan; lingkungan yang sesuai untuk AWR/ADDM/ASH/StatsPack. |
| Optimize | Opsi advisor, rebuild/redefinition, resource scheduling dan integrasi mesin Quest SQL Optimizer; handoff SQL belum membuktikan integrasi penuh. |
| Report | Desain report, pemilihan objek, master/detail, grafik dan seluruh alur cetak. |
| Spool SQL | Seluruh SQL internal browser dan detail bind; pencatatan Editor sudah tersedia. |
| Editor / Schema Browser | Fitur khusus, dialog administrasi per tipe objek dan layout; daftar rinci di bawah. |

## Prioritas aktif: Editor / Schema Browser

Ikuti [SKILL.md](../SKILL.md). Bedakan struktur DFM/bantuan, kode yang diterapkan, uji unit, Desktop dan Oracle nyata. Jangan menandai selesai dari jumlah route atau tampilan saja.

- [x] Find/Replace: cakupan selected text, perlindungan scope usang, replacement literal dan undo/redo. Dialog dan kontrol dasar telah diperiksa di Desktop.
- [ ] Find/Replace: regex/whole words/direction/origin/prompt/template, macro dan seluruh opsi dialog Toad.
- [ ] Editor: smart tabs, folding, wrap, autosave/recovery, pengaturan lexer dan whitespace.
- [x] Formatter native: profil bernama, New/Rename/Delete, Apply/OK/Cancel, preview, Load/Save/Save As file VOAD, kapitalisasi keyword, indentasi spasi/tab, THEN, blank lines dan lebar proyeksi SQL.
- [x] Formatter PL/SQL: blok/routine bersarang, IF/ELSIF/ELSE, LOOP, CASE, EXCEPTION dan SQL di dalam blok; token, literal, komentar, seleksi dan undo diperiksa pada fixture yang dicatat dalam [audit formatter](toad_formatter_qps_audit.md).
- [ ] Kesetaraan penuh QPS 5.439: seluruh grammar/opsi, file profil QPS dan keluaran identik belum direplikasi atau dibuktikan. Checklist ini sengaja tetap terbuka; pengguna mengonfirmasi tidak tersedia runtime/profil/output pembanding QPS.
- [ ] Refactor lengkap, waypoint, SQL Recall import/export dan Action Console.
- [ ] Load/Reload Object, MRU, wizard New PL/SQL, template dan Code Insight Toad lengkap.
- [ ] Debugger attach/auto-debug, metadata, profiler, Code Tester dan integrasi VCS lengkap.
- [ ] DBMS Output polling/settings, plan history/compare, TKPROF, pencetakan source dan viewer tipe khusus.
- [ ] Layout tab/Desktop, external editor dan macro record/play/edit.
- [x] Schema Browser: aksi Inspect membaca katalog pada RHS dengan Refresh/Close, tidak memerlukan worksheet Editor. Katalog yang mengandung LONG masih memiliki batas yang dicatat di bawah.
- [ ] Seluruh menu/dialog per tipe objek: Add/Edit/Apply/Save/Delete/Cancel, privilege, read-only dan refresh setelah gagal.
- [ ] Empat gaya LHS, saved filters, Back/Forward/Browse Up, Refresh RHS dan seluruh opsi RHS/data.
- [ ] Cocokkan setiap ikon/kontrol/tampilan terhadap DFM dan aset asli; gunakan tema Light/Graphite Dark yang telah ditetapkan.

## Kriteria verifikasi

Untuk setiap perubahan, catat sumber DFM/CHM, jalur masuk, state enabled/disabled dan target koneksi/objek/request. Uji positif/negatif, respons terlambat, objek berganti, error, cancel dan regresi worksheet/undo. Periksa klik, shortcut dan layout secara terpisah pada Light/Dark serta 680 × 480. Operasi database harus diverifikasi pada Oracle disposable. Jalankan check/test/Clippy/Windows GNU check dan replay DFM; laporkan batas yang belum diuji.

## Pengerjaan setelah snapshot rilis

| Sumber referensi | Perubahan | Pembuktian yang diperlukan |
| --- | --- | --- |
| `TFORMFINDDIALOG`: `gbScope`, `rbGlobal`, `rbSelectedText`; `TREPLACEFORM`: Replace/Replace All; CHM `TOAD/Find_and_Replace_Text` | Dialog Find/Replace native, scope Global/Selected text; Find Next/Previous dan Replace/All dibatasi pada snapshot seleksi. Edit lain membatalkan scope sampai pengguna memilih ulang. Replacement literal dan undo/redo dipertahankan. | Unicode, CRLF, wrap di dalam seleksi, batas match, scope kosong/usang, teks di luar seleksi, undo/redo, klik dan shortcut Desktop. Kontrol template/macro/regex/prompt Toad tetap terbuka. |
| `TFRMOBJECTS`, RHS per tipe; CHM `Options/Schema_Browser_RHS` | Aksi Inspect menampilkan grid pada RHS Schema Browser. Refresh/error/close berada di browser asal; hasil terikat workspace/request dan dibuang setelah objek berganti atau browser ditutup. | Hasil katalog nyata, permission/error, empty result, pergantian objek/koneksi, late response dan worksheet tetap utuh. Submenu inspeksi ini belum membuktikan seluruh menu/dialog administrasi Toad setara. |
| Katalog Oracle `ALL_TAB_COLS` | Grid Columns memakai proyeksi scalar bernama, tidak `SELECT *` dengan kolom `DATA_DEFAULT` bertipe LONG. | Bandingkan kolom fixture Oracle yang diketahui. Dukungan lengkap LONG/default dan katalog lain yang memakai LONG tetap harus diaudit. |

### Bukti pemeriksaan perubahan

- Desktop Linux: Ctrl+R membuka dialog; Replace All mengganti dua `foo` pada statement tengah tanpa mengubah statement lain. Ctrl+Z memulihkan teks dan seleksi. Fokus kembali sesudah Close; field 240 × 28 px. Edit dokumen setelah penetapan scope membuat Find/Replace nonaktif sampai scope dipilih ulang. F9 pada input dialog tidak menjalankan worksheet; Escape menutup dialog.
- Layout: dialog dan grid diperiksa dalam Light/Graphite Dark pada ukuran normal dan 680 × 478. Inspeksi Columns menghasilkan tiga kolom tabel `SYSTEM.AQ$_INTERNET_AGENTS`; Refresh menghasilkan metadata di browser yang sama. Close inspection dan kembali ke Editor mempertahankan draft, tanpa worksheet baru.
- Oracle XE: inspeksi Columns untuk `SYSTEM.AQ$_QUEUES` memuat kolom `NAME`. Hasil kembali ke workspace asal sesudah pindah koneksi. Query katalog tidak tersedia menampilkan `ORA-00942`; sesi masih dapat menjalankan `SELECT 1 FROM DUAL`. Worksheet tidak dieksekusi atau diubah.
- Unit: pencarian Unicode/CRLF, wrap di dalam scope, match yang melampaui batas ditolak, scope kosong/usang, replacement literal, undo/redo, hasil terlambat, pergantian objek dan browser ditutup. Tes Oracle opt-in: `oracle_schema_inspection_routes_result_and_error_without_editor_execution`.
- Replay DFM: 4/4 fixture parser cocok. Ini bukan pembuktian seluruh handler Toad.

### Temuan yang tetap terbuka

Build implementasi v1.4.14: `cargo check`, 350 tes aplikasi, `cargo clippy --all-targets` dan Windows GNU check lulus tanpa warning baru. Suite biasa mengabaikan 18 tes opt-in; satu tes Oracle inspeksi di atas dijalankan terpisah dan lulus. Warning lama: check/Windows 5; Clippy aplikasi 34 dan test 33.

Klik biasa pada objek memakai jalur `get_object_detail` lama. Pada fixture yang sama jalur ini dapat gagal dengan `buffer underflow` dan daftar objek juga belum terbukti lengkap. Aksi Inspect yang diperbaiki tidak lagi memulai query detail lama secara tidak perlu. Itu tidak memperbaiki seluruh metadata/decoder driver: jalur detail biasa, LONG/default, seluruh tipe objek dan daftar katalog masih memerlukan reproduksi baseline serta perbaikan tersendiri. Runtime Toad Windows tidak tersedia untuk membuktikan kesetaraan seluruh handler.
