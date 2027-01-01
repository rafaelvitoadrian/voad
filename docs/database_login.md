# Database Login

## Profil pada build pengembangan setelah v1.4.56

Profil baru tidak menyimpan kata sandi. **Test** hanya menguji login. Untuk menyimpan kata sandi pilih **Manage connections → Edit Login Record → Save Password → Post**. Windows memakai Credential Manager. Linux memerlukan Secret Service aktif, keyring yang terbuka, dan `/usr/bin/secret-tool` (paket `libsecret-tools` di Debian/Ubuntu). Mode portable memakai penyimpanan OS yang sama. Menyalin folder tidak memindahkan kata sandi.

Cadangkan direktori data secara privat sebelum upgrade. Profil lama tetap terdaftar. VOAD tidak membuka password lama secara otomatis. Masukkan kembali kata sandi dan simpan profil dengan pilihan yang diinginkan untuk mengganti rekaman lama. Rekaman yang belum disimpan ulang dan cadangan lama masih dapat memuat data terenkripsi versi sebelumnya. Jika keyring terkunci, buka kuncinya atau masukkan ulang sandi tanpa menyimpannya. Periksa pesan kegagalan penghapusan dan bersihkan entri VOAD yang tertinggal di pengelola sandi OS. Jangan membagikan file profil, hasil ekspor, riwayat SQL atau workspace.

## Jika muncul Login worker stopped during authentication

