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
- [x] Find/Replace: regex/whole words/direction/origin/prompt/template, macro dan seluruh opsi dialog Toad.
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
- [x] Empat gaya LHS, saved filters, Back/Forward/Browse Up, Refresh RHS dan seluruh opsi RHS/data.
- [ ] Cocokkan setiap ikon/kontrol/tampilan terhadap DFM dan aset asli; gunakan tema Light/Graphite Dark yang telah ditetapkan.

## Kriteria verifikasi

Untuk setiap perubahan, catat sumber DFM/CHM, jalur masuk, state enabled/disabled dan target koneksi/objek/request. Uji positif/negatif, respons terlambat, objek berganti, error, cancel dan regresi worksheet/undo. Periksa klik, shortcut dan layout secara terpisah pada Light/Dark serta 680 × 480. Operasi database harus diverifikasi pada Oracle disposable. Jalankan check/test/Clippy/Windows GNU check dan replay DFM; laporkan batas yang belum diuji.

## Pengerjaan setelah snapshot rilis

| Sumber referensi | Perubahan | Pembuktian yang diperlukan |
| --- | --- | --- |
| `TFORMFINDDIALOG`: `gbScope`, `rbGlobal`, `rbSelectedText`; `TREPLACEFORM`: Replace/Replace All; CHM `TOAD/Find_and_Replace_Text` | Dialog Find/Replace native, scope Global/Selected text; Find Next/Previous dan Replace/All dibatasi pada snapshot seleksi. Edit lain membatalkan scope sampai pengguna memilih ulang. Replacement literal dan undo/redo dipertahankan. | Unicode, CRLF, wrap di dalam seleksi, batas match, scope kosong/usang, teks di luar seleksi, undo/redo, klik dan shortcut Desktop. |
| `TFORMFINDDIALOG`: `BarManager` (`bbSave` idx 16, `bbLoad` idx 15, `bbEditMacros` idx 724), `cbFindText`/`cbReplaceText`, `gbOptions` (`chkCaseSensitive`, `chkWholeWords`, `chkRegEx`, `chkWrapSearches`, `chkReplacePrompt`, `chkReplaceTemplate`), `gbDirection` (`rbForward`/`rbBackward`), `gbOrigin` (`rbFromCursor`/`rbEntireScope`), `chkStayOnTop`, `chkCount`, `btnFind`/`btnFindNext`/`btnFindAll`/`btnClose`; `TREPLACEFORM`: `CBPromptOnReplace`, `BUFind`, `BUReplaceAll` | Implementasi mesin dan dialog Find/Replace penuh di `src/native_ui/find_replace.rs` & `src/native_ui/editor.rs`: regex + validasi inline, whole words only (termasuk identifier Oracle `_`, `$`, `#`), direction Forward/Backward, origin From cursor/Entire scope, wrap around, display count, Stay on top, Replace with template (`$0`/`$1`/`\1`/`\n`/`\t`) vs literal, Prompt on replace interaktif (`Yes`/`No (Skip)`/`All`/`Cancel`), Find All jump list, dropdown history, serta Save/Load/Edit macro atomik (`find_replace_macros.json`) dengan 3 ikon asli Toad (`icon_015`/`016`/`724`). `Ctrl+F` membuka Find, `Ctrl+R` membuka/beralih ke Replace, `F3`/`Shift+F3` menghormati seluruh opsi, `Escape` menutup modal bersarang secara berurutan. | Uji unit positif & negatif (regex valid/invalid, whole-word boundaries, origin/direction/wrap, template vs literal, macro persistensi atomik + tolak format/versi salah/nama kosong), uji egui UI (`Ctrl+F`/`Ctrl+R`, `F3`/`Shift+F3`, Escape berurutan, F9 diblokir pada input dialog, render Light/Graphite Dark pada 1280×800 & 680×480), serta SHA-256 ikon asli Toad. |
| `TFRMOBJECTS`: `bbChangeSessions` (17), `bbBack` (130), `bbForward` (131), `bbBrowseUp` (253), `bbRefreshAll` (241), `bbRefreshCurrent` (245), `bbClearAllFilters` (68), `bbRefreshRHS` (67), `bbIconLegend` (242), `bbOptions` (135), 4 gaya LHS (`bbDropDown`, `bbTabbedMulti`, `bbTabbedSingle`, `bbTreeView`), `bbLHSTabIcons`, `bbLHSItemImages`, `bbLHSItemHints`, `bbLHSToolbars`, `bbConfigureLHSObjectTypes`, `bbConfigureRHSTabs`, `bbToggleRHSVisibility` (`F12`), `miAllUsers`/`miUsersObjects`, `bbmLHSFilter`, `pmQuickFilterHistory` | Implementasi penuh di `src/native_ui/schema_browser_prefs.rs` & `src/native_ui/schema_browser.rs` dengan 9 ikon asli Toad tambahan (`icon_067`/`068`/`130`/`131`/`135`/`241`/`242`/`245`/`253`): 4 gaya LHS (Dropdown, Tabbed single row, Tabbed multi line, Treeview), Saved Filters (create/edit/apply/delete/invert/invalid-only/object-type scope + Quick Filter history), Back/Forward/Browse Up history per workspace, Refresh RHS terisolasi (tanpa merusak LHS atau draft Editor), Clear all filters (LHS, WHERE, RHS grid filter, sorts), F12 toggle RHS, Configure LHS Object Types (55 tipe, tidak bisa menyembunyikan seluruhnya), Configure RHS Tabs, Users to Load (`All` vs `Only owners`), Icon Legend modal, serta RHS grid quick filter & Data tab Clear Filter + Row Limit (`100`/`500`/`1000`/`5000`). Persistensi atomik `schema_browser_prefs.json`. | Uji unit positif & negatif (4 gaya LHS, nav Back/Forward/Browse Up, saved filters + invert/invalid-only, persistensi prefs atomik + tolak korup/nama kosong, Refresh RHS menjaga LHS & Editor, Clear all filters, fallback Configure LHS, F12 toggle RHS), render semua 4 gaya + 4 modal pada Light/Graphite Dark di 1280×800 & 680×480, serta SHA-256 83 ikon terindeks. |
| `TFRMOBJECTS`, RHS per tipe; CHM `Options/Schema_Browser_RHS` | Aksi Inspect menampilkan grid pada RHS Schema Browser. Refresh/error/close berada di browser asal; hasil terikat workspace/request dan dibuang setelah objek berganti atau browser ditutup. | Hasil katalog nyata, permission/error, empty result, pergantian objek/koneksi, late response dan worksheet tetap utuh. Submenu inspeksi ini belum membuktikan seluruh menu/dialog administrasi Toad setara. |
| Katalog Oracle `ALL_TAB_COLS` | Grid Columns memakai proyeksi scalar bernama, tidak `SELECT *` dengan kolom `DATA_DEFAULT` bertipe LONG. | Bandingkan kolom fixture Oracle yang diketahui. Dukungan lengkap LONG/default dan katalog lain yang memakai LONG tetap harus diaudit. |

