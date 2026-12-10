# Menu Database Toad 14 dan VOAD

Referensi Toad for Oracle 14.0.75.662 berasal dari ItemLinks TFRMMAIN dan action TDMCOMMONACTIONS. Hierarki mencakup 144 entri, dengan 130 aksi dan 14 menu/submenu. Urutan, caption dan separator dipertahankan.

Resource TFRMMAIN.dfm memiliki SHA-256 `b4c2994ab48237497c9a7392f1ce05cb66fc53e3d271710130d916251e19d745`. TDMCOMMONACTIONS.dfm memiliki SHA-256 `2e26e2c2d1ab6b247c5f5403016e103f46961eaa25b4a7900685ab9bcb709367`.

[Inventaris TSV](toad_database_menu_inventory.tsv) mencatat handler eksekusi/update, shortcut, indeks ikon serta kondisi enabled/checked/visible yang dideklarasikan. Kolom baseline_status menyimpan kondisi sebelum pekerjaan ini.

## Jalur eksekusi

Semua 130 aksi memiliki dispatch. Sebanyak 97 aksi yang sebelumnya dinonaktifkan sekarang membuka form native dengan parameter dan operasi Oracle atau utilitas yang sesuai. Handler Unavailable sudah dihapus. Pilihan yang memerlukan koneksi mengikuti status koneksi.

Form operasi menyimpan state per koneksi dan mengabaikan hasil request yang sudah ditutup atau diganti. Parameter wajib, pilihan enumerasi, nama objek, angka, SELECT untuk ekspor, dan tujuan file divalidasi. Operasi tulis memerlukan review dan konfirmasi. Koneksi read-only menolak operasi tulis sebelum eksekusi. Perubahan parameter membatalkan pratinjau SQL sebelumnya.

Oracle DDL dapat melakukan commit implisit. Operasi bertahap melaporkan langkah gagal dan menyatakan kemungkinan bahwa langkah sebelumnya sudah selesai. Form menyediakan Cancel operation. Cancel tidak membatalkan DDL yang sudah selesai atau otomatis menghentikan job server yang sudah dilepas.

Data Pump memakai DBMS_DATAPUMP di server. Start job memulai dan melepas job, kemudian status dapat dibaca melalui Data Pump Job Manager. Ekspor/impor klasik, SQL*Loader dan TKProf menjalankan utilitas terpasang menggunakan argv terpisah. Ekspor/impor klasik dan SQL*Loader memakai alias Oracle Net dengan external password store. Error proses, timeout dan pembatalan diteruskan ke form.

File laporan dibuat dengan create_new agar file yang sudah ada tetap tersedia. Dokumentasi HTML meng-escape metadata dan source serta tidak menyertakan tab data tabel.

## Cakupan per aksi

