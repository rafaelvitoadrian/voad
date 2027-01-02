# Mulai menggunakan VOAD

VOAD adalah aplikasi desktop sumber terbuka untuk menulis SQL dan PL/SQL, meninjau skema, serta memantau sesi Oracle Database. Koneksi Direct memakai driver bawaan dan tidak memerlukan Oracle Instant Client.

## Pilih unduhan

Buka [rilis stabil v1.4.57](https://github.com/rafaelvitoadrian/voad/releases/tag/v1.4.57). Unduh satu paket dan `SHA256SUMS.txt` dari versi yang sama.

- **Windows x64 portable** cocok untuk mencoba tanpa instalasi. Simpan EXE di folder yang bisa ditulis dan pertahankan kata `portable` pada nama berkas. Jika memilih ZIP, ekstrak seluruh isinya lalu buka `voad-portable.exe`.
- **Windows x64 installer** memakai berkas berakhiran `-setup.exe`. Setelah instalasi, buka VOAD dari menu Start.
- **Linux x64** memakai arsip `.tar.gz`. Ekstrak dan jalankan `./voad` dari sesi desktop. Paket ini memerlukan glibc 2.39 atau lebih baru. Di Ubuntu 24.04 dengan X11, pasang `libxkbcommon-x11-0` dan driver OpenGL seperti `libgl1-mesa-dri`. Pada build baru setelah v1.4.56, berkas baru dibuat privat. Periksa izin direktori profil dan cadangan lama secara terpisah.

## Periksa sebelum membuka

1. Cocokkan SHA-256 dengan [perintah Windows atau Linux](../README.md#verify-a-download). Jangan jalankan berkas bila nilainya berbeda atau namanya tidak terdaftar.
2. Untuk v1.4.57, periksa antivirus.txt dan defender.txt pada halaman unduhan yang sama. Untuk versi sebelumnya, cocokkan versi dan hash dengan [laporan ClamAV dan Defender v1.4.56](security/v1.4.56-dual.txt) atau [pemindaian terbaru](https://github.com/rafaelvitoadrian/voad/actions/workflows/antivirus.yml). Hasil hanya berlaku untuk berkas dan waktu yang tercantum.
3. Pindai juga dengan antivirus perangkat. Pada Windows, klik kanan berkas dan pilih **Scan with Microsoft Defender** bila tersedia. Jika rilis menyertakan voad-codesign-public.cer, kedua EXE memakai sertifikat yang ditandatangani sendiri. Windows dapat menampilkan peringatan penerbit. Jangan menonaktifkan antivirus atau memasang sertifikat sebagai akar tepercaya.
4. Jika ada deteksi, hentikan penggunaan. Catat versi, SHA-256, nama deteksi dan versi antivirus. Ikuti [kebijakan keamanan](../SECURITY.md).

## Coba tanpa akun Oracle

Tutup dialog login bila muncul. Pilih **Session → Connect Sandbox (HR)**. Tempel SQL berikut lalu tekan **F9**.

```sql
SELECT COUNT(*) AS jumlah FROM employees;
```

Data contoh awal berisi 17 karyawan. Pilih **Database → Schema Browser** untuk memeriksa tabel. Sandbox berjalan lokal. Hasilnya tidak membuktikan kompatibilitas dengan semua versi Oracle.

## Hubungkan database

Pilih **New Connection → Direct**. Masukkan host, port, service name atau SID dari DBA. Pilih **Test**, lalu **Connect**. Gunakan akun uji dengan hak minimum. Hindari menyimpan kata sandi di komputer bersama. Periksa mode transaksi sebelum mengubah data.

Sebelum memperbarui VOAD, tutup aplikasi dan cadangkan data ke tempat privat. Lokasinya adalah `voad-data` di sebelah EXE portable, `%APPDATA%\Voad` pada instalasi Windows, atau `~/.voad` pada Linux. Jangan unggah folder ini ke GitHub.

Jika login gagal, baca [panduan login](database_login.md). Untuk [melaporkan bug](https://github.com/rafaelvitoadrian/voad/issues/new/choose), sertakan versi VOAD, OS, cara instalasi dan langkah reproduksi dengan data fiktif. Bahasa Indonesia diterima.
