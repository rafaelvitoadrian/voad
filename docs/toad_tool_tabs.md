# Tab alat Database — v1.4.12

## Perubahan alur

117 alat Database memakai tab dokumen MDI, sejajar dengan Editor, Schema Browser dan Session Browser. Cakupannya adalah 97 workflow yang ditambahkan pada v1.4.11, enam alat diagnosis, dan empat belas aksi Create/Compare/Import/Export yang sebelumnya memakai halaman gabungan. Menu dan toolbar membuka tab yang sesuai. Membuka ulang alat yang sama mengaktifkan tab yang sudah ada.

Setiap alat menyimpan parameter, operasi, hasil, status, pilihan grid dan request per koneksi. Operasi Oracle berjalan melalui OracleBackend dan hasilnya dikirim ke tab asal. Tab yang ditutup membatalkan worker yang mendukung pembatalan dan membuang hasil terlambat; membuka tab tersebut kembali tidak menerima hasil request sebelumnya. DDL yang sudah selesai dan job server yang sudah dilepas tetap mengikuti semantik Oracle.

Refresh tidak membuat worksheet atau mengisi Results milik Editor. Alur `Run Live Diagnostic Query in Editor` dihapus. F5 memperbarui alat diagnosis dan operasi Inspect/Refresh. Ctrl+Tab dan Ctrl+Shift+Tab berpindah antarjendela MDI; Ctrl+F4 menutup jendela aktif, dengan penjagaan dokumen Editor yang belum disimpan.

Workspace menyimpan identitas tab, parameter dan operasi. Password, hasil query, request berjalan dan konfirmasi tulis tidak disimpan. Workspace lama dengan Diagnose, Create Object, Compare atau Import/Export dimigrasikan ke tab alat awal yang sesuai. ID/operasi alat yang tidak dikenal ditolak sebelum workspace aktif diganti.

## Struktur diagnosis dari referensi

| Alat | Struktur yang diterapkan | Referensi |
| --- | --- | --- |
| ASM Manager | Disk Groups dengan grid grup dan detail Disks, Attributes, Templates, Operations, Files/Directories/Aliases, User Groups, Usage; halaman Clients, Space History, IO History | TASMFORM.dfm |
| NLS Parameters | Session, Instance, Database | TFRMNLSPARAMS.dfm |
| SGA Trace/Optimization | SQL, Explain Plan dari cursor, Sessions; pemilihan SQL ID dari grid | TFRMTRACE.dfm |
| Alert Log Viewer | Grid pesan, rentang jam, batas jumlah pesan dan filter teks | TALERTLOGFORM.dfm |
| Log Switch Frequency Map | Peta harian per thread dengan 24 kolom jam, serta grid riwayat | TFRMLOGSWITCH.dfm |
| Profiler Analysis | Runs, Units dan Lines memakai tabel DBMS_PROFILER; pemilihan run dari grid | TTDPROFILEANALYSISFORM.dfm dan TPROFILERFRAME.dfm |

Space History dan IO History ASM menyimpan sampel yang diambil selama tab terbuka, maksimal 1000 baris per halaman. Sampel bukan riwayat server sebelum tab dibuka. Oracle tanpa ASM dapat mengembalikan grid kosong. Profiler memerlukan tabel hasil DBMS_PROFILER dan hak baca yang sesuai.

Dialog login, Find/Replace dan konfirmasi yang memang berupa dialog tetap terpisah dari tab dokumen.

## Inventaris dan batas bukti

[Inventaris tab](toad_tool_tabs.tsv) mencatat 117 alat dan sumber form yang telah dikaitkan. 111 alat memiliki asosiasi DFM bernama; enam asosiasi form masih belum ditetapkan, sedangkan entri menu/action-nya sudah tersedia. Caption dan urutan halaman di DFM adalah bukti statis. Mayoritas FormStyle diwarisi dan tidak ditulis di file; hal itu tidak membuktikan jenis jendela runtime Delphi.

Implementasi MDI mengikuti arahan pengguna. Keterkaitan form tidak membuktikan seluruh kontrol dan opsi wizard Toad telah direplikasi. Cakupan operasi per aksi dan dependensi Oracle Enterprise/Quest tetap dijelaskan dalam [inventaris menu Database](toad_database_menu.md).

## Verifikasi

- Semua 117 alat dibuka dua kali dan tetap memiliki satu tab per alat; renderer diuji pada Light/Dark serta 680 × 480 dan 1440 × 900 tanpa area Window mengambang.
- Tes mencakup input tiap jenis, data CSV, pilihan halaman, penutupan/pembatalan, hasil terlambat, perpindahan koneksi, workspace dan pengecualian password.
- Fixture Oracle XE 21c memeriksa semua halaman query diagnosis yang tercantum, termasuk view ASM yang kosong pada XE, serta Create Table/View/Index/Sequence/Synonym/Trigger/Role dan Compare Data.
- Tes aplikasi terhubung ke XE memakai F5 untuk ketiga halaman NLS, mengalihkan tab selama request berjalan, lalu memastikan hasil berada di tab NLS sementara SQL, Results dan jumlah worksheet Editor tetap sama.
- Pengujian ASM pada XE membuktikan validitas query dan penanganan hasil kosong. Aktivitas disk ASM dan pengukuran IO pada instance ASM belum diuji.

Pemeriksaan Desktop memakai build native v1.4.12 pada 1180 × 812 dan 680 × 478. Create Table dieksekusi di Sandbox tanpa worksheet tambahan; NLS dan ASM dibuka pada koneksi XE. Klik halaman NLS, refresh F5, navigasi Ctrl+Tab dan penutupan Ctrl+F4 diperiksa di jendela aplikasi, pada Light/Dark.