| Menu | Implementasi |
| --- | --- |
| Database/Editor | Editor |
| Database/Schema Browser | Schema Browser |
| Database/Administer/ASM Manager | ASM diskgroup inspection |
| Database/Administer/Audit Objects | Inspect object auditing, enable/disable audited operations |
| Database/Administer/Audit SQL / Sys Privs | Inspect, enable and disable statement/system privilege auditing |
| Database/Administer/Multiple Object Privileges | Inspect grants, grant/revoke privileges across selected objects and grantees |
| Database/Administer/NLS Parameters | Database NLS inspection |
| Database/Administer/Oracle Parameters | Inspect parameters, ALTER SESSION or ALTER SYSTEM with scope selection |
| Database/Administer/Redo Log Manager | Inspect members, switch/checkpoint, add/drop log groups |
| Database/Administer/Tablespaces | Tablespaces |
| Database/Compare/Data | Per-table Compare Data |
| Database/Compare/Multiple Tables | Compare actual table row values and display changed/source-only/target-only rows |
| Database/Compare/Databases | Compare tablespaces, users, roles, profiles and directories across active connections |
| Database/Compare/Data Duplicates | Find duplicate values using selected GROUP BY columns and counts |
| Database/Compare/Schemas | Compare Schemas |
| Database/Compare/Single Objects | Compare normalized object DDL between schemas |
| Database/Create/Constraint | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/DB Link | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Index | DDL review in Create Object |
| Database/Create/Table | DDL review in Create Object |
| Database/Create/Tablespace | DDL review in Create Object |
| Database/Create/User | DDL review in Create Object |
| Database/Create/View | DDL review in Create Object |
| Database/Create/Scheduler/Chain | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Scheduler/DBMS Job | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Scheduler/Job | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Scheduler/Job Class | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Scheduler/Program | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Scheduler/Schedule | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Scheduler/Window | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Scheduler/Window Group | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Analytic View | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Attribute Dimension | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Audit Policy | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Cluster | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Collection... | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Context | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Dimension | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Hierarchy | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/In Memory Join Group | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Materialized View | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Materialized View Log | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Object... | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Policy | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Policy Group | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Queue | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Queue Table | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Refresh Group | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Redaction Policy | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Sequence | DDL review in Create Object |
| Database/Create/Schema/Synonym... | DDL review in Create Object |
| Database/Create/Schema/Transformation | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Schema/Trigger | DDL review in Create Object |
| Database/Create/Schema/Zone Map | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Non-Schema/CDB Resource Plan | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Non-Schema/Credential | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Non-Schema/Directory | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Non-Schema/Edition | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Non-Schema/Flashback Archive | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Non-Schema/Library | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Non-Schema/Pluggable Database... | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Non-Schema/Profile | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Non-Schema/Resource Consumer Group | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Non-Schema/Resource Plan | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Non-Schema/Role | DDL review in Create Object |
| Database/Create/Non-Schema/Rollback Segment | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Create/Non-Schema/Unified Audit Policy | Type-specific native form, validated Oracle DDL/PLSQL, review and execution |
| Database/Diagnose/Alert Log Viewer | Alert log inspection |
| Database/Diagnose/Code Analysis | Code Analysis |
| Database/Diagnose/DB Health Check | Health Check |
| Database/Diagnose/LogMiner | Add redo log, start by SCN, read redo/undo SQL, end mining |
| Database/Diagnose/Log Switch Frequency Map | Log switch query |
| Database/Diagnose/Segment Advisor (OEM) | Create, execute, report and clean up a Segment Advisor task |
| Database/Diagnose/Spotlight Cloud | Open configured HTTPS Spotlight Cloud console |
| Database/Diagnose/Tablespace Map | Inspect physical extent allocation by file, block and segment |
| Database/Diagnose/TKProf Wizard | Execute installed TKProf with trace input, output report and sort criteria |
| Database/Diagnose/Trace File Browser | Inspect database diagnostic locations and open local trace files |
| Database/Diagnose/Undo Advisor (OEM) | Read undo statistics and configure retention |
| Database/Export/Data Pump Export | Start Oracle DBMS_DATAPUMP schema export with dump/log files |
| Database/Export/Data Subset Wizard | Export a selected query as CSV, JSON or INSERT statements |
| Database/Export/Export DDL | Export DDL |
| Database/Export/Export File Browser | Read Data Pump dump-file header metadata with GET_DUMPFILE_INFO |
| Database/Export/Export Utility Wizard | Run installed Oracle exp using an Oracle Net wallet alias |
| Database/Export/Generate Database Script | Export accessible schema definitions across database owners |
| Database/Export/Generate Schema Script | Export selected schema object definitions |
| Database/Export/Table as Flat File... | Export a query as CSV, JSON or INSERT statements |
| Database/Import/Data Pump Import | Start Oracle DBMS_DATAPUMP schema import and table-exists action |
| Database/Import/Generate Data | Synthetic INSERT generation |
| Database/Import/Import Table Data | CSV import SQL generation |
| Database/Import/Import Utility Wizard | Run installed Oracle imp using an Oracle Net wallet alias |
| Database/Import/SQL*Loader Wizard | Run installed SQL*Loader with control/data/log/bad files |
| Database/Import/Data Pump Job Manager | Inspect Data Pump jobs, attach, stop or resume a selected job |
| Database/Monitor/ADDM/AWR Reports (OEM) | Generate an AWR text report or create/report/clean up an ADDM task |
| Database/Monitor/ASH Browser (OEM) | Read recent ASH samples with a time interval |
| Database/Monitor/AWR Browser (OEM) | Inspect snapshots and create an Oracle AWR snapshot |
| Database/Monitor/Database Browser | Database Browser |
| Database/Monitor/Database Monitor | Read current database metrics and refresh |
| Database/Monitor/Database Probe | Inspect current and maximum Oracle resource consumption |
| Database/Monitor/Index Monitoring | Inspect index usage and enable/disable index monitoring |
| Database/Monitor/Instance Manager | Inspect Oracle instances across GV$INSTANCE |
| Database/Monitor/Session Browser | Session Browser |
| Database/Monitor/SGA Trace/Optimization | Top SQL inspection |
| Database/Monitor/StatsPack Browser | Inspect installed PERFSTAT snapshots |
| Database/Monitor/SQL Tracker | Inspect current cumulative SQL execution metrics |
| Database/Monitor/Top Session Finder | Rank session CPU, logical reads and physical reads |
| Database/Optimize/Advanced SQL Optimization... | Quest file/clipboard handoff |
| Database/Optimize/Analyze Objects | Gather schema or table statistics using DBMS_STATS |
| Database/Optimize/Auto Optimize SQL | Run DBMS_SQLTUNE for a selected SQL ID and read its recommendations |
| Database/Optimize/DBMS Auto Index | Inspect automatic indexing configuration and set its mode |
| Database/Optimize/DBMS Redefinition Wizard | Check/start/copy dependents/synchronize/finish/abort DBMS_REDEFINITION |
| Database/Optimize/Estimate Table/Index Size | Estimate table/index allocation through DBMS_SPACE |
| Database/Optimize/Explain Plan | Oracle Explain Plan |
| Database/Optimize/Oracle Tuning Advisor (OEM) | Run Oracle SQL Tuning Advisor after checking Management Pack access |
| Database/Optimize/Pinned Code | Inspect object cache and keep/unkeep stored code |
| Database/Optimize/Profiler Analysis | Profiler run inspection |
| Database/Optimize/Rebuild Multiple Objects | Rebuild selected indexes with per-step error reporting |
| Database/Optimize/Rebuild Table | Move a table to the chosen tablespace and maintain indexes |
| Database/Optimize/Repair Chained Rows | Inspect chained/migrated row counters and perform a table move with index maintenance |
| Database/Optimize/Resource Plan Scheduling | Schedule resource-plan activation through DBMS_SCHEDULER |
| Database/Report/Code Road Map | Traverse Oracle object dependencies with cycle protection |
| Database/Report/ER Diagram | ER Diagram |
| Database/Report/Code Analysis Metrics History | Analyze stored source and retain up to 1000 metric observations |
| Database/Report/HTML Schema Doc Generator | Generate HTML schema documentation with escaped metadata and source |
| Database/Report/HTML Database Doc Generator | Generate HTML documentation across accessible database schemas |
| Database/Report/Master Detail Browser | Read master rows, inspect FK mappings and query selected detail rows |
| Database/Report/Query Builder | Query Builder |
| Database/Report/Reports Manager | Generate CSV or JSON reports from a validated SELECT |
| Database/Report/Sensitive Data Protection Search | Find sensitive column names/comments using an Oracle LIKE pattern |
| Database/Spool SQL/Spool SQL to Screen | Editor execution log |
| Database/Spool SQL/Spool SQL to File | Editor execution log to file |

