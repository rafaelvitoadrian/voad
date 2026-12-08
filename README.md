# Voad — Rust Oracle Database IDE (Toad for Oracle 14.0 Edition)

**Voad** is a complete, clean-room **Rust** Oracle Database IDE & Administration Client engineered by reverse-engineering the architecture, UI layout, active tabs, workflows, and bundled documentation of **Toad for Oracle 2020 R2 (v14.0.75.662 x64)**.

It compiles to a **single native Rust binary** with an embedded desktop-grade MDI interface, a **pure-Rust async Oracle Thin Driver (`oracle-rs`)** requiring zero Oracle Instant Client / OCI libraries, and a **built-in Oracle-compatible Local Sandbox (`ORCL_SANDBOX`)** so every feature runs immediately out of the box.

## Key Features

### 1. Oracle Database Login & Connection Manager (`TfrmLogin`)
- **Saved Connections Grid**: Grid, Tabbed by User, Tabbed by Server, and Tabbed by Connect Method views; Favorites (`★`), per-connection color coding, Read-Only sessions, AES-256-GCM encrypted password storage, encrypted Export/Import, Batch Test Connections, and live **TNSPing** (real TCP Oracle TNS `CONNECT_DATA=(COMMAND=ping)` packet).
- **Exact Connection Method Tabs** (`TNS` active by default):
  - **TNS** *(Active)*: Parses real `tnsnames.ora` (`$TNS_ADMIN`, `$ORACLE_HOME/network/admin`, or `~/.voad/network/admin`), previews raw TNS entry, and supports **Send TNSNames entry to "Direct" tab**.
  - **Direct**: Host, Port (`1521`), **Service Name** *(default)* / **SID**, Instance Name, Protocol (`TCP` / `TCPS` TLS), and Oracle Wallet path.
  - **LDAP**: LDAP descriptor support + `ldap.ora` editor.
- **Connect As Roles**: `Normal`, `SysASM`, `SysBackup`, `SysDBA`, `SysDG`, `SysKM`, `SysOper`.
- **Installed Clients**: `SQLNET Editor`, `TNSNames Editor`, `LDAP Editor` with live file existence/read-only indicators.

### 2. SQL & PL/SQL Editor (`TFormToadEditor`)
- **Multi-Tab Workspace**: `SQL`, `PL/SQL`, `Text`, `RMAN`, `Hex` tabs + **SQL Desktop Layout** (`Data Grid` active by default) and **PL/SQL Desktop Layout** (`Call Stack` active by default).
- **Left Dock**: Live **Navigator** AST outline (click any table/CTE/procedure/cursor/variable to jump to line) & **Code Snippets** library.
- **Bottom Dock Panels**: `Messages`, `Data Grid` (CSV/JSON/SQL INSERT export, column calculations), `Auto Trace`, `DBMS Output`, `Query Viewer`, `Explain Plan` (`DBMS_XPLAN` + execution tree), `Script Output`, `Code Analysis` (rules + McCabe Cyclomatic Complexity, Halstead Volume, Maintainability Index), `Call Stack`, `Breakpoints`, `Watches`, `Profiler`, `PL/SQL Results`.
- **Keyboard Shortcuts**: `F9` Execute Statement, `F5` Execute Script, `Ctrl+E` Explain Plan, `F4` Describe Object, `F8` SQL Recall, `Ctrl+Shift+F` Format Code, `Ctrl+B`/`Ctrl+Shift+B` Comment/Uncomment, `F2` Fullscreen, `F11`/`F12` Commit/Rollback, `Ctrl+J` Jump Search.

### 3. Schema Browser (`TfrmObjects` + RHS Object Tabs)
- **4 LHS Display Styles**: `Dropdown`, `Tabbed (Multi-line)`, `Tabbed (Single row)`, `Treeview`.
- **22+ Oracle Object Types** with Toad-authentic default active RHS tabs:
  - **Tables** → **`Columns`** *(active)*, `Indexes`, `Constraints`, `Triggers`, `Data` (full Insert/Update/Delete row editor), `Script`, `Partitioning`, `Grants`, `Synonyms`, `Stats/Size`, `Referential`, `Used By`, `Policies`, `Auditing`.
  - **Views** → **`Columns`** *(active)* + 11 tabs.
  - **Procedures / Functions / Packages** → **`Source`** *(active)* + 8 tabs.
  - **Triggers** → **`Source`** *(active)*, `Columns`, `Errors`.
  - **Users** → `Info`, **`Role Grants`** *(active)* + 9 tabs.
  - **Tablespaces** → **`Datafiles`** *(active)* + 6 tabs.
  - Plus **Compile Invalid Objects**, **Favorites**, **Quick Filter**, **Send to Editor**.

### 4. DBA, Monitoring, Comparison & Utilities
- **Session Browser** (`Sessions` active, `Locks`, `RBS Usage`, `Waits` + 11 session detail tabs + preset filters + Kill/Disconnect/Cancel SQL/Trace).
- **Database Browser** (`Overview`, `Pluggable DBs` active, `Instance`, `Database`, `Options`, `Parameters`, `Redo Logs`).
- **Tablespaces** (`Space` active with utilization bars, `Files`, `Objects`, `Space History`, `IO History`).
- **DB Health Check** (`Checks`, `Settings`, `Schemas`, `Report Output` active, `Diffs Since Last Run`).
- **Compare Schemas** & **Compare Data** with automated Oracle Sync Script generation.
- **Object Search** (Object Names, Column Names, PL/SQL Source), **Export DDL**, **Spool SQL**, **Script Manager**, and **Toad Options** (Classic, Slate Blue, Dark Pro, High Contrast themes).

## Quick Start

```bash
# Build & launch the Voad IDE server (default http://127.0.0.1:7878)
cargo run --release

# Custom host/port
cargo run --release -- serve --host 0.0.0.0 --port 8080

# CLI Utilities
cargo run -- tnsping ORCL_SANDBOX
cargo run -- exec "SELECT * FROM hr.departments"
cargo run -- exec "SELECT SYSDATE FROM DUAL" --connect user/pass@127.0.0.1:1521/FREEPDB1
cargo run -- doctor
```

## v1.0.0 — Release, Portable vs Installer, Signing

| Edition | File | Data location |
|---|---|---|
| Portable | `voad-v1.0.0-windows-x64-portable.exe` / `.zip` | `./voad-data` next to the exe (`--portable`, `voad.portable` marker, or `*portable*.exe` name) |
| Installer | `voad-v1.0.0-windows-x64-setup.exe` | `%APPDATA%\Voad` |
| Linux | `voad-v1.0.0-linux-x64.tar.gz` | `~/.voad` |

All Windows executables carry full PE version info, an `asInvoker` manifest, an icon, no packers (no UPX), and are Authenticode-signed (SHA-256 + RFC3161 timestamp).
Releases built in CI sign with `WINDOWS_PFX_BASE64` / `WINDOWS_PFX_PASSWORD` secrets when present. Otherwise a **self-signed** certificate is used (`voad-codesign-public.cer`), which Windows will not treat as a trusted publisher; SmartScreen may still warn until a CA-issued (OV/EV) certificate is configured.
Every release is gated by a ClamAV scan (`Infected files: 0`). Verify downloads with `SHA256SUMS.txt`.

CI: `.github/workflows/ci.yml` (test/clippy/Windows check). Release: `.github/workflows/release.yml` (on `v*` tags). Local build: `scripts/package-windows-release.sh`.
