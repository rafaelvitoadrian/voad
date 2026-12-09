# MEMORY.md — Voad Full Engineering Memory & Handoff (for ChatGPT / Codex)

> **Purpose**: Single source of truth containing everything done so far, every bug found & fixed, user preferences, real Oracle testing evidence, extracted Toad 14.0 assets/references (also uploaded to Google Drive folder `Toad`), and the exact next task to execute.

---

## 1. Project Identity & User Preferences
- **Repo**: `https://github.com/rafaelvitoadrian/voad` (public, branch `main`, latest tag `v1.2.1`)
- **Goal**: 100% feature & visual parity with **Toad for Oracle 2020 R2 (14.0.75.662 x64)** in **100% Pure Native Rust Desktop** (`eframe` / `egui` / `glow`).
- **User Rights**: User explicitly stated they have full rights & authorization to replicate Toad including its visual theme and icon assets.
- **Hard Architecture Requirements**:
  - **100% Pure Native Rust Desktop** (`eframe 0.38` + `egui 0.38` + `glow`).
  - **ZERO WebView** (no `wry`, no `tao`, no Edge/WebView2, no Chromium, no HTML/CSS/JS).
  - **ZERO TCP Ports** (no `axum`, no `localhost:7878`, no HTTP server).
  - **ZERO External DLLs on Windows** (`x86_64-pc-windows-gnu` imports ONLY standard Windows system DLLs: `kernel32`, `user32`, `gdi32`, `opengl32`, `shell32`, `ole32`, `ws2_32`, etc.) so `voad-vX.Y.Z-windows-x64-portable.exe` works as a **single standalone `.exe`**.
  - **ZERO Raw JSON in UI**: Every menu/tab must render proper native Toad Data Grids, Key-Value property grids, or code editors — never `serde_json::to_string_pretty`.
- **User Workflow Preferences**:
  - **Default**: Always **commit, push `main`, tag (`vX.Y.Z`), and let GitHub Actions publish the Release** once tests & build pass.
  - **Language**: Reply in **Indonesian**, concise and direct.
  - **Quality Bar**: Never deliver half-baked ("asal jadi") UI shells — implement full Toad functionality for every module AND write both **positive and negative unit tests**.

---

## 2. Real User Environment & Live Oracle Findings
- User tests Windows `.exe` (both Portable & Installed) against a **real Oracle 23.26 database**: `VITO@192.168.100.106:1521/TOBA`.
- Confirmed in user's Toad Session Browser screenshot: `VOAD-V1.2.0-WINDOWS-X64-PORTABLE.EXE` connects live to `VITO@192.168.100.106:1521/TOBA`!
- **Critical Bugs Found & Fixed in `src/db/oracle_thin.rs`**:
  1. **`v$version` non-DBA drop on connect**: `oracle-rs 0.1.7` closes the TCP socket when Oracle sends a Marker Reset after `ORA-00942` (e.g. non-DBA user `VITO` querying `v$version`). Fixed by reading version from `conn.server_info().await` during handshake (no `v$version` query on connect) and querying `SYS_CONTEXT('USERENV', 'INSTANCE_NAME') FROM DUAL`.
  2. **Dead socket stuck on `connection closed unexpectedly`**: Added `OracleConnectParams` + `reconnect_locked()` auto-reconnect in `OracleThinBackend` so any dropped/reset socket automatically reconnects (and retries once if the socket was stale before the query).
  3. **`OracleDate { year: 2026, month: 10, day: 29, hour: 18, minute: 9, second: 26 }` debug dump**: Fixed in `oracle_thin.rs` via `format_oracle_date()` -> `YYYY-MM-DD HH:MM:SS` and `format_oracle_timestamp()` -> `YYYY-MM-DD HH:MM:SS[.ffffff] [±HH:MM]`.
  4. **Session Browser & Tablespaces live Oracle queries (just upgraded in `oracle_thin.rs`)**:
     - `get_sessions`: now queries `v$session` (with `preset:active`, `preset:user`, `preset:wait_lock`, `preset:toad` + text search), `v$lock` (human-readable lock modes `Row-S`/`Row-X`/`Share`/`Exclusive`), `v$transaction JOIN v$rollname` (`rbs_usage`), and `v$session_wait` (`waits`).
     - `get_session_detail(sid)`: now queries ALL 11 Toad detail tabs (`session_kv`, `process_kv`, `io` from `v$sess_io`, `waits` from `v$session_event`, `current_statement` from `v$sql`, `open_cursors` from `v$open_cursor`, `access` from `v$access`, `locks` from `v$lock`, `rbs_usage` from `v$transaction`, `long_ops` from `v$session_longops`, `statistics` from `v$sesstat JOIN v$statname`).
     - `session_action`: supports `kill`, `disconnect`, `cancel_sql`, `trace_on` (`DBMS_MONITOR.SESSION_TRACE_ENABLE`), `trace_off` (`DBMS_MONITOR.SESSION_TRACE_DISABLE`).
     - `get_tablespaces`: now queries ALL 5 Toad tabs (`space` with computed `TOTAL_MB`, `USED_MB`, `FREE_MB`, `PCT_USED` + `USER_TABLESPACES` fallback for non-DBA users; `files` from `dba_data_files`; `objects` from `dba_segments`; `free_space` from `dba_free_space`; `io_stats` from `v$filestat JOIN v$datafile`).