Gunakan [v1.4.34 atau lebih baru](https://github.com/rafaelvitoadrian/voad/releases/tag/v1.4.34). Tutup VOAD dan jalankan EXE portable baru di folder yang sama agar profil di `voad-data` tetap terbaca. Gunakan profil lama, klik Test sekali lalu Connect jika berhasil. Periksa versi pada baris terbaru log. Perbaikan ini tidak memerlukan perubahan kata sandi atau kebijakan keamanan Oracle.

Pada v1.4.33 akun dengan verifier 11G dapat menerima tantangan 32 byte dari server baru. Driver lama berhenti sebelum mengirim jawaban autentikasi. Pesan itu sendiri belum cukup untuk memastikan penyebab pada setiap server. Mulai v1.4.34 periksa juga `reason` jika ada. Nilai `worker_stopped` berarti tugas internal berhenti. Nilai `protocol` menunjukkan kesalahan protokol, `unsupported_verifier` berarti format belum didukung, sedangkan `credentials` dan `authentication` menunjukkan penolakan atau kegagalan autentikasi. Jika masih gagal, simpan baris log terbaru dan pesan GUI tanpa kata sandi. Jangan mengulangi percobaan berkali-kali.

## Jika Test atau Connect terus berputar

Mulai v1.4.26, **Test** memeriksa login tanpa membuka Editor. Setelah tes sukses, klik **Connect** untuk mulai bekerja. Kedua tombol memakai batas 15 detik per percobaan sampai sesi siap. Bila server diam, VOAD mengembalikan kendali ke dialog. Percobaan yang kedaluwarsa tidak disimpan dan tidak bisa membuka Editor belakangan.

1. Di **Direct**, masukkan host dan port listener yang diberikan DBA. Pilih **Service Name** atau **SID** sesuai konfigurasi listener. Keduanya bisa berbeda. Di **more**, kosongkan **Instance Name** kecuali DBA meminta instance khusus. Pilih TCP atau TCPS sesuai server.
2. Klik **Test** sekali. Jika gagal, baca pesan merah. Untuk portable, buka folder EXE yang sedang dijalankan, lalu buka `voad-data\logs\login.log`. Pada instalasi Windows biasa gunakan `%APPDATA%\Voad\logs\login.log`. File dibuat setelah percobaan selesai jika direktori dapat ditulisi. Log lama diputar ke `login.log.1` pada ukuran 1 MiB.
3. Periksa kolom `stage` dan `result` pada baris terbaru. Contoh berikut berarti koneksi TCP berhasil dibuka tetapi VOAD belum menerima balasan Oracle Net yang menyelesaikan tahap listener.

```text
2026-12-14T11:36:30.004Z v1.4.26 test stage=listener ms=15002 result=timeout
```

| Tahap | Yang perlu diperiksa |
|---|---|
| profile, TNS, LDAP, configuration | Profil lokal, alias, konfigurasi jaringan atau wallet |
| DNS/TCP | Alamat, port, VPN dan rute dari komputer pengguna |
| TLS | Konfigurasi TCPS dan sertifikat |
| listener | Listener Oracle, service atau SID, port TCP atau TCPS |
| OOB, protocol, datatypes | Negosiasi driver dengan server dan perangkat jaringan perantara |
| authentication | Autentikasi. Timeout saja tidak membuktikan kata sandi salah |
| module, instance | Autentikasi sudah lewat. Operasi penyiapan sesi sedang berjalan |

`ready` menunjukkan sesi siap sebelum penyimpanan profil. Waktu dalam UTC, durasi dalam milidetik. Log login mencatat tahap dan kode numerik jika tersedia. Log ini tidak menyimpan nama pengguna, host, kata sandi, SQL atau teks mentah dari server. Untuk bantuan, cukup kirim baris terakhir. Jangan bagikan database profil, wallet atau kata sandi.

Uji Oracle 11g menggunakan XE 11.2.0.2.0 dengan protokol 314. Versi 11.1 dan konfigurasi produksi lain belum terverifikasi. Beberapa alat DBA memerlukan view dari versi Oracle yang lebih baru.

## Connection management

Click **New connection**. Choose **Manage connections** for the administration toolbar and table. Select a saved login to restore its user, connection settings and masked password. **Save Pwd** enables password storage. If the record has no stored credential, enter the password and use **Connect**, or use **Edit Login Record → Post**. In development builds after v1.4.56, clear **Save Pwd** to remove the OS credential and disable **Auto Connect**. When migrating from v1.4.56, re-enter the password and explicitly opt in to storage. The published v1.4.56 build still uses local encryption.

The toolbar provides **Add Login Record**, **Add Login Records** (the adjacent dropdown), **Edit**, **Delete**, **Test Connections**, **Connection Bar Button Order**, **Import**, **Export**, **TNSPing**, **TNSNames Editor** and **Refresh**. Drag a login column header onto the strip above the grid to group it. Double-click a connection to open it. Test authenticates without opening a workspace or changing history. Portable exports can include passwords encrypted with an explicit passphrase.

- **TNS** resolves the selected alias using `tnsnames.ora`. Use **Send to Direct tab** to copy the resolved host, port, service or SID, protocol and instance.
- **Direct** accepts service name or SID. **more** reveals TCP/TCPS, instance name and the TLS wallet path.
- **LDAP** resolves `orclNetDescString` for an alias under `DEFAULT_ADMIN_CONTEXT`. Configure `DIRECTORY_SERVERS` in `ldap.ora`, or supply `DIRECTORY_SERVER_URL=ldaps://directory.example.org:636` to require TLS. Directory lookups are anonymous. A resolved `host:port/service` also works.
- **Execute action upon connection** accepts a local SQL script and an optional JSON object of string substitutions. Only successfully authenticated sessions run actions, and imported records require actions to be enabled again.

Run `cargo test` for storage and form validation. The opt-in `oracle_login_check_save_reopen_and_connect` test authenticates against Oracle XE, reopens the SQLite store, authenticates using the restored password, rejects invalid credentials and SID, and validates the effect of removing the saved password. Set `VOAD_TEST_LOGIN_TNS_ALIAS` and `VOAD_TEST_LOGIN_LDAP_ALIAS` to include alias resolution in that test.

## Redesain desktop

Login memakai satu dialog yang mengisi viewport. Pilih profil di daftar kiri atau klik ganda untuk menyambung. Klik kanan untuk menguji, menyalin identitas, mengedit atau menghapus profil. Tombol tambah membuka formulir profil. **Manage connections** membuka tabel pengelolaan dengan pengelompokan, sortir, kolom, urutan, simpan sandi, impor, ekspor dan toolbar asli. **Back** mengembalikan formulir.

**Use Direct** mengisi parameter dari alias TNS yang dikenal. **Advanced** membuka warna dan editor jaringan. **Test** menguji koneksi tanpa membuat sesi kerja. **Connect** membuka ruang kerja pada sesi tujuan. Pilihan tema monitor, matahari, atau bulan mengikuti sistem atau menyimpan pilihan eksplisit.

Dialog memakai `design.rs` untuk token, tombol, input, kartu profil, navigasi, daftar virtual, tabel, modal dan pesan status. Sejak v1.4.32 login dan ruang kerja memakai latar polos sesuai tema sistem, terang atau gelap. Teks tetap dirender egui. Font Inter dan lisensinya berada di `assets/fonts`.

### Waktu respons layar pembuka

Build release Linux di Xvfb dengan rendering perangkat lunak. Waktu diukur dari pengiriman input XTest hingga perubahan pertama yang melewati ambang piksel di area terkait. Polling berselang 1 ms mencakup waktu tangkap layar. Ini pendekatan untuk UI native. Angka tidak mengukur refresh monitor fisik atau waktu penyelesaian operasi jaringan. Ukuran utama 1440 × 900, ukuran kecil 680 × 460. Hasil adalah maksimum sampel terbatas. Tanda — berarti tidak ada sampel awal untuk tindakan itu.

| Interaksi | Awal (ms) | Revisi (ms) | n awal / revisi |
| --- | ---: | ---: | ---: |
| Login Direct | 24,11 | 28,70 | 3 / 3 |
| Login LDAP | 26,69 | 67,36 | 3 / 4 |
| Login TNS | 53,89 | 37,05 | 4 / 4 |
| Login fokus pencarian | 24,37 | 28,37 | 1 / 1 |
| Login filter kosong | 57,17 | 31,31 | 3 / 3 |
| Login hapus filter | 66,08 | 71,65 | 3 / 3 |
| Pilih SYS | — | 31,27 | 0 / 1 |
| Pilih HR | — | 86,33 | 0 / 1 |
| Tema ke gelap | 80,12 | 74,89 | 1 / 1 |
| Tema ke terang | 46,49 | 86,66 | 1 / 1 |
| Login tambah profil | 64,23 | 64,25 | 1 / 1 |
| Batal tambah profil | 52,87 | 67,73 | 1 / 1 |
| Manage connections | — | 144,66 | 0 / 1 |
| Kembali ke login | — | 71,56 | 0 / 1 |
| Validasi LDAP kosong | — | 80,26 | 0 / 1 |
| Test HR | — | 54,78 | 0 / 1 |
| Opsi lanjutan | — | 27,09 | 0 / 1 |
| Tutup opsi lanjutan | — | 29,25 | 0 / 1 |
| Tema ke gelap kecil | — | 31,05 | 0 / 1 |
| Connect Sandbox HR | 125,8 | 52,44 | 1 / 1 |

Connect Sandbox HR dimulai dari toolbar pada versi awal dan dari profil tersimpan pada revisi. Hasil keduanya mewakili jalur berbeda. Uji koneksi lokal mencapai Editor 1 dengan sesi HR@ORCL_SANDBOX.
