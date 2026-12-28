# Menu Database Toad 14 dan VOAD

[v1.4.56](voad_1_4_56.md) mencakup pemilihan cabang kondisi dan alias Query Builder, PDB, zona waktu Space Manager, warna ER, alternatif predikat, bind, Schema Browser dan perbandingan hasil. Lihat laporan untuk bukti per aksi dan batas uji.

[Query Builder v1.4.55](voad_1_4_55.md) menambah pengelolaan CTE, beberapa subquery dan daftar fungsi, operator serta kolom. Lihat pemetaan kontrol dan hasil pengujian desktop serta XE pada laporan tersebut.

[v1.4.54](voad_1_4_54.md) memperluas impor visual subquery, operasi PDB, pemeriksaan hak Scheduler, pengaturan halaman ER dan alternatif predikat. Lihat batas pengujian XE dan Windows sebelum menutup tugas induk.

[v1.4.52](voad_1_4_52.md) menambah ekspresi lintas skema, format ER dan PDF Unicode, izin dan kalender Space Manager, wizard PDB serta pencarian alternatif SQL. [Pemetaan 12 form dan 1.206 node](toad_database_52.tsv) memisahkan padanan parsial dan kontrol yang masih perlu dicocokkan.

Referensi Toad for Oracle 14.0.75.662 berasal dari ItemLinks TFRMMAIN dan action TDMCOMMONACTIONS. Hierarki mencakup 144 entri, dengan 130 aksi dan 14 menu/submenu. Urutan, caption dan separator dipertahankan.

Resource TFRMMAIN.dfm memiliki SHA-256 `b4c2994ab48237497c9a7392f1ce05cb66fc53e3d271710130d916251e19d745`. TDMCOMMONACTIONS.dfm memiliki SHA-256 `2e26e2c2d1ab6b247c5f5403016e103f46961eaa25b4a7900685ab9bcb709367`.

[Inventaris TSV](toad_database_menu_inventory.tsv) mencatat handler eksekusi/update, shortcut, indeks ikon serta kondisi enabled/checked/visible yang dideklarasikan. Kolom baseline_status menyimpan kondisi sebelum pekerjaan ini.

Audit terbaru terhadap aturan skill ada pada [audit kepatuhan Database](toad_database_skill_audit.md), dengan 130 aksi dan inventaris kontrol per form. Jalur yang berfungsi dan tab terpisah belum berarti seluruh kontrol, ikon, wizard dan alurnya setara dengan Toad.

[Pembaruan v1.4.51](voad_1_4_51.md) menambah desktop empat sisi, ukuran panel, preset lokal dan pemilihan tab berdasarkan hasil Query Builder. Pemetaan masih parsial untuk seluruh alur Toad.

[Pembaruan v1.4.50](voad_1_4_50.md) mencakup skema kolektor terpisah, kategori dan cetak ER, kartu self-join, blok SQL bertingkat serta tujuh alat lainnya. [Inventaris 17 form](toad_database_50.tsv) menyimpan identitas DFM dan event yang tersedia.

[Pembaruan v1.4.49](voad_1_4_49.md) menambahkan Space Manager, reclaim, shrink dan forecast. Lihat [inventaris DFM](toad_space_manager_49.tsv).

[Pembaruan v1.4.48](voad_1_4_48.md) merinci sepuluh fitur prioritas. [Inventaris kontrol](toad_database_48.tsv) mencatat form, action, event, ikon dan RVA yang diketahui. Kesetaraan penuh belum diverifikasi.

## Jalur eksekusi

Semua 130 aksi memiliki dispatch. Sebanyak 117 alat memakai tab dokumen MDI sendiri: 97 workflow v1.4.11, enam alat diagnosis dan empat belas aksi Create/Compare/Import/Export yang sebelumnya berbagi halaman. Hasil dan parameter berada di tab asal, per koneksi. Tidak ada renderer floating untuk alat-alat ini atau alur Run Live Diagnostic Query in Editor. Lihat [audit tab alat](toad_tool_tabs.md). Pilihan yang memerlukan koneksi mengikuti status koneksi.

Form operasi menyimpan state per koneksi dan mengabaikan hasil request yang sudah ditutup atau diganti. Parameter wajib, pilihan enumerasi, nama objek, angka, SELECT untuk ekspor, dan tujuan file divalidasi. Operasi tulis memerlukan review dan konfirmasi. Koneksi read-only menolak operasi tulis sebelum eksekusi. Perubahan parameter membatalkan pratinjau SQL sebelumnya.

Oracle DDL dapat melakukan commit implisit. Operasi bertahap melaporkan langkah gagal dan menyatakan kemungkinan bahwa langkah sebelumnya sudah selesai. Form menyediakan Cancel operation. Cancel tidak membatalkan DDL yang sudah selesai atau otomatis menghentikan job server yang sudah dilepas.