---

## 3. Release History & Current Codebase Layout
- `v1.0.0`: Initial Rust + Axum web UI + Portable/Installer/Signing/ClamAV CI/CD.
- `v1.1.0`: Portless `tao` + `wry` WebView (rejected by user because still WebView & needed `WebView2Loader.dll`).
- `v1.2.0`: **100% Pure Native Rust Desktop** (`eframe`/`egui`/`glow`), zero WebView, zero ports, zero external DLLs, `MAINICON` from `Toad.exe`, `oracle_thin.rs` auto-reconnect fix.
- `v1.2.1`: Batch 1 — Toad Classic flat theme (`#F3F3F3` chrome, `#FFFFFF` grids, `#0078D7` Toad Blue selection), **29 real 16×16 Toad icons** extracted from `Toad.exe` `TFRMBITMAPS` (with 1-bit transparency mask), zero raw JSON across all menus, sortable native Toad Data Grids, Jump Search (`Ctrl+J`).

### Key Files
- `Cargo.toml`: `eframe 0.38` (`glow`, `default_fonts`, `clipboard`, `x11`, `wayland`), `egui_extras 0.38`, `image 0.25`, `oracle-rs 0.1.7`, `rusqlite 0.35`, `tokio 1`, `aes-gcm 0.10`, `clap 4`.
- `src/main.rs`: Native desktop entry (`#![windows_subsystem = "windows"]` on Windows release + `AttachConsole` for CLI `doctor`/`tnsping`/`exec`) + unit tests.
- `src/native_ui.rs`: Complete `eframe::App` GUI (uses `egui 0.38` `fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame)` and `egui::Panel::{top,bottom,left}` + `egui::CentralPanel::default().show(ui, ...)`).
- `src/toad_icons.rs`: 29 real Toad 16×16 PNG icons + `toad_logo.png` embedded via `include_bytes!`.
- `src/db/mod.rs`: `OracleBackend` trait + `SessionManager`.
- `src/db/oracle_thin.rs`: Pure-Rust Oracle Thin driver backend (`oracle-rs`) with auto-reconnect, `OracleDate`/`OracleTimestamp` formatting, and live `V$`/`DBA_*` queries.
- `src/db/sandbox.rs`: Built-in SQLite Oracle-compatible `ORCL_SANDBOX` (`HR`/`SCOTT`, 55 object types).
- `src/sql_engine.rs`: SQL comment stripper, statement splitter, SQL formatter, case transform, `make_code`/`strip_code`, bind variable extractor, Navigator AST builder, Rule Universe Code Analysis (McCabe/Halstead/MI).
- `src/store.rs`: Local SQLite store (`connections` with AES-GCM password encryption, `sql_recall`, `spool`, `snippets`, `options`, `health_runs`, `workspaces`, `favorites`).
- `src/tns.rs`: `tnsnames.ora` / `sqlnet.ora` / `ldap.ora` parser/editor + real TCP `tnsping`.
- `src/paths.rs`: Portable (`--portable`, `VOAD_PORTABLE=1`, `voad.portable`, or `*portable*.exe` -> `./voad-data`) vs Installed (`%APPDATA%\Voad` / `~/.voad`).
- `assets/windows/`: `voad.ico` (real Toad `MAINICON`), `voad.rc` (PE `VS_VERSION_INFO`), `voad.manifest` (`asInvoker`, Win10/11, PerMonitorV2).
- `assets/toad/`: `toad_main.ico`, `toad_logo.png`, `terd_{key,fk,index}.ico`, `icons/*.png` (29 real Toad 16×16 icons).
- `installer/windows/voad.nsi`, `scripts/package-windows-release.sh`, `.github/workflows/{ci,release}.yml`.
- `docs/toad_reverse_engineering_spec.md`, `docs/voad_vs_toad_gap_analysis.md`.

