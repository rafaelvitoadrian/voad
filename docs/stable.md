# Kesiapan rilis stabil VOAD

Repositori terbuka dengan lisensi MIT. Tetapkan status stabil berdasarkan bukti pada **satu kandidat rilis**. Jangan menggabungkan hasil dari beberapa versi sebagai bukti bahwa satu paket telah lolos seluruh uji.

[Bukti pengembangan P0 dan verifikasi yang masih terbuka](p0.md)

## Bukti saat ini

- Paket [v1.4.56](voad_1_4_56.md) sudah diuji pada Linux dan dalam sejumlah skenario Oracle XE. [Pemindaian ulang](security/v1.4.56-dual.txt) mencantumkan hash enam berkas, versi ClamAV dan Microsoft Defender serta basis data deteksi. Enam hash cocok dengan laporan sebelumnya. Kedua pemindai melaporkan nol deteksi.
- Kode pada main telah berubah sejak tag tersebut. Pemeriksaan mingguan mengunduh rilis publik terbaru. Hasilnya tidak mencakup build lokal atau perubahan yang belum dirilis.
- Sertifikat v1.4.56 ditandatangani sendiri. Windows bisa memperingatkan pengguna. Hasil antivirus dan reputasi penerbit adalah dua pemeriksaan yang berbeda.

## Prioritas sebelum rilis stabil

| Prioritas | Area | Bukti yang diperlukan |
|---|---|---|
| P0 | Kredensial | Jadikan penyimpanan password pilihan eksplisit. Gunakan penyimpanan rahasia OS untuk profil tersimpan, uji migrasi profil lama dan kegagalan akses. Mode portable harus bisa digunakan tanpa menyimpan password. Pastikan log, ekspor dan pemulihan workspace bebas rahasia. |
| P0 | Integritas data | Pada Oracle sekali pakai, putuskan koneksi saat fetch, DML, commit dan rollback. Pastikan tidak ada pemutaran ulang penulisan, status transaksi yang tidak diketahui terlihat, dan hasil tetap milik dokumen asal. Ulangi Stop dan Esc ketika ada row lock. |
| P0 | Instalasi dan pembaruan | Pada Windows bersih, uji installer, portable EXE, ZIP, upgrade dari v1.4.56, pemulihan cadangan dan uninstall. Pastikan pengguna tidak kehilangan profil atau worksheet. Uji peluncuran tarball pada distro Linux minimum. |
| P0 | Rantai distribusi | Jalankan CI, uji Windows dan build kandidat dari commit yang ditinjau. Cocokkan hash, periksa timestamp dan rantai Authenticode, scan dengan ClamAV dan Microsoft Defender terbaru. Dokumentasikan status penerbit. Jangan meminta pengguna mematikan perlindungan. |
| P0 | Keamanan proyek | Aktifkan laporan kerentanan privat GitHub dan uji sebagai akun eksternal. Tinjau izin workflow, Dependabot, lisensi dependensi dan bahan historis sebelum promosi publik yang lebih luas. |
| P1 | Kompatibilitas | Publikasikan matriks versi Oracle, mode Direct/TNS, service name/SID, TLS, autentikasi, privilege dan edisi. Tandai kombinasi yang belum diuji. Pisahkan fitur khusus RAC dan opsi berlisensi. |
| P1 | Respons desktop | Ulangi pengukuran di Windows dan Linux. Pada v1.4.56, membuka Query Builder mencapai 219,08 ms dan Run pada 680 × 480 mencapai 248,17 ms. Periksa waktu frame secara terpisah dari pengambilan gambar. Target tetap 200 ms. |
| P1 | Diagnostik pengguna | Sediakan ekspor diagnostik dengan pratinjau dan penyamaran otomatis. Uji dengan identitas, token dan SQL fiktif. Pastikan pengguna dapat membatalkan sebelum berbagi. |

## Keputusan rilis

Untuk [v1.4.57](v1.4.57.md), keputusan publikasi stabil dibuat terpisah dari verifikasi eksternal. Khusus tag ini, bila sertifikat produksi tidak tersedia, kedua EXE wajib bertanda tangan dengan sertifikat yang sama dengan berkas publik dalam paket dan memiliki timestamp. Status kepercayaan penerbit tetap dilaporkan di defender.txt. Lihat [tindak lanjut](../todo.md) untuk pemeriksaan yang masih terbuka.

Untuk setiap P0 catat commit, paket, lingkungan, langkah uji, hasil dan penanggung jawab. Tunda penandaan stabil jika ada P0 terbuka. Untuk P1, selesaikan atau jelaskan batas dukungannya dalam catatan rilis. Uji kandidat lewat workflow **Release → Run workflow** pada main tanpa tag. Publikasi hanya melalui push tag versi baru dari commit yang telah ditinjau. Periksa kembali berkas akhir setelah penandatanganan karena digest dapat berubah.

[Roadmap](../todo.md) · [Panduan maintainer](../.github/MAINTAINERS.md) · [Pelaporan keamanan](../SECURITY.md)
