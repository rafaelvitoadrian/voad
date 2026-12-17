# Arsitektur Toad dan perbedaan VOAD

[Daftar kerja](../todo.md) · [Jendela](#jendela) · [Panel](#panel) · [Eksekusi](#eksekusi) · [Blocking](#blocking) · [Hasil](#hasil) · [Sesi](#sesi) · [Cakupan](#cakupan) · [Uji](#uji)

Audit 13 Desember 2026. Pembanding Toad for Oracle 2020 R2 14.0.75.662 x64 dan VOAD v1.4.18 di `f83d3a7`. Nomor baris merujuk ke [snapshot ini](https://github.com/rafaelvitoadrian/voad/tree/f83d3a75ec3fcf593ac31f820e1c420680cf4eaf). Ringkasan untuk melanjutkan pekerjaan ada di `todo.md`.

**Temuan utama.** VOAD sudah punya job asinkron, tab hasil dan splitter. Memilih tab, membuka panel, memastikan isinya terlihat, serta memberi fokus adalah empat keputusan berbeda. Masalah yang terlihat berkaitan dengan batas ruang antarpanel dan cara hasil dikirim ke dokumen pemilik. Pengujian desktop masih diperlukan untuk memastikan penyebab setiap gejala.

## Bukti

| Sumber | Yang bisa dipastikan | Batas |
|---|---|---|
| DFM | Pohon komponen Delphi, properti tersimpan, relasi Action, event, shortcut dan ikon | Nama handler tidak mengungkap isi fungsi, jumlah thread, SQL dinamis atau urutan panggilan |
| LAY | Profil docking bawaan SQL dan PL/SQL dalam `ClientFiles/User Files` | Pengaturan pengguna bisa menimpanya |
| CHM dan PDF | Alur dan opsi yang dijelaskan Toad 14. Path berakhiran `.htm` di bawah merujuk ke `Toad.chm` | Beberapa perilaku tergantung edisi, konteks dan opsi |
| Gambar dan laporan pengguna | Enam potongan layar, termasuk VOAD dan contoh error Toad. Hasil SELECT harus dibuka manual menurut laporan pengguna | Gambar statis tidak merekam urutan klik atau waktu. Versi modul Toad pada daftar sesi tidak memastikan versi gambar error |
| Rust | Jalur yang dideklarasikan oleh VOAD, termasuk backend Thin, berbeda dari sandbox | Audit ini tidak menjalankan ulang Windows atau Oracle. Tidak ada angka latensi baru |

### Penelusuran langsung hasil reverse engineering

Arsip `toad_1085_dfms.tar.gz` dari `Voad_Extracted_References` berisi resource TPF0 hasil ekstraksi Toad.exe. SHA-256 arsip `712563dfffeec4c36d07edd5de6834b5e6dae056dec7836521dc7f7153f70522`. Identitas executable tercatat di [spesifikasi](toad_reverse_engineering_spec.md). Parser `dfm_parser.py` membaca setiap root dari offset 4 hingga akhir file. Semua 1.085 pohon terbaca tanpa byte tersisa. REA yang dipulihkan tidak menyertakan rekaman interaksi Windows untuk membuktikan perilaku ini. Paket tidak memuat unit implementasi Pascal atau dekompilasi badan handler. Installer asli kemudian diperoleh lewat tautan berbagi. [Analisis REA atas Toad.exe](toad_rea_flow.md) mengonfirmasi seluruh DFM dan menelusuri cabang kode mesin. Cari handler berdasarkan form dan node di [indeks event](toad_rea_handlers.tsv).

| Indeks | Isi dan cara pakai |
|---|---|
| [Form, frame dan modul](toad_forms.tsv) | 1.085 root, hash per file, jumlah node, kelas, event, page, splitter, bar, panel, dan kunci menu Database dari kolom `source_forms` pada [audit](toad_database_skill_audit.tsv). 118 root punya kaitan tersebut. FormStyle kosong tidak menentukan modal atau MDI. |
| [Halaman dan dock](toad_pages.tsv) | 274 root dengan 1.433 node halaman/panel dan 4 string tab. Rinciannya 1.394 TTabSheet, 10 TPage, 7 TcxTabSheet, 18 TdxDockPanel, 4 TdxRibbonTab dan 4 Tabs.Strings termasuk placeholder. Baca parent, active, visibilitas, event dan jumlah turunan. Tab dinamis seperti Errors tidak dapat dihitung dari daftar ini. |
| [Komponen dan event](toad_components.tsv) | 46.610 node termasuk root, 1.420 kelas, 17.712 properti event termasuk event bersarang bernama `*.On…`. Angka ini menghitung deklarasi, sehingga handler yang dipakai ulang bisa muncul berkali-kali. ID lokal adalah urutan preorder per DFM. Parent 0 menandai root. |
| [Schema per tipe](toad_schema_tabs.tsv) | 55 tipe VOAD, kandidat LHS/RHS Toad, tab aktif dan urutan level luar dibanding jalur klik Oracle Thin. Gunakan indeks halaman untuk level dalam. |

`-` berarti nilai tidak diindeks atau tidak dideklarasikan. Label di indeks komponen terbatas ke kontrol navigasi dan aksi tertentu. Properti terpilih tidak mencakup seluruh koleksi, glyph, objek runtime atau bentuk warisan. `ImageIndex` harus ditelusuri ke image list yang benar. ID ordinal ini untuk audit, jangan simpan di preferensi. Gunakan pencarian lokal untuk TSV besar.

```sh
# Dari root repo, tanpa memuat seluruh konteks
awk -F '\t' '$1=="TFORMTOADEDITOR" && ($4=="bbExecute" || $4=="actExecute")' docs/toad_components.tsv
awk -F '\t' '$1=="TSESSIONBROWSERFORM" {print $3,$4,$6,$7}' docs/toad_pages.tsv
awk -F '\t' '$1=="TTOADPAGECONTROLCUSTOMIZEFORM" && $11!="-" {print $4,$11}' docs/toad_components.tsv
awk -F '\t' '$1=="TABLE" || $1=="INDEX"' docs/toad_schema_tabs.tsv
```

Untuk memeriksa properti lain, gunakan `parse_dfm(path)` pada resource asli di `../work/voad-references/extracted/toad_1085_dfms/dfms` atau lokasi pemulihan setara. Telusuri `children` sesuai urutan penyimpanan, lalu `props` milik kontrol, action dan induk. Simpan hasil audit berupa nama, kondisi, skenario dan bukti. Jangan memasukkan data sesi, kredensial atau binary referensi ke repo.

## Jendela

**Jalur kerja** — startup dan profil → login atau workspace → koneksi → jendela alat → dokumen atau objek → panel → tab detail → hasil, status dan aksi. Ini model navigasi untuk membandingkan kedua aplikasi. Urutan event internal Toad belum dikonfirmasi.

| Lapisan | Toad | VOAD dan pekerjaan tersisa |
|---|---|---|
| Startup dan login | `TSTARTUPSETTINGSFORM`, `TFRMOPTIONS.tabStartUp`, `TFRMLOGIN` dengan grid profil, `pcDatabaseChange`, TNS aktif di DFM, Direct, LDAP. `TLOGINEDITFORM` dan `TLOGINTESTFORM` terpisah | [Login](database_login.md), `src/main.rs`, `src/native_ui/login.rs`. Uji profil kosong, pilih, tambah, edit, test, simpan, batal, gagal, reconnect, auto-connect dan pemulihan dokumen. Jangan tampilkan rahasia di log. |
| Shell | `TFRMMAIN` memakai `fsMDIForm` dengan FormCreate, FormShow, FormClose, FormDestroy. CHM `TOAD/About_Customizing_Toad.htm` juga membahas SDI | `src/native_ui.rs` memakai eframe/egui/glow, ConnectionWorkspace, WindowId dan 18 nilai ActiveView termasuk DatabaseTool. Bedakan login, konfirmasi, dialog parameter dan alat MDI. |
| Menu dan toolbar | Delapan TdxBar pada main yaitu Main Menu, Standard, Window Bar, Desktops tersembunyi, Connection Bar, Jump Search, Workspaces dan Toad World. Editor memiliki 11 bar termasuk dua tersembunyi. Beberapa dapat berbagi baris | `render_menu_bar` dan `render_toolbar_and_conn_bar`. Pada gambar 1910 × 1008 ruang kerja SQL baru mulai sekitar y=425, sekitar 42% tinggi jendela terpakai di atasnya. Ini pengamatan satu gambar. Tombol tambahan ada di `native_ui.rs:2085–2093`. |
| Koneksi dan alat | Connection Bar, Window Bar serta tab internal Editor punya konteks berbeda | `native_ui.rs:769, 2123` membuat dan menggambar WindowId::Editor per dokumen. `editor.rs:2165` juga menggambar tab dokumen. Pada gambar dua judul muncul dua kali. Pertahankan ID dan perintah penutupan. Tampilkan satu konteks Editor di bar alat bila daftar worksheet sudah terlihat. |
| Desktop dan workspace | `TFORMCONFIGUREDESKTOP` punya kolom Panel, Show dan Dock Site. `TSAVEDESKTOPFORM` untuk penyimpanan. `TFORMCONFIGURETABS` menyimpan Style, Desktop, Extensions dan pilihan default | `src/native_ui/toolbar.rs:354–463` memulihkan sebagian posisi, pin, split dan Navigator. Simpan pilihan per profil dan validasi versi lama. Pertahankan dokumen kotor dan recovery. Jangan pulihkan job, konfirmasi tulis, password atau hasil lama sebagai hasil baru. |

CHM `TOAD/Show_hide_toolbar.htm`, `Lock_toolbar.htm` dan `Reset_Default_Toolbars.htm` mendukung konfigurasi toolbar. L1 menghapus duplikasi yang terlihat sambil menjaga pemanggilan perintah. Kelompokkan perintah koneksi, dokumen dan eksekusi, prioritaskan Run/Stop saat sempit. Tampilkan pintasan dan status aktif di menu overflow. Cocokkan [toolbar](toad_toolbar_inventory.tsv), [menu kontekstual](toad_context_menu_inventory.tsv) dan [menu Database](toad_database_menu_inventory.tsv) per jalur masuk.

## Panel

**Tiga lapisan pengaturan.** `TFORMTOADEDITOR.pmTabs` menyediakan SQL, PL/SQL, Text, Hex, RMAN, tutup, tutup lainnya, rename, compare, `MultilineTabsClick`, `RotateTabsClick` dan `TabPositionClick` untuk Top/Bottom/Left/Right. Split Left–Right atau Top–Bottom membagi bidang edit dokumen. Dock Site memindahkan panel hasil secara terpisah. PDF `GuideToUsingToadForOracle.pdf` hlm. 140–141 menjelaskan tampilan grup, pemilihan sisi per panel, save/revert/default dan split.

DFM Editor mendeklarasikan 14 panel. Kedua berkas `EditorDesktopLayout_*.lay` memuat Navigator di kiri dan satu kelompok 13 panel di bawah serta lokasi atas/kanan. Urutan berikut hanya panel yang terlihat pada profil tersebut.

| Profil | Panel terlihat dari kiri ke kanan | Seleksi tersimpan |
|---|---|---|
| SQL | Messages, Data Grid, Auto Trace, DBMS Output, Query Viewer, Explain Plan, Script Output | `ActiveChildIndex=1`, Data Grid |
| PL/SQL | Messages, DBMS Output, Call Stack, Breakpoints, Watches, Profiler, PL/SQL Results | `ActiveChildIndex=2`, Call Stack |

Team Coding tersembunyi pada keduanya. Nama Auto Trace di layout muncul sebagai Trace pada contoh. Indeks tersimpan tidak membuktikan kebijakan pindah tab setelah eksekusi.

| Panel atau komponen | Peran dan gap yang harus diuji |
|---|---|
| Navigator, Snippets | `TCODENAVIGATORFRAME` dan Navigator kiri. VOAD memiliki EditorLeftTab dengan Navigator/Snippets. Uji collapse, pin, lompat ke deklarasi dan kembali ke caret. |
| Messages, Data Grid | `TMESSAGESFRAME` dan `TQUERYRESULTSFRAME`. Pohon diagnostik dan data tabular punya siklus hidup berbeda. Lihat [hasil](#hasil). |
| Trace, DBMS Output | `TAUTOTRACEFRAME` membedakan Auto Trace dan SQL Trace. `TDBMSOUTPUTFRAME` memerlukan sesi yang benar. Bedakan disabled, buffer kosong, privilege gagal dan data run sebelumnya. |
| Query Viewer, Explain Plan | `TTHREADEDQUERYVIEWERFORM`, `TSETHREADEDQUERIESFORM`, `TEDITOREXPLAINPLANFRAME`. Pertahankan identitas job dan sesi. Bedakan plan estimasi dan cursor aktual. |
| Script Output | `TSCRIPTOUTPUTFRAME` memiliki Copy, Select All, Clear, Save, Print dan kirim ke Excel. CHM `Debugger/Script_Debugger_Tab.htm` menjelaskan Output, Errors, Grids, History opsional dan environment. Cocokkan aksi tiap subtab. |
| Call Stack, Breakpoints, Watches | Uji stack frame aktif, toggle/enable/disable breakpoint, nilai watch, step, selesai dan exception bersama `plsql_debugger.rs`. |
| Profiler, PL/SQL Results, Team Coding | Pisahkan profil, parameter OUT/cursor dan state VCS. Verifikasi hasil nyata serta lisensi/dependensi terkait. Code Analysis VOAD tetap tersedia. |

VOAD `native_ui.rs:158–250` memakai daftar tetap delapan EditorBottomTab dan dua tab kiri. `ResultsDock` menyediakan Bottom/Top/Left/Right/Floating untuk **seluruh kelompok**. `ResultsPane` menyimpan Docked/Collapsed/Hidden. Periksa juga fullscreen dan pin. Untuk E1 petakan panel ke grup, sisi, ukuran dan visibilitas per desktop. CHM `Options/Editor_-_Display.htm` menjelaskan Lock results tab saat berganti dokumen. Uji terpisah dari perpindahan otomatis ketika query selesai.

**Tab adaptif.** `theme.rs:82–233` sudah punya `tab_strip` dan `modern_tab`. Tinggi nominal 28, label dibatasi lebar 196, area tutup 26. Batas per tombol belum mengatur seluruh baris. Ukur ruang total setelah menyisihkan kontrol tetap, utamakan tab aktif, sediakan daftar lengkap, dan gulir ke tab baru tanpa merebut fokus. Gunakan komponen bersama dengan mode rapat, multiline pilihan pengguna dan navigasi keyboard. Jangan gabungkan dua tingkat navigasi yang berbeda.

## Eksekusi

Pada tabel berikut, ID kontrol lokal mengacu ke `TFORMTOADEDITOR` di [indeks komponen](toad_components.tsv). Contoh jalur yang terbaca langsung adalah `bbExecute` (96) → `Action=actExecute` (230) → `ShortCut=120`, `ImageIndex=33`, `OnExecute=actExecuteExecute`. Hubungan setelah titik itu berasal dari dokumentasi atau kode VOAD.

| Masuk | Kontrak Toad dan bukti | Jalur VOAD serta gap |
|---|---|---|
| F9, Run, menu Execute | `actExecute`. CHM `Editors/Execute_Single_Statements.htm` mengutamakan seleksi. Tanpa seleksi, parser memilih statement atau unit PL/SQL untuk compile di caret. SELECT diambil bertahap | `native_ui.rs:1471 run_statement` → statement_at_cursor → bind_inputs → launch_editor_job. Lebih dari satu rentang ditolak dan disarankan F5. Toad memperingatkan seleksi jamak dapat gagal. Uji komentar, slash, string, caret di batas, unit PL/SQL dan error offset. |
| Bind dan parameter | `TFORMBINDVARIABLES` punya daftar variabel, tipe, direction, literal/environment, nilai, SQL, OK/Cancel | `editor_tools.rs` dan dialog bind. Uji tipe numerik/tanggal, NULL, nama berulang, IN/OUT/IN OUT, batal dan retensi parameter. Jangan substitusi literal untuk bind. |
| Shift+F9 | `actExecuteSnippet` (259), 8312, ikon 18. `Editors/Execute_SQL_Statements_Within_PLSQL.htm` menjelaskan ekstraksi ke jendela baru, penyesuaian sintaks, identifier nonkolom sebagai bind dan nilai awal konstanta | `editor.rs:898` menjalankan snippet pada tab asal, juga lewat Ctrl+Enter. Bandingkan sumber, hasil, variabel lokal dan fokus. Ctrl+H menyorot cuplikan. |
| F5 dan file | `bbExecuteScript` (107) → `actExecuteScript` (289), 116, ikon 264. `actLoadAndExecuteScript` terpisah. `Editors/Execute_Scripts.htm` menjelaskan fetch seluruh hasil, dataset read-only dan tanpa bind F9 | `run_script` → substitution_names → `src/db/editor/script.rs` → Event::Script. Uji `@`, `@@`, path relatif, DEFINE/ACCEPT, slash, SET, SPOOL, WHENEVER SQLERROR, lanjut/berhenti dan beberapa SELECT. Pastikan indeks baris tiap file dan output parsial benar. |
| F9 pada DML, DDL, PL/SQL | Perintah tanpa dataset, compile, eksekusi prosedur dan hasil cursor punya kontrak berbeda | `editor_roundtrip` dan `plsql_debugger.rs`. Bedakan nol baris terpengaruh, kesalahan kompilasi meski DDL diterima Oracle, DBMS Output, parameter OUT dan exception. Verifikasi efek dari sesi kedua pada fixture. |
| EDIT, SELECT dengan ROWID | `Editors/Editable_Resultsets.htm` mensyaratkan hasil dapat diubah, ROWID serta opsi read-only. `TQUERYRESULTSFRAME` memiliki grid, navigator, Pivot, Commit/Rollback, Halt, Export dan kalkulasi | `editor_grid.rs:1317 editable_sql` mengubah EDIT tabel menjadi SELECT dengan VOAD_ROWID. Audit SELECT ROWID eksplisit secara terpisah. Uji insert/update/delete, Post/Revert, batal, konflik, refresh dan pemulihan seleksi. |
| Ctrl+F9 dan Ctrl+E | `actDescribeQuery` (290), 16504. `actExplainPlan` (234), 16453, ikon 24 | `verify_editor_statement` memverifikasi SELECT/DML, `run_explain` memanggil backend terpisah dari job F9. Uji bahwa Verify tidak mengubah data, error ke pemilik, rencana baru mengganti rencana lama dan sesi sesuai pilihan. |
| Debug, run tanpa debug, compile | `actExecutePLSQLDebug`, `actExecutePLSQLNoDebug`, Compile Dependencies/References/All, Step Into/Over/Out, Run to Cursor dan Attach | `plsql_debugger.rs` dan `src/db/debugger.rs`. Uji breakpoint, watch, parameter, privilege, invalidation, stop dan detach tanpa mengganggu koneksi utama. |
| TSR, SQL*Plus, Script Manager | `actExecuteViaQSR`, `actExecuteViaSQLPlus`, `TSCRIPTMANAGERFORM`. CHM `TOAD/Execute_Scripts_With_TSR.htm` dan `TOAD/Execute_SQL_via_SQL_Plus.htm` | TSR eksternal memungkinkan kerja lain. Audit jalur file, banyak koneksi, progress, output, exit code dan executable tidak tersedia. Dukungan subset perintah di F5 belum membuktikan integrasi tersebut. |
| RMAN, Recall, Describe | `actRMANTab`, `actSQLRecall` dan `actDescribe`. F8 membuka Recent/Saved, F4 menjelaskan objek | F5 pada DocumentKind::Rman menuju `run_rman`. Text dan Hex bukan worksheet SQL. Uji pemanggilan eksternal, recalled SQL tetap draft sampai Run, Describe tidak menimpa hasil. |
| Query Builder, browser dan alat | `TFMQUERYBUILDER` punya Query Browser, Generated Query, Query Results dan Messages. Database tools punya konteks dan hasil sendiri | `schema_design.rs:443–466` menawarkan Open in Editor. Lengkapi eksekusi lokal Builder dan opsi thread. Bedakan klik Data, Inspect, refresh alat, compare dan aksi yang mengubah data dari eksekusi worksheet. |

Sumber lanjutan untuk opsi pemisah statement dan shortcut adalah `Options/Execute_Compile.htm` dan [audit shortcut](toad_editor_shortcuts.md). Verifikasi pemilik fokus sebelum F5, F6, F12, Ctrl+Tab atau Esc. Jangan menetapkan Ctrl+Shift+H tanpa bukti.

## Blocking

[Lihat keputusan engine dan dialog modal](toad_rea_flow.md#blocking) untuk melengkapi opsi DFM di bawah.

**Apa yang dikunci saat query berjalan?** Perlu membedakan penguncian perintah selama job aktif, antrean pemakaian satu koneksi, tunggu row lock di Oracle, dan jendela yang gagal menggambar ulang. Keluhan pengguna menjadi kasus uji untuk mode foreground maupun threaded. CHM `Editors/About_Executing_Scripts.htm` menyebut skrip lama dapat menyibukkan Editor. Itu belum menetapkan apakah semua jendela dikunci untuk setiap F9. Jangan meniru hang UI.

### Opsi yang benar-benar ada di TFRMOPTIONS

| DFM dan ID | Arti | Perbandingan |
|---|---|---|
| `chkThread` 607 → `chkThreadClick`, `cbESCCancelsTQ` 618 | Caption menyatakan threaded query membuat sesi terpisah. CHM `Options/Oracle_Transactions.htm` memberi Esc Prompt bawaan / Always / Never ketika threaded, untuk Editor dan Schema Browser Data pada table/view/materialized view | VOAD punya toggle read per workspace. `editor.rs:937` mendahulukan completion lalu cancel job. Uji popup, modal, grid dan pilihan Esc. |
| `cbScriptsUseToadSession` 613 | Skrip memakai sesi utama secara bawaan. Opsi mati membuat sesi latar | Mode read threaded VOAD mengecualikan skrip. Uji perubahan yang belum commit, NLS dan tabel temporer. |
| `rbEPMain` 615, `rbEPSeparate` 616, `rbEPThreaded` 617 | Sesi Explain Plan dapat dipilih. Main dicentang pada DFM | `run_explain` memanggil backend sesi aktif. Uji tiga pilihan dengan schema yang berbeda. |
| `chkSECommitRollback` 150, `cbAutoCommit`, `gbCloseConnections` | Apply ke semua tab threaded mati secara bawaan menurut `Options/Editor_Behavior_Options.htm`. Auto commit DML mati secara bawaan. Penutupan punya Commit, Rollback, Prompt dan Just disconnect | `run_tx_op` memanggil backend aktif. Uji pending transaction, Post grid, close/reconnect dan batas commit implisit DDL Oracle. Jangan asumsikan sesi independen berbagi transaksi. |
| `chkbxRunQueryInThread` 475, `chkStartupScriptThreaded` | Opsi terpisah Query Builder dan skrip startup untuk sesi threaded | Jangan menyamakan dengan satu toggle global. Uji startup gagal, user/schema yang terpilih dan isolasi hasil. |

### Rantai eksekusi VOAD yang dapat diperiksa

1. `native_ui/query_jobs.rs:418–571` menerima sid, editor.id dan job.id. Job aktif kedua pada editor sama ditolak dengan return. Last query dan tampilan grid dibersihkan, sedangkan F5 memilih Script Output. Beri umpan balik saat aksi ditolak.
2. `Viewer::default` memulai threaded mati dan semaphore satu permit per workspace. `rt.spawn` menjalankan future Tokio. Unit ini bisa berpindah thread dan tidak membuktikan satu thread OS per tab. Job nonindependen menunggu permit atau pembatalan lewat `tokio::select!`. Job read independen melewati antrean itu.
3. Klasifikasi independen memerlukan threaded, bukan script, tanpa editable_table, kata pertama SELECT atau WITH dan tanpa substring `FOR UPDATE`. `src/db/oracle_thin/editor.rs:13–70` memeriksa ulang, membuka koneksi, menetapkan CURRENT_SCHEMA dan transaksi READ ONLY. Uji literal, komentar, whitespace multiline, CTE, fungsi dan opsi sesi. Jika klasifikasi meragukan, pertahankan konteks transaksi.
4. Jalur utama memegang `self.conn.lock().await` selama operasi. `query_raw`, commit dan rollback di `src/db/oracle_thin.rs:278,580–585` juga memakai mutex koneksi. `run_tx_op` tidak masuk semaphore job Editor. Refresh Session Browser memanggil `browser_rows → query_raw`. Dengan backend yang sama, tugas async masih bisa saling menunggu. Uji urutan commit terhadap F5 multi-statement dan refresh. Jangan menyimpulkan UI hang dari waktu tunggu koneksi.
5. `editor_roundtrip` memakai `Connection::interruptible` dan sinyal watch. `read_pages` meminta prefetch 1, mengirim metadata saat Page pertama termasuk dataset kosong, lalu fetch 64 per permintaan sampai selesai. `discard_query_cursor` menjadwalkan penutupan cursor. Grid menggambar viewport, tetapi `Viewer::receive` tetap mengakumulasi baris. Uji memori dan waktu ke frame pertama.
6. `AsyncMsg::Workspace(sid, QueryJob(id,event))` meminta repaint. `native_ui.rs:860,1009` memakai channel tanpa batas dan `try_recv` sampai kosong. `receive_workspace_msg` memilih workspace, `Viewer::receive` mencari job aktif dan editor menurut ID. `visible` diambil dari indeks Editor aktif. Periksa apakah jendela yang sedang terlihat benar-benar Editor tersebut sebelum mengubah status atau fokus.
7. `Queued → Running → Fetching → Finished` atau `Error`. Stop dapat masuk `CancelPending` hingga operasi mengembalikan hasil. Jalur batal saat antre bisa langsung berakhir `Cancelled`. Jangan menghapus hasil parsial tanpa penanda atau menyatakan sukses sebelum status terminal. Uji balapan Stop dengan halaman terakhir, kegagalan jaringan dan tutup tab. Jangan replay perintah tulis secara otomatis.

**Query Viewer.** CHM `TOAD/Query_Viewer.htm` mendokumentasikan akses View dan Editor → Desktop. `TSETHREADEDQUERIESFORM.dgQueries` memiliki database, status, waktu mulai/selesai, durasi, jenis, jumlah baris, SQL, splitter dan tab SQL/Error. `TTHREADEDQUERYFILTERFORM` untuk filter. Bandingkan `query_jobs.rs:278–416` untuk urutan, filter aktif, clear inactive, auto-refresh, cari dokumen, salin dan batalkan job yang tepat. Uji juga jalur jendela mandiri saat Editor tidak aktif.

## Hasil

[Callback hasil dan error](toad_rea_flow.md#hasil) menunjukkan kondisi aktivasi yang harus dibandingkan dengan Page pertama VOAD.

**Rekonstruksi gambar error.** Komentar formatter ada pada baris 1. `SELECT * FROM` pada baris 2 bertanda merah di gutter. Panel bawah memilih Messages, subtab Errors berisi kolom Type dan Message. Kelompok yang bisa dilipat bertuliskan Error (1 item) dengan anak Execution dan `ORA-00903: invalid table name`. Kode tersebut berasal dari gambar. Untuk SQL uji lain gunakan kode aktual Oracle.

`TMESSAGESFRAME` menghubungkan `TabControlChange` dan template tersembunyi `vstMessageTemplate` bertipe TVirtualStringTree ke `VSTDblClick` dan `VSTKeyDown`. DFM punya Group Messages, Close Tab/Others/All, Copy, Save, Select All, Restore Tree Defaults serta opsi Ignore. Kapan tab dibuat dan kapan marker hilang masih harus diperiksa saat runtime.

**Penyebab yang terlihat di VOAD.** `EditorTab` mulai dengan teks inisialisasi. `query_jobs.rs:137–271` memilih DataGrid pada Page pertama ketika last_query kosong. Done tanpa halaman memilih Messages. Setiap outcome menambah teks ke `messages` dan error juga memilih Messages. `editor.rs:2928` mengulang semua string dan memeriksa `contains("ERROR")`. `StatementDone` dan `SpoolError` punya jalur tambahan di `native_ui.rs:1096–1139`. Pastikan produsen yang benar-benar digunakan sebelum mengubahnya.

`editor.rs:409–463` hanya menggulir header otomatis pada cabang fokus selain DataGrid. `editor.rs:2240–2258,2885–2928` mengatur render panel dan floating secara terpisah. Memilih enum DataGrid saja belum menjamin hasil terlihat. Ini menjelaskan kemungkinan gejala pengguna, namun belum mengisolasi satu penyebab di mesin pengguna.

| Peristiwa | Kontrak penerimaan VOAD Q2–Q6 |
|---|---|
| Run mulai | Simpan identitas koneksi, jendela, dokumen, job, revisi teks, rentang eksekusi dan sumber file. Tandai busy hanya pada pemilik dan bersihkan diagnostik run sebelumnya sesuai kebijakan riwayat. |
| SELECT halaman pertama | Pilih dan buka Data Grid sekali, pulihkan ukuran dan sisi terakhir, pastikan header terlihat, pertahankan fokus ketik. Nol baris tetap menampilkan kolom dan keadaan kosong. Jangan buka floating tertutup di atas dokumen lain. |
| Halaman lanjut dan Done | Tambah baris, total dan durasi tanpa memaksa kembali ke grid setelah pengguna memilih Trace. Ketika pengguna pindah alat, simpan hasil di asal dan tampilkan saat kembali. |
| Sukses tanpa dataset | Jumlah row dan waktu ke status. DBMS Output, Trace, Explain dan hasil script masing-masing ke panel sendiri. Sukses tidak menambah error atau memaksa Messages. |
| Gagal saat parse, execute atau fetch | Ungkap Messages → Errors milik dokumen. Simpan jenis, kode, teks, statement, baris/kolom bila tersedia dan kelompok per run. Tandai data parsial. Pisahkan warning compile, error script dan kegagalan alat. |
| Lompat ke sumber | Petakan offset Oracle ke buffer asli termasuk seleksi, komentar formatter, CRLF, Unicode, beberapa statement dan file include. Jika lokasi tidak tersedia, gunakan rentang statement yang diketahui dan jangan mengarang kolom. Jika revisi berubah, jangan menandai baris baru yang salah. |
| Cancel, putus, retry | Pisahkan permintaan cancel dari konfirmasi. Batalkan marker usang setelah perbaikan berhasil. Jangan sembunyikan galat jaringan asli. Tutup atau buka ulang tab tidak boleh menerima hasil request lama. |

Uji opsi Lock results tab secara eksplisit bersama dock, collapsed, hidden, floating, fullscreen, pin dan pemulihan workspace. Pisahkan **reveal** panel dari fokus keyboard dan perubahan dokumen aktif.

## Sesi

[Peta Session Browser](toad_rea_flow.md#sesi) menghubungkan F5, F6, Cancel, Flip dan sebelas tujuan detail ke alamat kode.

Buka Database → Monitor → Session Browser. Sumber utama `TSESSIONBROWSERFORM` memiliki 943 node, 38 halaman termasuk subtab, 6 splitter dan 163 deklarasi event. Akar memiliki `FormActivate`, `FormCloseQuery`, `FormCreate`, `FormDestroy`, `FormResize` dan `FormShow`. `Timer1.Enabled=False` dan `OnTimer=Timer1Timer` hanya menyatakan kondisi desain. Gunakan [indeks halaman](toad_pages.tsv), CHM `Session_Browser/Session_Browser_Overview.htm`, `Flip_the_Session_Browser_Layout.htm` dan halaman `*_Details.htm` bersama [implementasi VOAD](session_browser.md).

### Layout dan interaksi

**Perubahan sejak matriks awal, v1.4.28.** Di Sessions, VOAD memakai pemisah tersendiri untuk Open Cursors dan Waits. Pada TSESSIONBROWSERFORM, dfsSplitter1 dan dfsSplitter8 masing-masing berukuran 10 dengan alTop. Subtab PageControl4 di atas dan PageControl12 di bawah memakai PageControl1Change (0x5d49e20). Perubahan baris Open Cursors menuju 0x5d771b0, Full SQL in Grid menuju 0x5d70790. Copy dan Load in Editor memakai indeks 96 dan 2. Lihat [petunjuk](session_browser.md#layout-and-refresh). Pergantian panel saat pendek dan pencarian subtab adalah adaptasi VOAD. Splitter di Locks utama, detail Locks dan Waits utama masih perlu dikerjakan.

| Bukti Toad | VOAD 1.4.18 | Perbaikan dan verifikasi |
|---|---|---|
| `PageControl3` (3) → `tsSessions` → `dfsSplitter2` (5) alLeft dan `Panel1.PageControl1` (7) alClient. `tbFlipFormLayout` (368), ikon 118, `tbFlipFormLayoutClick`. Bantuan menempatkan daftar kiri, detail kanan, lalu Flip ke atas/bawah | `session_browser.rs:34,841–858,945` memilih vertical=true sehingga daftar di atas. Flip mengganti menjadi daftar kiri. Keduanya sudah resizable. Default 52% tinggi atau 55% lebar, minimum 130 atau 300, batas maksimum bisa selebar atau setinggi ruang tersedia | S1–S2. Terapkan dua minimum berdasarkan tinggi header, toolbar dan isi. Tampilkan handle dan preview dock. Simpan rasio tersendiri untuk masing-masing orientasi. Tambahan drag bebas dan sisi terbalik adalah permintaan VOAD. DFM ini hanya membuktikan splitter dan Flip. |
| `PageControl1` bertipe TToadPageControl, aktif tsSession, `PageControl1Change`. `PageControl12` di Current Statement bertab bawah. `PageControl4` di Open Cursors terpisah | `render_details:1622` membungkus sebelas tab. `render_sql_inspection:1845` meletakkan pilihan subtab sebelum isi lalu aksi. `max(70)` pada tinggi SQL tidak menjamin 70 piksel terlihat jika induk memotongnya. Gambar memperlihatkan aksi tanpa teks SQL yang terbaca | S2. Jadikan isi SQL prioritas, pertahankan akses Copy/Load, kelompokkan aksi jarang dipakai, sediakan overflow satu baris. Jika dua panel tidak muat, sediakan peralihan daftar/detail yang mempertahankan seleksi dan cara kembali. |
| Splitter internal `dfsSplitter8` Waits, `dfsSplitter1` Open Cursors, `dfsSplitter6` User Locks detail, `dfsSplitter5` User Locks utama, `dfsSplitter3` Waits utama. Semuanya alTop | Contoh grid Current Waits dan Open Cursors memakai tinggi 125 di `session_browser.rs:1709–1774` | Uji drag dan ukuran minimum setiap pasangan. Satu splitter luar tidak menyelesaikan subpanel dalam. |
| F5 `tbRefreshClick` ikon 88, F6 `tbRefreshDetailClick` ikon 67. `tbCancelClick` ikon 65 berbeda dari `tbCancelSQLClick` ikon 225 | `cancel_read:358` mengganti generasi dan membiarkan pembacaan Oracle selesai agar socket tetap sinkron. `load_sessions:519`, `load_session_detail:548` dan inspeksi SQL memakai ID terpisah | Bedakan batalkan tampilan, interupsi query Editor dan aksi pada sesi Oracle sasaran. Hindari refresh menumpuk dan status refresh bocor ke Editor. |
| Klik kanan Configure didokumentasikan untuk hide, rename, reorder. Form bersama `TTOADPAGECONTROLCUSTOMIZEFORM` menyimpan Default Caption, New Caption dan Visible | `render_session_browser_dialogs:2132–2178` langsung mengubah preferensi. Tab aktif dinonaktifkan untuk hide, checkbox dan panah per baris, tanpa draft OK/Cancel, rename atau scroll eksplisit | S3. Buka salinan, validasi, simpan setelah OK, Cancel/× membuang draft. Sediakan pilihan pengganti saat tab aktif disembunyikan. Verifikasi aturan tab wajib saat runtime. |

Form konfigurasi bersama mendeklarasikan `btnAllClick` (89), `btnOneClick` (90, kecuali default), `btnAlphaClick` (154), `btnDefaultClick` (235), `btnUpClick`, `btnDownClick`, `sbTopClick` dan `sbBottomClick`. Hint menyebut Ctrl+Up/Down, Ctrl+T/B. `pmRestore` membedakan caption, visibility, order dan semua. DFM ini kandidat pola untuk kontrol TToadPageControl. Penggunaan semua aksi oleh setiap host perlu dibuktikan.

### Empat halaman utama

| Halaman | Struktur Toad | Jalur VOAD dan uji |
|---|---|---|
| Sessions | Daftar/tree, sesi sendiri berwarna merah menurut CHM, grup, kolom, filter dan detail | `render_sessions`. Uji filter bawaan/kustom, uji filter sebelum simpan, grup paralel, pilihan jamak, kolom, perubahan urutan, auto-refresh dan hilangnya target. Gunakan indikator tambahan selain warna. |
| Locks | User/System, User → Blocked locks/Blocking locks. PageControl6 dan 10 | `render_lock_view(false)`. Uji blocker dan waiter dari dua koneksi disposable, lompat ke identitas benar dan refresh sesudah lock dilepas. |
| RBS Usage | Transaksi dan rollback segment agregat | `render_rbs`. Uji transaksi aktif, tidak ada transaksi, navigasi ke sesi dan privilege ditolak. |
| Waits | `pcWaits` dengan Last 60 seconds, By Session dan By Wait | `render_waits_view`. Uji baseline sampel awal, delta, unit waktu, hide idle, pergantian interval dan kegagalan sampel. |

### Sebelas tab detail Sessions

Data acuan di kolom kedua berasal dari CHM dan nama DFM. Cocokkan dengan `src/db/oracle_thin/session_browser.rs` dan `src/native_ui/session_browser.rs`. Nama view menunjukkan sumber data, bukan teks SQL internal yang berhasil dipulihkan.

| Tab | Struktur atau sumber | Yang perlu diverifikasi di VOAD |
|---|---|---|
| Session | V$SESSION, PageControl7, Multi/Single di bawah | Satu dan banyak SID, field/value, Include V$Sesstat Data, perubahan pilihan saat refresh |
| Process | V$PROCESS, PageControl8, Multi/Single | Pemetaan alamat proses per instance dan proses yang berakhir saat refresh |
| IO | V$SESS_IO, PageControl9, Multi/Single | Nilai kosong berbeda dari nol. Periksa urutan dan hubungan dengan sesi |
| Waits | V$SESSION_WAIT dan V$SESSION_EVENT | Current Waits, event, saran, unit dan resize bagian bawah |
| Current Statement | Satu sesi. Statement/Explain Plan/Information, PageControl12 | Nol, satu, banyak target. SQL lengkap, SQL ID dan child, teks kedaluwarsa, format, copy, buka di Editor, SGA dan tuning. Bedakan plan cache dari Explain as connected user |
| Open Cursors | V$OPEN_CURSOR untuk satu/banyak sesi. Full Statement/Explain Plan/Information, PageControl4 | Full SQL in Grid, cursor terpilih, SQL ID sama pada dua sesi, child berbeda, fetch dan stale result |
| Access | V$ACCESS | Objek yang sedang diakses per sesi. Bedakan filter kosong dan privilege gagal |
| Locks | V$LOCK, User/System, Blocked/Blocking, PageControl5 dan 11 | `render_lock_view(true)` dibatasi target. Jangan campur dengan agregat utama |
| RBS Usage | SYS.V_$TRANSACTION dan SYS.V_$ROLLNAME | Data transaksi pilihan, rollback, hasil kosong dan drill-down yang benar |
| Long Ops | V$SESSION_LONGOPS | Progres, satuan, estimasi tersisa, selesai dan perpindahan target |
| Statistics | V$SESSTAT | Statistik per sesi, nama, nilai, sort, multi-select dan perbedaan dari statistik SQL |

**Pemilik data.** Pada jalur Thin, `browser_view` memilih GV$ untuk RAC atau V$ dengan instance lokal. `key_where` menggabungkan instance, SID, serial dan container. Sejak v1.4.27, Oracle 11g memakai container 0. `browser_rows` membuka satu cursor dengan prefetch satu baris dan membaca hingga 64 baris setiap fetch sampai batas grid. Perubahan pada view dinamis masih perlu diuji dengan beban lintas instance. Simpan SQL ID/child dan nomor request bersama kunci sesi jika relevan. Tolak hasil setelah seleksi berubah. Batasi ulang target sebelum konfirmasi aksi, tampilkan hasil per sesi. `TSESSIONBROWSERFILTERFORM`, `TSESSIONBROWSERFILTERSFORM`, `TSESSIONBROWSERFILTERTESTFORM`, `TSESSIONBROWSERTRACEOPTIONS` dan `TSESSBDISCONNECTCONFRMFORM` adalah dialog pendukung yang perlu dibandingkan.

**Responsivitas.** `save_session_browser_settings:499` melakukan serialisasi pada alur render dan menulis SQLite sinkron jika berbeda. `render_sql_inspection` memformat teks saat cache kosong. Ukur kedua jalur, termasuk SQL panjang dan perubahan preferensi beruntun. Bila berpengaruh, gabungkan penyimpanan dan pindahkan format ke worker dengan hasil terikat identitas SQL serta versi opsi.

## Cakupan

### Schema Browser

`TFRMOBJECTS.pagObjects` mendeklarasikan 58 halaman termasuk tabNone, Favorites, recycle dan kelompok administratif. `ActivePage=tabPacks` hanya seleksi desain. Jumlah ini tidak berpadanan satu per satu dengan 55 tipe VOAD. [Matriks 55 tipe](toad_schema_tabs.tsv) mengaitkan 44 tipe ke kandidat form RHS berdasarkan nama dan struktur. Sebelas lainnya belum dipastikan. Kaitan tipe seperti PACKAGE BODY dan keluarga JAVA harus diuji. Kolom `different_labels` adalah selisih label satu arah, termasuk sinonim dan beda kapitalisasi. Periksa semantik sebelum menganggap fitur hilang.

**[v1.4.36](voad_1_4_36.md)** menambah urutan tab untuk 43 tipe termasuk Policies dan Auditing pada Table, dan memisahkan Role Grants dari Granted To. Lihat kolom thin_pages terbaru. Tabel berikut adalah catatan historis.

**Jalur klik biasa pada v1.4.33.** load_object_detail di native_ui.rs memanggil get_object_detail. ObjectDetailLoaded memeriksa request dan mempertahankan tab valid saat Refresh RHS atau memilih tab awal saat ganti objek jika Inspect tidak aktif. schema_browser.rs menyaring tab menggunakan preferensi dan memilih tab pertama yang masih terlihat saat diperlukan. Matriks mencatat urutan sebelum penyaringan.

| Kasus | DFM | Klik biasa di VOAD Thin |
|---|---|---|
| Table | Columns aktif, 14 tab | Sampai 12 tab termasuk Partitioning, Synonyms, Referential serta Stats/Size bersyarat. Policies dan Auditing masih terbuka. |
| View dan Materialized View | 12 tab View dimulai dari Columns. 13 tab MV dimulai dari Indexes | Tab awal sesuai deklarasi. View menghasilkan sembilan tab dan MV sepuluh. Periksa query MV, log, audit, relasi Uses dan urutan tab tambahan. |
| Index | Columns, Constraints, Partitioning, Usage, Script | Kelima tab tersebut dan Info. Uji pemilik lain, Usage, partisi nyata dan operasi per tab. |
| Procedure, Function, Package, Package Body dan Trigger | TFRMPROCOBJECT punya Source, Arguments, Uses, Used By, Errors, Grants, Code Role Grants, Synonyms, Auditing. Trigger punya Source, Columns, Errors | Source, Script, Errors dan Deps (Used By). Periksa pemisahan spec dan body, urutan sumber dan keterkaitan trigger. |
| Program | TFRMPROGRAMOBJECT mulai dari Info | [Info, Arguments, Jobs, Grants, Script](voad_1_4_30.md). Aksi Enable/Disable dan keyboard Jobs masih terbuka. |
| Hierarchy | TFRMHIERARCHYOBJECT mulai dari Data | [Columns, Data, Uses, Used By, Info, Grants, Script](voad_1_4_31.md). Uji dialog dan kontrol lanjutan masih terbuka. |
| Attribute Dimension | TFRMATTRIBUTEDIMENSIONOBJECT mulai dari Info | [Info, Uses, Used By, Grants, Script](voad_1_4_32.md) |
| Analytic View | TFRMANALYTICVIEWOBJECT mulai dari Columns | [Columns, Data, Uses, Used By, Info, Grants, Script](voad_1_4_32.md). Data diambil saat tab dibuka. |
| User | TFRMUSEROBJECT mulai dari System Privileges | [11 halaman baca](voad_1_4_33.md). Hak langsung terpisah dari role. Pohon pewarisan, kontrol dan dialog perubahan masih terbuka. |
| 41 tipe lain | Verifikasi per form | Info dan Script. Cocokkan dengan profil bersih serta tersimpan. ActivePage hanya deklarasi desain. |

**Inspect.** schema_actions::object_actions menyusun query terpisah. Pilihan pengguna menambah satu tab hasil kontekstual. Ketersediaannya tidak menambah halaman permanen di jalur klik biasa. Pada v1.4.29 make_grid menampilkan kegagalan sebagai tab error. Hasil kosong dari driver masih perlu dibandingkan dengan data nyata. Lihat [pengukuran dua jalur](voad_1_4_29.md). Uji filter, empat gaya LHS, F12, refresh RHS, hak akses dan respons terlambat per koneksi.

### Layar lain dan jejak pekerjaan

| Area VOAD | Bukti dan pemeriksaan berikutnya |
|---|---|
| Database Browser, Tablespaces, Health Check, Object Search | Telusuri [audit per route](toad_database_skill_audit.tsv) ke nama DFM, halaman, action dan kontrol. Uji scope koneksi, parameter, refresh, error per view, navigasi objek, perubahan dan pemulihan seleksi. |
| Query Builder dan ER Diagram | `schema_design.rs`. Bedakan pemilihan tabel, join, validasi, SQL yang dibuat, eksekusi lokal, layout diagram, open/save dan ekspor. |
| Create Object, Compare, Import/Export, Diagnose, DatabaseTool | [Pemetaan alat](toad_tool_tabs.tsv) memuat 117 tab. Ada 97 asosiasi nama dan 14 dengan caption berbeda. Enam hubungan belum terbukti yaitu Collection, Object, Queue Table, Role, Table as Flat File dan SQL Tracker. Periksa wizard, validasi, Next/Back/Finish, Stop dan efek nyata. |
| Database Administer, Monitor, Optimize, Report, Spool | [130 entri audit Database](toad_database_skill_audit.tsv) dan [9.511 baris kontrol](toad_database_controls.tsv) tumpang tindih dengan tab alat. Jangan menjumlahkannya. Contoh ASM punya Disk Groups dengan detail, Clients, Space History, IO History. NLS memisahkan Session/Instance/Database. SGA memisahkan SQL/Explain Plan/Sessions. |
| Team Coding, Unit Testing dan Automation | Bedakan status VCS, hasil utPLSQL dan action otomatis yang benar-benar dieksekusi dari konfigurasi lokal. Uji gagal, batal, riwayat dan pemulihan. |
| Options, menu, dialog dan toolbar | `TFRMOPTIONS` berisi 45 halaman desain. Bandingkan pencarian, default, Apply, Cancel, restart dan dependensi antarpilihan. Petakan menu utama termasuk View, Debug, Unit Testing, Rerun dan User Profile yang tidak tampak pada gambar VOAD. Uji visibilitas kontekstual, fokus dan pintasan sebelum menyimpulkan tidak tersedia. |

Gunakan [sisa gap](toad_remaining_gaps.md), [audit Editor dan Session](toad-editor-session-audit.md) serta [audit QPS](toad_formatter_qps_audit.md). Untuk setiap komponen yang ditindaklanjuti, catat `DFM / parent / kontrol → Action / handler → kondisi → pemilik VOAD → aksi → hasil → bukti`. Status awal untuk yang hanya terindeks adalah **belum dibandingkan secara fungsional**.

## Uji

Matriks di bawah adalah pekerjaan berikutnya, belum hasil pengujian. Gunakan profil bersih dan profil lama, data sintetis pada Oracle XE disposable, dua koneksi A/B, dua worksheet A1/A2, Session Browser dan Query Viewer. Catat versi, opsi, DPI dan jenis koneksi. Hilangkan identitas dan teks SQL sensitif dari dokumentasi.

| ID | Langkah | Bukti yang harus disimpan |
|---|---|---|
| Q1–Q3 | Jalankan `SELECT 1 AS n FROM dual`, ulang dengan `WHERE 1=0`, statement invalid baris kedua, lalu sukses lagi. Ulang via menu, tombol dan F9 dengan panel tersembunyi, dock kanan, ukuran pendek, seleksi dan CRLF | Urutan Page/Done/Error, dokumen, tab, visible rect, fokus, marker, nomor baris, teks asli Oracle, isi Errors dan status. Bandingkan pada Toad dan VOAD. |
| Q4–Q6 | Untuk threaded OFF lalu ON, jalankan operasi cukup lama. Coba Run lagi, mengetik, pindah A2, pindah B, refresh Session Browser, commit, Stop dan tutup. Ulangi untuk F5 dan penantian lock terkendali | Catat per aksi apakah diterima, dicegah dengan alasan, diantrekan, atau UI tidak repaint. Ukur SID, waktu menunggu, respons Cancel, operasi berikutnya dan transaksi. Jangan menganggap satu mode mewakili mode lainnya. |
| E1–E3 | Pindah SQL/PLSQL, ubah sisi panel, kunci hasil, restore. Uji bind, script dua SELECT + gagal, EDIT tabel fixture, explain dan debug | Tab yang terlihat, jumlah grid, sumber baris error, pemilik sesi dan efek perubahan sebelum dan sesudah rollback. |
| L1–L3, S1–S3 | Uji 1910 × 1008, 1366 × 768 dan 680 × 480 pada skala 100/125/150%, terang/gelap, judul panjang dan 20 tab. Geser splitter sampai batas, Flip, ubah sisi, ubah urutan dan nama tab lalu Cancel/OK/restart | Tinggi area SQL dan detail, tab aktif dapat diakses dengan mouse/keyboard, kontrol tidak terpotong, screenshot sebelum dan sesudah, rasio serta fallback ukuran kecil. |
| S4, SB1, Audit1–Audit3 | Ubah pilihan saat fetch, hilangkan objek atau sesi fixture, tolak privilege, tutup lalu buka ulang alat, ulangi klik biasa vs Inspect | Kunci target, request, hasil, error lokal, tidak ada kebocoran status, bukti per tipe dan aksi. Catat yang memerlukan RAC, fitur/lisensi atau executable lain. |
| Perf1 | Rekam input OS hingga frame visual berikutnya saat mengetik, klik, pindah tab, resize, drag, Stop dan scroll pada hasil besar. Pisahkan waktu antre, database, halaman pertama dan selesai | Per interaksi laporkan jumlah sampel, median, p95 dan maksimum sebelum/sesudah. Target maksimum 200 ms. Timestamp repaint yang diminta atau waktu SQL saja tidak memenuhi pengukuran. Lihat [baseline desktop lama](desktop_redesign.md). |

Perubahan dokumentasi ini tidak mengubah UI. Untuk implementasi berikutnya jalankan pengujian positif dan negatif, pemeriksaan build serta verifikasi sesuai [SKILL](../SKILL.md). Perbarui [todo](../todo.md) per bukti, tanpa mengulang rilis lama.