---

## 4. Extracted Toad 14.0 Reference Material (Google Drive `Toad` Folder)
- **Google Drive Folder `Toad`**: ID `1jk7RhwstQWHjLnxc1Sqi11mypD8P90aQ`
- Original installer: `Toad_for_Oracle_2020R2_x64_Full.exe` (file ID `137f1kYyWnfBawqWqVshbcrPauurZmkNZ`)
- **Uploaded Reference Bundle in Drive `Toad/Voad_Extracted_References`** (`https://drive.google.com/drive/folders/1_U5n5HUGGfj0Hei30uzCFG_QjgCn2iUk`):
  - `MEMORY.md` & `AGENTS.md` — full engineering memory & agent rules.
  - `toad_reverse_engineering_spec.md` — full reverse-engineered Toad 14.0 architecture, active tabs, menus, login flow, DFM analysis.
  - `voad_vs_toad_gap_analysis.md` — module-by-module VOAD vs TOAD 14.0 gap matrix.
  - `dfm_parser.py` — Delphi `TPF0` DFM binary parser used on the 1,085 Toad forms.
  - `rea_desktop_evidence.json` — REA PE/desktop evidence record.
  - `toad_1085_dfms.tar.gz` (2.7 MB) — **ALL 1,085 extracted Delphi `TPF0` DFM forms** from `Toad.exe`.
  - `toad_client_files.tar.gz` (1.6 MB) — **ALL Toad `ClientFiles/`** (`RuleSets/`, `ScriptMgr/`, `unixjobs/`, `User Files/`).
  - `toad_all_945_icons.tar.gz` (296 KB) — **ALL 945 transparent 16×16 PNG icons** from `TFRMBITMAPS` + `action_image_index_map.json` (170 `TAction -> ImageIndex` mappings).
  - `toad_reference_pack.tar.gz` (7.9 MB) — `RuleUniverse.xml`, `DatabaseProbe.txt`, `data_gen*.pk*`, `utPLSQL/`, `docs/`, and the 29 curated toolbar icons.

---

## 5. Active Task in Progress (Resume Immediately Here!)
The user's latest request requires a **deep, non-superficial implementation + positive & negative tests** of 4 core Toad modules + Per-Connection MDI layout:

1. **Per-Connection MDI Window Tabs (Exact Toad Layout)**:
   - Replace the static 12-button Window Bar with a **real per-connection MDI workspace** (`ConnectionWorkspace` struct keyed by `session_id`!).
   - Each connection owns its own open MDI windows list (starting with `Editor 1` automatically when connected).
   - Opening `Editor`, `Schema Browser`, `Session Browser`, `Tablespaces`, `Database Browser`, etc. adds a closeable tab `[icon] <Title> [x]` to the active connection's Window Bar (or activates it if already open, while allowing multiple `Editor` windows!).
   - Switching connections on the Connection Bar switches the Window Bar & active view seamlessly to that connection's state (its own SQL tabs, Schema Browser schema/object/detail, Session Browser data, Tablespaces data).

2. **Session Browser (`TSessionBrowserForm`) — Full Functionality**:
   - Backend queries in `oracle_thin.rs` are ALREADY upgraded (all 4 upper tabs + all 11 lower tabs + `trace_on`/`trace_off`).
   - Wire ALL UI controls in `src/native_ui.rs`:
     - **Auto Refresh** checkbox + interval seconds (using `Instant` timer + `ctx.request_repaint_after`).
     - **Fetch Details** checkbox.
     - **Filter Presets** dropdown/buttons (`All`, `Active Only`, `User Sessions`, `Blocking/Waiting`, `Toad/Voad`) + text search.
     - **All 11 bottom detail tabs** (`Session`, `Process`, `IO`, `Waits`, `Current Statement`, `Open Cursors`, `Access`, `Locks`, `RBS Usage`, `Long Ops`, `Statistics`).
     - Inside **Current Statement** tab: **Format Statement** checkbox, **Explain Plan** button, **Send to Editor** button, **Copy SQL** button.
     - Action toolbar: `Kill Session (IMMEDIATE)`, `Disconnect`, `Cancel SQL`, `Trace ON`, `Trace OFF`, `Refresh`, `Copy CSV`.