Data Pump memakai DBMS_DATAPUMP di server. Start job memulai dan melepas job, kemudian status dapat dibaca melalui Data Pump Job Manager. Ekspor/impor klasik, SQL*Loader dan TKProf menjalankan utilitas terpasang menggunakan argv terpisah. Ekspor/impor klasik dan SQL*Loader memakai alias Oracle Net dengan external password store. Error proses, timeout dan pembatalan diteruskan ke form.

File laporan dibuat dengan create_new agar file yang sudah ada tetap tersedia. Dokumentasi HTML meng-escape metadata dan source serta tidak menyertakan tab data tabel.

## Cakupan per aksi

| Menu | Implementasi |
| --- | --- |
| Database/Editor | Editor |
| Database/Schema Browser | Schema Browser |
| Database/Administer/ASM Manager | ASM Manager MDI: Disk Groups with Disks/Attributes/Templates/Operations/Files/User Groups/Usage details, Clients and sampled Space/IO History |
| Database/Administer/Audit Objects | Inspect object auditing, enable/disable audited operations |
| Database/Administer/Audit SQL / Sys Privs | Inspect, enable and disable statement/system privilege auditing |
| Database/Administer/Multiple Object Privileges | Inspect grants, grant/revoke privileges across selected objects and grantees |
| Database/Administer/NLS Parameters | Session, Instance and Database grids; Edit/OK/Cancel dan refresh setelah perubahan parameter yang dapat diubah |
| Database/Administer/Oracle Parameters | Grid/filter/instance; Change Setting dengan SESSION/SYSTEM, Memory/SP File/Both, Comment dan Reset |
| Database/Administer/Redo Log Manager | Inspect members, switch/checkpoint, add/drop log groups |
| Database/Administer/Tablespaces | Datafiles and tempfiles, autoextend, reclaim and shrink, scheduled history and linear forecast |
| Database/Compare/Data | Compare Data MDI with independent source/target table names and typed differences |
| Database/Compare/Multiple Tables | Compare actual table row values and display changed/source-only/target-only rows |
| Database/Compare/Databases | Compare tablespaces, users, roles, profiles and directories across active connections |
| Database/Compare/Data Duplicates | Find duplicate values using selected GROUP BY columns and counts |
| Database/Compare/Schemas | Compare Schemas MDI with typed differences and synchronization script |
| Database/Compare/Single Objects | Compare normalized object DDL between schemas |
| Database/Create/Constraint | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/DB Link | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Index | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Table | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Tablespace | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/User | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/View | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Scheduler/Chain | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Scheduler/DBMS Job | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Scheduler/Job | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Scheduler/Job Class | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Scheduler/Program | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Scheduler/Schedule | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Scheduler/Window | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Scheduler/Window Group | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Analytic View | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Attribute Dimension | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Audit Policy | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Cluster | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Collection... | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Context | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Dimension | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Hierarchy | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/In Memory Join Group | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Materialized View | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Materialized View Log | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Object... | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Policy | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Policy Group | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Queue | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Queue Table | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Refresh Group | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Redaction Policy | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Sequence | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Synonym... | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Transformation | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Trigger | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Schema/Zone Map | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Non-Schema/CDB Resource Plan | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Non-Schema/Credential | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Non-Schema/Directory | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Non-Schema/Edition | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Non-Schema/Flashback Archive | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Non-Schema/Library | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Non-Schema/Pluggable Database... | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Non-Schema/Profile | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Non-Schema/Resource Consumer Group | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Non-Schema/Resource Plan | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Non-Schema/Role | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Non-Schema/Rollback Segment | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Create/Non-Schema/Unified Audit Policy | Type-specific MDI form, validated Oracle DDL/PLSQL, review and direct execution |
| Database/Diagnose/Alert Log Viewer | Alert Log Viewer MDI: recent messages with hour, text and row-limit filters |
| Database/Diagnose/Code Analysis | 13 local rules, open documents, rule groups, navigation, CSV and print |
| Database/Diagnose/DB Health Check | 16 Oracle checks, category presets, thresholds, reports, comparisons and print |
| Database/Diagnose/LogMiner | Add redo log, start by SCN, read redo/undo SQL, end mining |
| Database/Diagnose/Log Switch Frequency Map | Log Switch Frequency Map MDI: daily/hourly map and ordered log history |
| Database/Diagnose/Segment Advisor (OEM) | Create, execute, report and clean up a Segment Advisor task |
| Database/Diagnose/Spotlight Cloud | Open configured HTTPS Spotlight Cloud console |
| Database/Diagnose/Tablespace Map | Inspect physical extent allocation by file, block and segment |
| Database/Diagnose/TKProf Wizard | Execute installed TKProf with trace input, output report and sort criteria |
| Database/Diagnose/Trace File Browser | Inspect database diagnostic locations and open local trace files |
| Database/Diagnose/Undo Advisor (OEM) | Read undo statistics and configure retention |
| Database/Export/Data Pump Export | Start Oracle DBMS_DATAPUMP schema export with dump/log files |
| Database/Export/Data Subset Wizard | Export a selected query as CSV, JSON or INSERT statements |
| Database/Export/Export DDL | Export DDL MDI with selected types/names and savable script |
| Database/Export/Export File Browser | Read Data Pump dump-file header metadata with GET_DUMPFILE_INFO |
| Database/Export/Export Utility Wizard | Run installed Oracle exp using an Oracle Net wallet alias |
| Database/Export/Generate Database Script | Export accessible schema definitions across database owners |
| Database/Export/Generate Schema Script | Export selected schema object definitions |
| Database/Export/Table as Flat File... | Export a query as CSV, JSON or INSERT statements |
| Database/Import/Data Pump Import | Start Oracle DBMS_DATAPUMP schema import and table-exists action |
| Database/Import/Generate Data | Generate Data MDI with validated target and row count |
| Database/Import/Import Table Data | Import Table Data MDI using the shared CSV parser and INSERT generation |
| Database/Import/Import Utility Wizard | Run installed Oracle imp using an Oracle Net wallet alias |
| Database/Import/SQL*Loader Wizard | Run installed SQL*Loader with control/data/log/bad files |
| Database/Import/Data Pump Job Manager | Inspect Data Pump jobs, attach, stop or resume a selected job |
| Database/Monitor/ADDM/AWR Reports (OEM) | Generate an AWR text report or create/report/clean up an ADDM task |
| Database/Monitor/ASH Browser (OEM) | Read recent ASH samples with a time interval |
| Database/Monitor/AWR Browser (OEM) | Inspect snapshots and create an Oracle AWR snapshot |
| Database/Monitor/Database Browser | 22 sections, multi-connection overview, seven charts and guarded PDB actions |
| Database/Monitor/Database Monitor | Read current database metrics and refresh |
| Database/Monitor/Database Probe | Inspect current and maximum Oracle resource consumption |
| Database/Monitor/Index Monitoring | Inspect index usage and enable/disable index monitoring |
| Database/Monitor/Instance Manager | Inspect Oracle instances across GV$INSTANCE |
| Database/Monitor/Session Browser | Session Browser |
| Database/Monitor/SGA Trace/Optimization | SGA Trace/Optimization MDI: SQL, cached Explain Plan and Sessions |
| Database/Monitor/StatsPack Browser | Inspect installed PERFSTAT snapshots |
| Database/Monitor/SQL Tracker | Inspect current cumulative SQL execution metrics |
| Database/Monitor/Top Session Finder | Rank session CPU, logical reads and physical reads |
| Database/Optimize/Advanced SQL Optimization... | Plan estimates, alternative SQL files, confirmed batch benchmarks and Quest launcher |
| Database/Optimize/Analyze Objects | Gather schema or table statistics using DBMS_STATS |
| Database/Optimize/Auto Optimize SQL | Run DBMS_SQLTUNE for a selected SQL ID and read its recommendations |
| Database/Optimize/DBMS Auto Index | Inspect automatic indexing configuration and set its mode |
| Database/Optimize/DBMS Redefinition Wizard | Check/start/copy dependents/synchronize/finish/abort DBMS_REDEFINITION |
| Database/Optimize/Estimate Table/Index Size | Estimate table/index allocation through DBMS_SPACE |
| Database/Optimize/Explain Plan | Cursor cache, print preview, tree, DBMS_XPLAN, two graphics, SVG and VOAD XML |
| Database/Optimize/Oracle Tuning Advisor (OEM) | Run Oracle SQL Tuning Advisor after checking Management Pack access |
| Database/Optimize/Pinned Code | Inspect object cache and keep/unkeep stored code |
| Database/Optimize/Profiler Analysis | Profiler Analysis MDI: Runs, Units and Lines |
| Database/Optimize/Rebuild Multiple Objects | Rebuild selected indexes with per-step error reporting |
| Database/Optimize/Rebuild Table | Move a table to the chosen tablespace and maintain indexes |
| Database/Optimize/Repair Chained Rows | Inspect chained/migrated row counters and perform a table move with index maintenance |
| Database/Optimize/Resource Plan Scheduling | Schedule resource-plan activation through DBMS_SCHEDULER |
| Database/Report/Code Road Map | Traverse Oracle object dependencies with cycle protection |
| Database/Report/ER Diagram | Relationships, neighbors, keys, saved layout, dictionary and relationship print, Graphviz and SVG |
| Database/Report/Code Analysis Metrics History | Analyze stored source and retain up to 1000 metric observations |
| Database/Report/HTML Schema Doc Generator | Generate HTML schema documentation with escaped metadata and source |
| Database/Report/HTML Database Doc Generator | Generate HTML documentation across accessible database schemas |
| Database/Report/Master Detail Browser | Read master rows, inspect FK mappings and query selected detail rows |
| Database/Report/Query Builder | SELECT import into visual joins, aggregation, compound SQL and preview |
| Database/Report/Reports Manager | Generate CSV or JSON reports from a validated SELECT |
| Database/Report/Sensitive Data Protection Search | Find sensitive column names/comments using an Oracle LIKE pattern |
| Database/Spool SQL/Spool SQL to Screen | Filter, print, remove selected entries, send SQL to Editor, optional catalog SQL and scalar binds |
| Database/Spool SQL/Spool SQL to File | Exclusive file lock, row counts, duration, size rotation and filtered SQL export |

