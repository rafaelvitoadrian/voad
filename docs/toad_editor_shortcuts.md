# Audit shortcut Editor Toad 14.0

Acuan statis berasal dari `TFORMTOADEDITOR.dfm` versi 14.0.75.662, bagian **Popular Shortcut Keys**, **Highlight Statements**, **Use Bookmarks**, **Describe Objects**, dan **Code Insight Pick List Shortcuts** pada bantuan yang dibundel. Daftar DFM mencatat tindakan yang ditemukan secara eksplisit. Bantuan mencakup shortcut yang didaftarkan di luar DFM dan beberapa konteks tambahan. Perilaku VOAD di bawah diuji secara terpisah dari bukti Toad.

## Shortcut di DFM Editor

| Shortcut | Tindakan di DFM | Status di VOAD |
| --- | --- | --- |
| Ctrl+F2 | Split Top–Bottom | Tersedia. Kedua bidang memakai dokumen yang sama dengan caret dan scroll terpisah. |
| Ctrl+O, Ctrl+S, Ctrl+Shift+S | Open, Save, Save As | Tersedia. |
| Ctrl+P, Ctrl+Shift+P | Print, Print Preview | Terbuka. Bantuan Toad juga mencatat Ctrl+P untuk Strip Code dalam konteks Editor. VOAD mempertahankan Strip Code pada Ctrl+P dan menambahkan Ctrl+Shift+M. |
| F9, Shift+F9, F5 | Execute Statement, Execute Snippet, Execute Script | Tersedia. Ctrl+Enter juga menjalankan snippet. |
| Ctrl+E | Explain Plan | Tersedia. |
| Alt+Left, Alt+Right | Previous, Next Waypoint | Terbuka. DFM menyatakan aksi awalnya nonaktif. |
| Ctrl+H | Highlight Snippet | Menyeleksi rentang yang digunakan oleh Shift+F9. |
| Ctrl+M, Ctrl+Shift+M | Make Code, Strip Code | Tersedia untuk worksheet SQL dan PL/SQL. |
| Shift+F4 | Action Console | Terbuka. |
| Shift+F7, Shift+F8, Shift+F10 | Step Into, Step Over, Step Out | Tersedia melalui debugger Oracle. |
| F12, Ctrl+F5, Ctrl+Shift+F9, Shift+F5, Ctrl+Alt+E | Run to Cursor, Add Watch, Set Parameters, Toggle Breakpoint, Evaluate/Modify | Tersedia. F12 dan Shift+F5 memakai baris sumber unit bernama. Ctrl+Shift+F9 mengatur nilai bind blok yang akan dijalankan. |
| Ctrl+F9 | Describe Query/Verify Without Execution | Tersedia untuk SELECT dan DML melalui DBMS_SQL.PARSE. DDL dan blok PL/SQL dikecualikan. |
| Shift+F2 | Toggle Full Screen Grid | Tersedia. |
| F8 | SQL Recall | Tersedia. |
| Ctrl+D | Quick Describe | Form nama objek dengan Describe dan Describe and Close. |

## Shortcut tambahan di bantuan Toad

| Shortcut | Tindakan dan status di VOAD |
| --- | --- |
| F4, F10 | Describe Object dan context menu bagian yang fokus. |
| F2, F6, Ctrl+Alt+Page Up/Down | Mode layar penuh Editor, pindah fokus Editor–Results, dan pindah tab Results. |
| Ctrl+F, Ctrl+R, F3, Shift+F3, Ctrl+G | Find, Replace, pencarian maju/mundur, dan Go to Line. |
| Ctrl+Shift+F | Format Code. Menerapkan format pada seleksi yang ada, termasuk hasil Ctrl+H, atau seluruh worksheet jika seleksi kosong. |
| Ctrl+B | Comment Block. VOAD menyediakan Ctrl+Shift+B untuk Uncomment. |
| Alt+Up/Down | Riwayat SQL per koneksi. Setelah melewati entri terbaru, draft asli kembali. |
| Ctrl+Tab | Siklus worksheet pada koneksi yang aktif. VOAD juga mendukung arah mundur dengan Shift. |
| Ctrl+Shift+0–9, Ctrl+0–9 | Toggle dan Go to Bookmark per worksheet. Backend input egui menyatukan kode digit baris atas dan numpad. |
| Ctrl+T, Ctrl+Shift+T, Ctrl+Period | Code Insight dan pencarian dengan melewati alias dalam statement. VOAD juga menerima Ctrl+Space. |
| Ctrl+N | Bantuan Toad mencatat kalkulasi sel dalam konteks grid. VOAD memakai Ctrl+N untuk worksheet baru. Kalkulasi tersedia lewat Grid Analysis dengan pilihan rentang Shift+klik atau Shift+panah. |
| F1, Ctrl+F12 | Bantuan Toad dan External Editor masih terbuka. |
| F11, Ctrl+Alt+B/C/D/W/E | F11 memulai atau melanjutkan. Ctrl+Alt membuka Breakpoints, Call Stack, DBMS Output, Watches, dan Evaluate/Modify sesuai tombol terakhir. |
| Ctrl+Shift+H | Kedua sumber belum menetapkan aksi Toad. VOAD menahan chord ini saat worksheet fokus karena handler Ctrl+H bawaan egui menghapus karakter sebelum caret. |