3. **Editor (`TFormToadEditor`) — Full Functionality, Snippets & Shortcuts**:
   - **All shortcuts**: `F9`/`Ctrl+Enter` (Run Statement / selected text), `F5` (Run Script), `Ctrl+E` (Explain Plan), `F8` (SQL Recall), `F4` (**Describe Object** popup showing Columns/Indexes/Constraints/Script), `Ctrl+Shift+F` (Format), `Ctrl+U`/`Ctrl+L` (UPPER/lower), `Ctrl+F` (**Find & Replace** bar with Find Next/Replace/Replace All/Case Sensitive), `Ctrl+G` (**Goto Line**), `Ctrl+Space` (**Autocomplete pick-list** from live schema objects + SQL/PLSQL keywords), `Ctrl+S` (Save Named SQL), `Ctrl+N` (New SQL Tab), `F2` (Toggle Full-Screen Editor).
   - **Snippets Panel**: Filter, click to insert, **+ Add Snippet**, **Delete Snippet** (persisted in `UserStore`).
   - **Data Grid**: Export/Copy as **CSV**, **JSON**, or **INSERT statements**; long-text/CLOB cell viewer popup.
   - **Toolbar**: Add Commit, Rollback, Describe (`F4`), Find/Replace (`Ctrl+F`), Autocomplete (`Ctrl+Space`), Full-Screen (`F2`).

4. **Schema Browser (`TfrmObjects`) — Full Functionality**:
   - All 55 object types, live schemas, Quick Filter, **Favorites** (`★ Add/Remove Favorite` persisted in `UserStore`), Compile Invalid.
   - Object actions: `Select * in Editor`, `Send Script to Editor`, `Describe`, `Drop Object` (with confirmation), `Truncate Table` (with confirmation).
   - Interactive **`Data` tab**: WHERE filter, Refresh, **Insert / Update / Delete row** modal wired to `OracleBackend::edit_table_row`, Copy CSV/JSON/INSERTs.

5. **Tablespaces (`TfrmTableSpaces`) — Full Functionality**:
   - Backend queries in `oracle_thin.rs` are ALREADY upgraded (all 5 tabs: `Space`, `Files`, `Objects`, `Free Space`, `IO Stats` + `USER_TABLESPACES` fallback).
   - Wire UI actions: Refresh, Filter, Copy CSV, **Resize Datafile / Add Datafile DDL generator** -> sends DDL to Editor.

6. **Positive & Negative Unit Tests**:
   - Add thorough positive & negative tests in `src/main.rs` (or `tests/`) covering:
     - `format_oracle_date` & `format_oracle_timestamp` (valid, midnight, timezone +/-, edge values)
     - Editor: SELECT/DML/script/Explain/Code Analysis/Formatter/Navigator/Snippets CRUD/SQL Recall (positive & negative: read-only block, syntax error, empty SQL)
     - Schema Browser: 55 object types, list/filter/detail/KV tabs/edit_table_row/compile_invalid (positive & negative: nonexistent object/schema, read-only edit blocked)
     - Session Browser: all 4 tabs, presets, detail, actions (`kill`/`disconnect`/`cancel_sql`/`trace_on`/`trace_off`, negative unsupported action)
     - Tablespaces: all 5 tabs + valid `PCT_USED`
     - Per-Connection MDI workspace tab management (open/close/switch connection preserves independent tabs).

7. **Release (`v1.3.0`)**:
   - Bump `Cargo.toml`, `assets/windows/voad.rc`, `assets/windows/voad.manifest`, `AGENTS.md` to `1.3.0`.
   - Run `cargo test`, `cargo clippy --all-targets`, `cargo check --target x86_64-pc-windows-gnu`.
   - Commit, tag `v1.3.0`, push `main` + `v1.3.0` (GitHub Actions builds, signs, ClamAV-scans, and publishes Release `v1.3.0`).