## Verifikasi

- Tes builder mencakup 97 definisi baru dan setiap operasi pada formnya, termasuk input wajib, pilihan tidak sah, identifier, password dengan huruf besar/kecil, SQL untuk ekspor dan file output yang sudah ada.
- Tes menu memeriksa semua 130 dispatch, kondisi koneksi, urutan dan separator. Form baru dirender dengan input egui pada tema Light/Dark dan ukuran 680 × 480 serta 1440 × 900. Hasil request lama tidak menimpa form terbaru.
- Fixture Oracle XE 21c membuat constraint, collection, object type, cluster, directory, profile, Scheduler chain/job/program/schedule/job class/window/window group, materialized view/log, serta AQ queue/table. Pembacaan katalog memeriksa parameter, redo, index usage, instance, metrics, resource limit, SQL/session statistics, dependencies, master/detail dan pencarian metadata.
- Fixture tambahan mengubah parameter sesi, menjalankan estimasi DBMS_SPACE untuk tabel/index, grant dan revoke, audit objek serta mengaktifkan/menonaktifkan index monitoring.
- Fixture Data Pump mengekspor schema uji, membaca header dump, menghapus tabel fixture dan mengimpor kembali satu baris dari dump. Pengujian Management Pack memeriksa penolakan setelah akses pack dinonaktifkan di root fixture.
- Pengujian Desktop memeriksa menu Scheduler bertingkat, form Job, validasi nama wajib, pratinjau perubahan, pembatalan dan tema Light/Dark.