## Verifikasi

- Tes builder mencakup 97 definisi baru dan setiap operasi pada formnya, termasuk input wajib, pilihan tidak sah, identifier, password dengan huruf besar/kecil, SQL untuk ekspor dan file output yang sudah ada.
- Tes menu memeriksa semua 130 dispatch, kondisi koneksi, urutan dan separator. Form baru dirender dengan input egui pada tema Light/Dark dan ukuran 680 × 480 serta 1440 × 900. Hasil request lama tidak menimpa form terbaru.
- Fixture Oracle XE 21c membuat constraint, collection, object type, cluster, directory, profile, Scheduler chain/job/program/schedule/job class/window/window group, materialized view/log, serta AQ queue/table. Pembacaan katalog memeriksa parameter, redo, index usage, instance, metrics, resource limit, SQL/session statistics, dependencies, master/detail dan pencarian metadata.
- Fixture tambahan mengubah parameter sesi, menjalankan estimasi DBMS_SPACE untuk tabel/index, grant dan revoke, audit objek serta mengaktifkan/menonaktifkan index monitoring.
- Fixture Data Pump mengekspor schema uji, membaca header dump, menghapus tabel fixture dan mengimpor kembali satu baris dari dump. Pengujian Management Pack memeriksa penolakan setelah akses pack dinonaktifkan di root fixture.
- Pengujian Desktop memeriksa menu Scheduler bertingkat, form Job, validasi nama wajib, pratinjau perubahan, pembatalan dan tema Light/Dark.

## Batas bukti dan dependensi

DFM menetapkan struktur dan pengikatan event. Implementasi native ini menyediakan operasi yang dicatat dalam tabel. Kesetaraan seluruh opsi dialog dan perilaku runtime Delphi memerlukan pengujian terpisah pada Toad. Status native-workflow mencatat keberadaan implementasi kode.

Oracle XE tidak menyediakan seluruh fitur enterprise Oracle. ASM, CDB resource plan, automatic indexing, zone maps, redaction, serta advisor dan data dictionary tertentu bergantung pada versi, edisi, lisensi dan hak akun. Management Pack access diperiksa sebelum AWR/ASH/ADDM/SQL Tuning. Keberhasilan laporan pada instance berlisensi belum diverifikasi.

Auto Optimize SQL memakai Oracle SQL Tuning Advisor. Advanced SQL Optimization menggunakan handoff Quest yang sudah ada. Mesin optimizer Quest dan Spotlight Cloud memerlukan instalasi atau layanan eksternal. Browser dump menyediakan metadata header. Database Probe menampilkan resource limits, StatsPack menampilkan snapshot, dan Sensitive Data Search menelusuri metadata kolom/komentar. Mode dialog dan kedalaman analisis ini berbeda dari produk Toad.

Spool SQL tetap mencatat operasi Editor. Pencatatan seluruh SQL internal dari setiap browser dan detail bind belum tercakup.

### Menjalankan pengujian

`cargo test --locked` menjalankan pengujian tanpa database. Dua tes `oracle_database_menu_` bersifat opt-in dan memerlukan Oracle XE disposable pada `127.0.0.1:11521`, service `XEPDB1` dan `XE`, pengguna SYSTEM, serta password melalui `VOAD_MENU_ORACLE_PASSWORD`. Keduanya membuat objek dan job, menjalankan DDL, serta mengubah sementara konfigurasi Management Pack pada fixture. Jalankan hanya pada instance pengujian yang dapat dibuang.

```sh
cargo test --locked oracle_database_menu_ -- --ignored --test-threads=1
```
