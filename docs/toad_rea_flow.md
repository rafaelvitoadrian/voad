# Alur Toad 14 dari executable asli

[Prioritas VOAD](../todo.md) · [Indeks event](toad_rea_handlers.tsv) · [Perbandingan Rust](toad_architecture.md) · [Metode](#metode)

Audit statis 13 Desember 2026 untuk Toad for Oracle 14.0.75.662 x64 dan VOAD v1.4.18 di `1d8aba8`. Ini melengkapi audit DFM sebelumnya. Semua alamat singkat di bawah adalah RVA heksadesimal khusus build ini. Nama berasal dari metadata Delphi dan event. Fungsi tanpa nama dirujuk dengan alamat. Belum ada observasi runtime Toad di Windows.

**Untuk melanjutkan pekerjaan**

- Mode foreground dapat menjalankan query pada thread sambil mengunci interaksi lewat dialog modal. Mode latar dapat memulai worker secara langsung. Jangan membekukan thread render.
- Pada jalur penyelesaian SELECT biasa, Toad meminta aktivasi panel Data Grid. Query Viewer aktif, Auto Trace dan dokumen tidak aktif punya aturan tersendiri.
- Error eksekusi memakai koleksi terstruktur dan posisi Unicode. Status sukses, skrip, trace dan refresh browser perlu tujuan terpisah.
- Session Browser membuat tiga mesin query khusus dan mengaktifkan FAlwaysThread pada ketiganya.

## Jendela

`TFormToadEditor` dan `TSessionBrowserForm` mewarisi `TTOADMDIForm`. `TSyntaxEditorForm` mewarisi `TBaseEditorForm`. `TQueryResultsFrame` dan `TMessagesFrame` mewarisi `TEditorFrame`. Rantai tabel metode virtual Delphi (VMT) menguatkan pemisahan jendela alat, dokumen dan panel.

| Masuk | Bukti statis | Tindak lanjut VOAD |
|---|---|---|
| Startup | `TfrmMain.FormCreate` di `5155c50`, `FormShow` di `5156d10`. `TfrmLogin.FormShow` di `517da20` | Uji profil kosong, tersimpan, auto-connect, gagal dan restore. Urutan semua startup belum terbukti. |
| Login | `dxGridViewCellDblClick` di `517f5f0` memiliki cabang ke btnOkClick dan Button1Click. `pcDatabaseChange` di `5182180`. Test/Add/Edit memakai `5182530 / 5182550 / 5182570` | Pertahankan aksi tersendiri dan validasi per metode. Klik ganda belum tentu selalu menyambung. |
| Editor | GetActiveEditorForm, GetEditorFormForTabIndex dan ActivateEditorForm menghubungkan jendela Editor dengan dokumen. Ada FDockedFrames, FLoadingDesktopLayout dan FFormCloseLockCount | Pisahkan Window Bar dari daftar dokumen. Pertahankan pemilik, judul, dirty dan recovery tanpa dua baris identik. |
| Desktop | `TtdEditorDesktopManager` menyimpan dock aktif, layout, pesan aktif/terpilih serta referensi frame. `TtdEditorDockLayoutManager` memiliki LoadLayout, SaveLayout, RestoreDefaultLayout, ReadLayoutsFromDisk dan WriteLayoutsToDisk | Pisahkan sisi, visibilitas, seleksi, fokus dan pemilik isi. actRestoreDefaultDesktopExecute memanggil RestoreDefaultLayout. |
| Tab | `TabPositionClick` di `5768570` dan `RotateTabsClick` di `5767dd0` memanggil TToadCXTabControl.PaintUpdate. `MultilineTabsClick` di `576aaf0` terpisah | Posisi tab dokumen dan posisi dock hasil berbeda. Uji juga keyboard, jendela pendek dan skala DPI. |

## Eksekusi

| Perintah | Jalur teramati dalam kode mesin |
|---|---|
| F9 | `bbExecute → actExecute → actExecuteExecute` di `5754290`. Periksa editor aktif dan tipe. Mode emRMAN (5) masuk ExecuteAsRMANScript. Cabang biasa memanggil `TSyntaxEditorForm.ExecuteStatementAtCaret` di `5840450` dengan argumen kedua nol. |
| Shift+F9 | `actExecuteSnippetExecute` di `5754630` memanggil ExecuteStatementAtCaret dengan argumen kedua satu. Bantuan menjelaskan ekstraksi snippet. Jendela dan bind akhir perlu pengamatan langsung. |
| Seleksi dan caret | ExecuteStatementAtCaret memiliki cabang ke GetSelectionStart/End, GetTextRange, GetCaretStrPos, GetStatementText, CompileObject dan ExecuteStatement. |
| Statement | `ExecuteStatement` di `58435f0` memiliki jalur PostEdits, Commit/Rollback, serta `58439d0 → 58457f0 → TThreadedQueryEngine.Execute` di `5539270`. Panggilan `5845a3c` memakai FThreadedQueryEngine dan Qry. Mesin menerima FIsDML, FIsPLSQL dan FWantSessionID. |
| Compile | `CompileObject → 5845b00 → TThreadedQueryEngine.Execute` di `5845c1b` memakai CompileQry. Uji error kompilasi terpisah dari SELECT. |
| F5 | `actExecuteScriptExecute` di `57545f0` → ExecuteAsScript di `58432f0` → TQSEDebugger.Execute. Helper `58433c0` meminta aktivasi FScriptOutputPanel di `584355c`. Uji beberapa SELECT, substitution, Stop dan error per baris. |
| Ctrl+E | `actExplainPlanExecute` di `5754720` → TSyntaxEditorForm.ExplainPlan. Ada permintaan aktivasi Explain Plan di `583ae86` dan Messages di `583b04b`. |
| Jalur lain | `5754680` dan `57546d0` memanggil ExecuteViaQSR dan ExecuteViaSQLPlus. Jalur eksternal memerlukan verifikasi terpisah. ExecuteGridSortQuery di `585bef0` menyimpan, mematikan sementara dan memulihkan opsi thread pada jalur yang diperiksa. |

## Blocking

`TfrmOptions.FormShow` membaca nilai dari slot bersama `689e208` untuk chkThread di `4e745fb`. Jalur penyimpanan menulisnya di `4e850de`. TThreadedQueryEngine.Execute membaca slot yang sama di `55392a6` dan helper eksekusi membacanya di `5539469`. chkThreadClick juga mengatur ketersediaan rbEPThreaded untuk Explain Plan.

| Kondisi saat Execute | FShowCancelDialog |
|---|---|
| FNeverThread aktif | Benar |
| FNeverThread mati, chkThread mati dan FAlwaysThread mati | Benar |
| FNeverThread mati dan salah satu dari chkThread atau FAlwaysThread aktif | Mengikuti argumen ketiga. Pada jalur Qry dan CompileQry yang diperiksa nilainya nol. |

`55393d0` memeriksa FBusy. Cabang foreground juga memanggil `TThreadedQueryEngines.BusyEnginePresent` di `553a920` yang memeriksa busy dan memperhitungkan FThreadForced. Cakupan koleksi pada banyak koneksi perlu diuji. Ada jalur penolakan sehingga antrean FIFO saja belum setara.

1. `55393d0 → 5538e70 → TQueryThread.Create`. TQueryThread mewarisi TThread. Engine memasang FOnTerminate ke `553a5c0`. Enum hasil mesin menyimpan srOK, srCancel, srError, srBusy dan srKill.
2. **Foreground** — ketika FShowCancelDialog aktif, engine membuat TCancelQryForm, mengaitkan parent dan thread, lalu memanggil TCustomForm.ShowModal melalui slot virtual di `55399e7`. FormShow di `1ac2070` mengaktifkan timer dan memanggil TThread.Start. ShowModal memanggil TApplication.HandleMessage. Dialog dapat memegang kendali input sambil tetap memproses pesan UI.
3. **Latar** — cabang lain dapat memanggil TThread.Start langsung di `5539b3d`. Jangan memaksa modal pada operasi ini.
4. **Penyelesaian** — callback `553a5c0` dapat menyalin FModalResultValue ke FModalResult ketika dialog terlihat dan mengubah FBusy. `553a6e0` dapat menghentikan indikator, memperbarui TSEThreadedQueriesForm.UpdateItem dan meneruskan FOnFinished.

VOAD memakai Tokio, semaphore workspace dan mutex koneksi Thin. Serialisasi akses database belum meniru modal di atas. Uji apakah dokumen lain, alat dan koneksi lain menerima input saat dialog terlihat. Pisahkan kunci interaksi, penggunaan sesi fisik dan lock baris Oracle.

### Stop

- `TFormToadEditor.actHaltExecute` dan `TQueryResultsFrame.actHaltExecute` dapat mencapai TSyntaxEditorForm.HaltExecution di `583c9f0`. Ada cabang lain untuk debugger, skrip dan fetch. CanCancel memanggil GetESCCancelOpt. `5839120` meneruskan ke TThreadedQueryEngine.Cancel di `55382b0`.
- TQueryThread.Cancel di `5539f80` memanggil TThread.Terminate lalu metode virtual dataset yang pada tipe TToadSmartQuery mengarah ke TCustomDADataSet.BreakExec. Permintaan batal tidak membuktikan rollback atau koneksi sudah siap dipakai.
- TCancelQryForm memisahkan Cancel dan Kill Session. btnCancelClick dapat memanggil FOnCancel dan mengubah hasil dialog. Uji Esc, Stop, tutup tab dan batal ketika antre secara terpisah.
- QryBeforeFetch memeriksa FetchingAll, LowOnRAM dan IsActiveEditorForm. QryAfterFetch memiliki jalur ke ProcessMessages. Ukuran batch, jumlah thread aktif dan waktu sampai frame tampil masih memerlukan observasi.

## Hasil

`5839490` menghubungkan engine dengan enam callback milik editor. Binding ini membantu membedakan event internal dari event klik yang tersimpan di DFM.

| Callback | RVA | Peran yang terlihat |
|---|---|---|
| FOnBeforeQueryActive | `584acd0` | Sebelum query aktif |
| FOnCancelled | `584ae90` | Pembatalan, dengan jalur menutup dataset melalui `584adc0` |
| FOnKilled | `584aed0` | Penanganan terpisah dengan TDataSet.Close |
| FOnError | `584af40` | Posisi dan koleksi diagnostik |
| FOnFinished | `584ddf0` | Memilih jalur berdasarkan dataset |
| FOnShowRequest | `584e390` | Permintaan menampilkan konteks query |

### Data Grid

Di `584df01`, FOnFinished membandingkan FODACQuery dengan Qry milik TSyntaxEditorForm. Cabang Qry menuju `584b720`, memeriksa srOK dan dapat memperbarui statistik, pivot, DBMS Output dan recall. Ada panggilan di `584bf56` ke `584b4a0`. Cabang lain menuju `584d2b0`, termasuk pemeriksaan TErrors.CountBySeverity dan GetItem untuk kompilasi.

| Kondisi pada `584b4a0`, dibaca berurutan | Keputusan |
|---|---|
| Referensi FQueryViewerPanel kosong atau Query Viewer sedang aktif | Keluar dari helper ini |
| Auto Trace mati, bukan DML atau PL/SQL, FQueryResultsPanel ada | Minta aktivasi panel hasil di `584b5a4` |
| Auto Trace mati, DML atau PL/SQL | Tidak meminta grid melalui cabang itu |
| Auto Trace aktif, DML atau PL/SQL, panel Trace ada | Minta Trace di `584b623` dan pilih tabAutoTrace |
| Auto Trace aktif, SELECT biasa | Jika Trace aktif pilih tabAutoTrace. Jika tidak, ada permintaan panel hasil di `584b713` |

`TBaseEditorForm.ActivateDockedFrame` di `57f6e80` mengabaikan target kosong. Slot virtual `+308` pada TSyntaxEditorForm menuju `57f68c0` yang memeriksa IsActiveEditorForm dan FOnActivateDockedFrameRequest. Permintaan aktivasi masih perlu diteruskan ke pengelola layout. Periksa juga visibilitas dock dan fokus aktual.

**Konsekuensi untuk Q1–Q2.** VOAD memilih DataGrid pada Page pertama di `query_jobs.rs` dalam `Viewer::receive`. Di Toad terbukti ada keputusan ketika selesai. Waktu pertama grid muncul belum diketahui. Catat input, Page pertama, Finished, buka dock, pilihan manual, fokus dan frame pertama secara terpisah. Uji SELECT nol baris, beberapa halaman, panel tersembunyi dan perpindahan dokumen selama query. Jangan memindahkan fokus kembali saat pengguna berpindah. Respons visual ≤200 ms dapat berupa indikator berjalan sebelum data tersedia.

### Error

1. `584af40` memakai FExecutionStartColumn dan GetErrorPosUnicodeSafe di `584affb`. Ada panggilan TErrors.AddError di `584b107` dan `584b24a`. Jangan perlakukan offset byte sebagai nomor kolom editor.
2. Pada jalur Qry dengan koleksi error dan panel Messages, ada pemeriksaan editor aktif di `584b29b`, ShowMessages di `584b2c4` dan permintaan aktivasi di `584b2de`. Helper `584b460` dapat memakai SetCaretPos dan SelectWord.
3. `TMessagesFrame.VSTDblClick` di `5718820` menghubungkan entri pohon ke caret. `584fa70` memiliki MarkerDeleteAll dan MarkerAdd. Fungsi ini dipakai beberapa jalur. Ikon persis dan siklus pembersihan penanda perlu diuji.

**Kasus regresi Q3.** Dengan komentar formatter di baris 1 dan `SELECT * FROM` di baris 2, gambar pengguna menunjukkan penanda di baris 2 dan **Messages → Errors → Error (1 item) → Execution**, dengan `ORA-00903: invalid table name`. Cocokkan pesan aktual Oracle, klik ganda, offset seleksi setelah karakter Unicode, lalu eksekusi SELECT valid. Pisahkan diagnostik dari durasi sukses, refresh Session Browser, Trace, DBMS Output dan Script Output. Gambar tersebut hanya menunjukkan bagian Errors. Belum ada bukti bahwa setiap kategori Messages pada seluruh mode hanya berisi error.


## Sesi

### Refresh dan pembatalan

`TSessionBrowserForm.FormCreate` di `5d39f60` membuat tiga TThreadedQueryEngine dengan FAlwaysThread aktif. `tbCancelClick` di `5d6db70` memeriksa FBusy masing-masing sebelum meminta Cancel.

| Objek | Lokasi inisialisasi | Panggilan Cancel |
|---|---|---|
| AccessQueryEngine | `5d3a434` | `5d6db93` |
| LocksQueryEngine | `5d3a4f1` | `5d6dbaf` |
| MainLocksQueryEngine | `5d3a584` | `5d6dbcb` |

Jumlah engine tidak menunjukkan berapa thread atau sesi Oracle yang aktif bersamaan. `tbCancelSQLClick` di `5d54bb0` menuju `5d62cc0` melalui jalur berbeda. Di VOAD, mengabaikan hasil yang kedaluwarsa lewat `cancel_read` belum membuktikan operasi database terhenti. Uji Cancel refresh hanya terhadap permintaan milik alat itu.

F5 melalui tbRefreshClick di `5d48b20`, Timer1Timer di `5d640b0` dan PageControl3Change memiliki jalur bersama menuju `5d48bd0`, termasuk LoadSessions. F6 melalui tbRefreshDetailClick di `5d701e0` dan pergantian detail melalui PageControl1Change di `5d49e20` mencapai `5d49af0`. Fungsi kedua memeriksa tab detail untuk memilih tujuan berikut.

| Tab | Tujuan RVA | Fokus uji VOAD |
|---|---|---|
| Session | `5d4baa0` | Identitas instans, SID dan serial setelah refresh |
| Process | `5d4f8a0` | Ganti sesi ketika data proses belum tersedia |
| IO | `5d50b80` | Bedakan nol dan tanpa data |
| Waits | `5d51660` | Pergantian sesi aktif dan idle |
| Current Statement | `5d59620` | Ada PlanLoaded dan TtdDScintilla.Clear. Periksa isi Statement, Explain Plan dan Information sesudah ganti SQL atau child |
| Open Cursors | `5d56620` | Dataset dan grid, pemilihan cursor dan detail sesudah F6 |
| Access | `5d53340` | Batal saat refresh, privilege terbatas |
| Locks | `5d5b1a0` | Pisahkan hasil detail dari halaman utama Locks |
| RBS Usage | `5d53510` | Sesi tanpa transaksi |
| Long Ops | `5d5f260` | Operasi selesai di antara dua refresh |
| Statistics | `5d540b0` | Cegah hasil sesi lama masuk saat pilihan berubah |

### Orientasi dan konfigurasi

- `tbFlipFormLayoutClick` di `5d6b590`, FormShow di `5d49f20` serta pilihan LefttoRight1 dan ToptoBottom1 berbagi `5d66d90`.
- Susunan atas–bawah menempatkan detail Panel1 dan dfsSplitter2 di alBottom. Tinggi detail dihitung dari setengah tinggi form. Panel2 mengisi ruang tersisa. Susunan kiri–kanan menempatkan daftar Panel2 dan splitter di alLeft, memakai setengah lebar form untuk daftar. Panel1 mengisi sisa.
- `FormResize` di `5d68a80` dapat mengatur tinggi menjadi 150 ketika Panel2 tidak di alLeft dan FTop Panel1 negatif. Angka itu hanya berlaku pada kondisi tersebut. Uji area tarik, batas kedua panel, rasio dan overflow secara terpisah. Dock bebas ke kedua sisi masih menjadi permintaan tambahan VOAD.
- `TToadPageControl.Customize` di `1acefd0 → 1acfe40` membuat TToadPageControlCustomizeForm. Terlihat jalur ShowModal dan SaveSettings. Schema Browser memanggil Customize dari `TfrmObjects.bbConfigureRHSTabsClick` di `4015270`. PageControl1 Session Browser memakai kelas tersebut dan bantuan menjelaskan menu klik kanan. Pemicu yang persis sama di setiap layar belum terkonfirmasi.
- Rujukan komponen bersama meliputi RenameTab `1acf700`, SaveSettings `1ad0730`, LoadSettings `1ad0bd0` dan SetTabVisible `1ad1390`. Uji simpan, batal, pulihkan, tab tersembunyi, tab wajib dan perpindahan tab aktif setelah perubahan.

## Metode

Sumber pemeriksaan adalah executable dalam installer asli dari Drive. Kode sumber Pascal asli tidak tersedia. Arsip bukti REA sebelumnya berisi satu record tanpa capture atau skenario runtime. Hasilnya dilengkapi dengan analisis baru terhadap PE x64, metadata Delphi dan instruksi mesin.

| Artefak | Identitas |
|---|---|
| [REA](https://github.com/morluto/rea/tree/22f3292724fdc3f0011ceadfdda230f961cbdb59) | 7.0.0, Node 24.22.3, npm ci dan npm run build di direktori terpisah |
| Installer | 568.881.888 byte, SHA-256 `1e7bc6b2af095aef3f9c2b207be64e64068907ccafcdb4719d732855a32e86ea` |
| Toad.exe | 163.917.312 byte, SHA-256 `562d803ba77c4e74f6809780b3f7d0642ec1e883a3f06952e38c53332b7b6a50` |
| Ekstraksi | Burn di `0x2f6e98` → MSI a0 → cab2.cab → toad_x64.exe. Image base `0x4190000`. RVA bukan offset file. |

Untuk mengulang inspeksi REA pada salinan dengan hash yang sama, gunakan shell dengan CLI REA 7.0.0 pada PATH di direktori yang memuat Toad.exe.

```sh
mkdir -p evidence
for kind in artifact pe-resources pe-imports
do
  rea "inspect-$kind" "$PWD/Toad.exe" --detail summary --evidence_output "$PWD/evidence/$kind.json" --json
  rea evidence-import "$PWD/evidence/$kind.json"
done
rea inspect-pe-unwind-ranges "$PWD/Toad.exe" --limit 4 --json > unwind.json
```

| Inspeksi | Hasil dan ID bukti lokal |
|---|---|
| artifact | `ev_7a28e3140c7106043d472f59c60fee5b38be2ab28cc2c589281af72988770b2a` |
| pe-resources | 2.402 payload. Semua 1.085 TPF0 identik byte demi byte dengan DFM arsip. `ev_4837d0ed7278fe7a47ae69702e36fcb3c67612c0fe519f537a2f19b2595aced0` |
| pe-imports | 97 descriptor, 1.208 impor dan 622 impor tertunda. `ev_4916198c0abb78122c6a4c8dafc41760066208b97c899d10ee7bee5fdb5fb322` |
| pe-unwind-ranges | 360.455 entri, termasuk 99 chained. REA mencatat 99 entri bermasalah. Jumlah entri tidak setara dengan jumlah fungsi. `ev_89272a33108d8587332231da48b155c3aae01b6d27e563c16a2e47f41e0812d8` |

**Cara membaca indeks.** Perintah REA di atas menghasilkan bukti PE. Analisis lokal lanjutan membaca tabel `.pdata` penuh dari direktori exception, VMT, kelas induk, tabel field dan metode Delphi. Capstone 5.0.9 dipakai untuk menelusuri cabang pilihan. Pemeriksaan ulang mencakup 39 hubungan panggilan langsung, enam binding callback dan tiga slot virtual. Binary dan bundel mentah tetap lokal.

Gabungkan `dfm + node` di [indeks event](toad_rea_handlers.tsv) dengan `dfm + id` di [indeks komponen](toad_components.tsv). `resource_index` mengacu pada REA. `pdata_bytes` adalah panjang rentang yang cocok. Satu metode bisa dipakai banyak kontrol. Indeks memuat 17.712 deklarasi dari 995 root yang memiliki event.

| Status | Jumlah | Arti |
|---|---:|---|
| `published+range` | 17.526 | Nama persis pada kelas atau induk dan alamat awal rentang cocok |
| `casefold` | 22 | Satu kecocokan setelah mengabaikan kapitalisasi |
| `unique_candidate` | 36 | Ada beberapa kelas senama, satu kandidat metode yang cocok |
| `unresolved` | 127 | Belum terpetakan pada 14 root |
| `empty` | 1 | TSnapshotForm.vstOptions.OnChange bernilai None |

Seluruh deklarasi pada TFormToadEditor (211), TSyntaxEditorForm (67), TSessionBrowserForm (163), TMessagesFrame (24) dan TQueryResultsFrame (19) cocok persis. Cakupan alamat tidak membuktikan seluruh perilaku. Belum ada pengujian Toad interaktif di Windows, koneksi Oracle, pengukuran latensi, atau verifikasi semua cabang runtime. Mulai verifikasi dari [Q1](../todo.md) dan [matriks pengujian](toad_architecture.md#uji).