## Batas bukti dan dependensi

DFM menetapkan struktur dan pengikatan event. Implementasi native ini menyediakan operasi yang dicatat dalam tabel. Kesetaraan seluruh opsi dialog dan perilaku runtime Delphi memerlukan pengujian terpisah pada Toad. Status mdi-tool mencatat jalur alat dan penyajian MDI, bukan kesetaraan seluruh opsi wizard Toad.

Oracle XE tidak menyediakan seluruh fitur enterprise Oracle. ASM, CDB resource plan, automatic indexing, zone maps, redaction, serta advisor dan data dictionary tertentu bergantung pada versi, edisi, lisensi dan hak akun. Management Pack access diperiksa sebelum AWR/ASH/ADDM/SQL Tuning. Keberhasilan laporan pada instance berlisensi belum diverifikasi.

Auto Optimize SQL memakai Oracle SQL Tuning Advisor. Advanced SQL Optimization membandingkan estimasi dua plan Oracle dalam tab tersendiri. SQL asli atau alternatif dapat dikirim ke Quest. Mesin optimizer Quest dan Spotlight Cloud memerlukan instalasi atau layanan eksternal. Browser dump menyediakan metadata header. Database Probe menampilkan resource limits, StatsPack menampilkan snapshot, dan Sensitive Data Search menelusuri metadata kolom/komentar. Mode dialog dan kedalaman analisis ini berbeda dari produk Toad.

Spool SQL mencatat Editor dan operasi alat yang tercantum di [audit v1.4.47](voad_1_4_47.md). Sejak v1.4.48, sebagian query katalog dan bind skalar Editor dapat disertakan lewat pengaturan opsional.

### Menjalankan pengujian

`cargo test --locked` menjalankan pengujian tanpa database. Dua tes `oracle_database_menu_` bersifat opt-in dan memerlukan Oracle XE disposable pada `127.0.0.1:11521`, service `XEPDB1` dan `XE`, pengguna SYSTEM, serta password melalui `VOAD_MENU_ORACLE_PASSWORD`. Keduanya membuat objek dan job, menjalankan DDL, serta mengubah sementara konfigurasi Management Pack pada fixture. Jalankan hanya pada instance pengujian yang dapat dibuang.

```sh
cargo test --locked oracle_database_menu_ -- --ignored --test-threads=1
```