### Bukti pemeriksaan perubahan

- **v1.4.16 (Find/Replace penuh + Schema Browser 4 gaya LHS, saved filters, nav, Refresh RHS & opsi)**:
  - **Referensi DFM**: Replay parser DFM memverifikasi **51/51 kontrol** pada 3 form asli Toad 14.0 (`TFORMFINDDIALOG.dfm` 23/23, `TREPLACEFORM.dfm` 3/3, `TFRMOBJECTS.dfm` 25/25). 12 ikon 16×16 baru diekstrak langsung dari `Toad.exe` `TFRMBITMAPS` (total 83 ikon terindeks terverifikasi SHA-256 di `toad_icons::database`).
  - **Build & Tes**: `cargo check` (5 warning lama), `cargo test --quiet` (**368 passed; 0 failed; 19 ignored** — +10 tes baru positif & negatif), `cargo clippy --all-targets` (**33 warning aplikasi / 32 warning test**, turun dari baseline 34/33 — 0 warning baru), `cargo check --target x86_64-pc-windows-gnu` (lulus, 5 warning lama).
  - **Desktop / Layout**: Uji render `egui::Context` untuk Find/Replace (termasuk Prompt on Replace, display count, macro modal) dan seluruh 4 gaya LHS Schema Browser + 4 modal pada Light & Graphite Dark di 1280×800 dan 680×480 lulus; binary Linux native juga diuji jalan di bawah `xvfb-run`.
  - **Batas yang belum diuji pada rilis ini**: 19 tes Oracle XE opt-in (`--ignored`) belum dijalankan ulang pada VM ini karena tidak ada container Oracle XE aktif; tidak ada perubahan pada `src/db/`, `vendor/oracle-rs/`, atau `src/sql_engine.rs`. Runtime Toad Windows belum dibandingkan langsung.
- **v1.4.14–v1.4.15 (riwayat sebelumnya)**:
  - Desktop Linux: Ctrl+R membuka dialog; Replace All mengganti dua `foo` pada statement tengah tanpa mengubah statement lain. Ctrl+Z memulihkan teks dan seleksi. Fokus kembali sesudah Close; field 240 × 28 px. Edit dokumen setelah penetapan scope membuat Find/Replace nonaktif sampai scope dipilih ulang. F9 pada input dialog tidak menjalankan worksheet; Escape menutup dialog.
  - Layout: dialog dan grid diperiksa dalam Light/Graphite Dark pada ukuran normal dan 680 × 478. Inspeksi Columns menghasilkan tiga kolom tabel `SYSTEM.AQ$_INTERNET_AGENTS`; Refresh menghasilkan metadata di browser yang sama. Close inspection dan kembali ke Editor mempertahankan draft, tanpa worksheet baru.
  - Oracle XE: inspeksi Columns untuk `SYSTEM.AQ$_QUEUES` memuat kolom `NAME`. Hasil kembali ke workspace asal sesudah pindah koneksi. Query katalog tidak tersedia menampilkan `ORA-00942`; sesi masih dapat menjalankan `SELECT 1 FROM DUAL`. Worksheet tidak dieksekusi atau diubah.
  - Replay DFM sebelumnya: 4/4 fixture parser cocok.

### Temuan yang tetap terbuka

Klik biasa pada objek memakai jalur `get_object_detail` lama. Pada fixture yang sama jalur ini dapat gagal dengan `buffer underflow` dan daftar objek juga belum terbukti lengkap. Aksi Inspect yang diperbaiki tidak lagi memulai query detail lama secara tidak perlu. Itu tidak memperbaiki seluruh metadata/decoder driver: jalur detail biasa, LONG/default, seluruh tipe objek dan daftar katalog masih memerlukan reproduksi baseline serta perbaikan tersendiri. Runtime Toad Windows tidak tersedia untuk membuktikan kesetaraan seluruh handler. Checklist QPS 5.439, Editor lanjutan (smart tabs/folding/wrap/autosave/lexer), Refactor/Action Console, Load/Reload Object/Code Insight penuh, Debugger/Profiler/VCS penuh, DBMS Output/TKPROF, Layout tab/Desktop/macro editor, seluruh dialog administrasi per tipe objek, dan audit ikon seluruh form tetap terbuka.