## Code Insight

- Popup manual memakai caret dan konteks identifier. Popup otomatis memakai jeda 1,5 detik. Alias pada `FROM` dan `JOIN` mengarahkan daftar ke kolom relasi. Kualifikasi nama schema pada posisi relasi memakai pencarian objek.
- Panah menavigasi daftar. Panah kiri dan kanan menggeser caret dan memfilter kandidat. Tab memperpanjang awalan bersama jika tersedia. Enter atau klik ganda memilih kandidat. Titik, koma, spasi, dan kurung buka menambahkan pemisah sekali. Titik memuat anggota jika ada. Escape dan klik di luar menutup popup.
- Katalog berjalan asinkron. Hasil harus cocok dengan versi teks dan token permintaan. Untuk Sandbox, daftar kolom membaca field `COLUMN_NAME` dari metadata tabel. Oracle Thin tetap memakai katalog yang sudah ada.
- Opsi Code Insight menyimpan alias global. Resolusi mendahulukan alias pada blok query terdekat dan mengusulkan kolom eksplisit dari CTE dan derived table. Wildcard dengan satu sumber mengikuti metadata tabel asal. Bantuan parameter menampilkan argumen yang tersedia di katalog Oracle untuk panggilan dengan kurung terbuka.
- Wildcard dari beberapa JOIN menggabungkan metadata sesuai alias dan tetap membatasi pencarian ke blok yang relevan. Opsi mengatur filter jenis, penundaan popup, serta TTL cache per koneksi. Tombol Insert arguments memasukkan placeholder untuk overload yang dipilih.
- Parser konteks tetap heuristik. Konstruksi SQL Oracle di luar skenario yang diuji perlu verifikasi terpisah.

## Skenario pengujian

| Area | Positif | Negatif |
| --- | --- | --- |
| Highlight | Ctrl+H pada statement kedua memilih statement itu, termasuk bila statement pertama memakai Unicode. | Ctrl+Shift+H mempertahankan teks dan caret. Ctrl+H pada Text juga mempertahankan dokumen. |
| SQL Recall | Alt+Up menampilkan SQL terbaru dan Alt+Down memulihkan draft awal. | Riwayat kosong atau batas entri terlama tidak menghapus draft. |
| Bookmark | Set bookmark bernomor pada baris kedua dan kembali dengan Ctrl+nomor. | Bookmark kosong tidak memindahkan caret, dan toggle kedua menghapus tanda. |
| Code Insight | Katalog Sandbox melengkapi `e.dep` menjadi `e.DEPARTMENT_ID` pada `FROM employees e`. Tab memperpanjang awalan bersama, titik membuka daftar anak. | Komentar, literal belum tertutup, alias dalam komentar, revisi lama, dan hasil yang kembali sesudah Escape tidak memicu saran yang salah. |
| Tab | `+` memilih jenis dokumen, daftar tab menampilkan jendela yang berada di luar viewport, dan tab bersih bisa ditutup. | Menutup tab yang diubah memunculkan dialog konfirmasi dan mempertahankan isi selama keputusan tertunda. |

Alur keyboard, pemilihan katalog Sandbox, dan perlindungan dokumen tercakup dalam `cargo test`. Fixture Oracle XE menguji parse DML tanpa eksekusi serta breakpoint dan Step Over pada prosedur yang dikompilasi dengan debug metadata.
