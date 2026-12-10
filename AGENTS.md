# AGENTS.md — Voad (Rust Oracle IDE, target: 100% parity with Toad for Oracle 14.0)

## Required skill — read on every VOAD request

- Read and apply [SKILL.md](SKILL.md) at the start of every VOAD request and before implementation, including a resumed session. Do not substitute conversation memory for reading the file.
- When GitHub is available, check the latest skill on the requested repository's `main` without overwriting local work. The skill explains reference discovery, DFM/runtime evidence, tool-owned MDI results, dialogs, state, tests and release verification.
- The discoverable skill entrypoint is [.agents/skills/voad-toad-dfm/SKILL.md](.agents/skills/voad-toad-dfm/SKILL.md). Root SKILL.md is the single source of truth. Update it when the user establishes a new implementation rule.
- The required fidelity includes original icons, control appearance/layout and every applicable usage flow, including Add/Edit/Apply/Save/Delete/Cancel and conditional actions. A read-only view, SQL preview or main button alone does not establish complete Toad parity; follow the detailed mapping and verification rules in SKILL.md.

## Project
- Repo: https://github.com/rafaelvitoadrian/voad (branch `main`, version `v1.4.14`)
- Goal: every Toad for Oracle 2020 R2 (14.0.75.662 x64) feature exists and works in Voad, incl. active tabs per object type and login flow.
- Stack: Rust 2024, 100% Pure Native Rust Desktop GUI (`eframe` / `egui` / `glow` — ZERO WebView, ZERO HTML/JS, ZERO TCP ports, ZERO external DLLs), real Toad 14.0 icon assets (`assets/toad/`, `assets/windows/voad.ico`), `oracle-rs` (pure-Rust Thin driver with auto-reconnect), `rusqlite` (local store + `ORCL_SANDBOX`).
- Reference material (outside repo, may need re-extraction): Toad installer in Google Drive folder `Toad` (file ID `137f1kYyWnfBawqWqVshbcrPauurZmkNZ`) -> MSI -> 592 files + 1,085 Delphi DFM forms. Specs: `toad_reverse_engineering_spec.md`, `voad_vs_toad_gap_analysis.md` in the conversation artifact dir.

## Layout
- `MEMORY.md` Full engineering memory, bug history, Google Drive references, and active task blueprint (READ FIRST!)
- `docs/toad_reverse_engineering_spec.md` & `docs/voad_vs_toad_gap_analysis.md` Reverse-engineered Toad 14.0 specs & gap matrix
- `src/main.rs` Pure native desktop entry point + CLI (`tnsping`, `exec`, `doctor`, `--portable`; zero TCP ports, zero WebView)
- `src/native_ui.rs` and `src/native_ui/` 100% Pure Native Rust Desktop IDE (`eframe`/`egui` Light & Dark themes, Login, Editor, 55-type Schema Browser, Session Browser, DB Browser, Tablespaces, Health Check, Query Builder, ER Diagram, Create Object, Compare, Import/Export, Diagnose, Team Coding, utPLSQL, Automation, Options)
- `src/toad_icons.rs` + `assets/toad/icons/` contain the original 16×16 icons from `Toad.exe` `TFRMBITMAPS`.
- `src/db/` backends: `oracle_thin.rs` (real Oracle with auto-reconnect, `OracleDate` formatting, live Session Browser & Tablespaces queries), `sandbox.rs` (SQLite mock)
- `src/paths.rs` Portable vs Installed data dir; `src/tns.rs`; `src/store.rs`; `src/sql_engine.rs`; `src/crypto.rs`
- `build.rs` + `assets/windows/` PE resources (real Toad `MAINICON`, manifest, version info)
- `installer/windows/voad.nsi`, `scripts/package-windows-release.sh`, `.github/workflows/{ci,release}.yml`

## Commands
- Test: `cargo test` ; lint: `cargo clippy --all-targets`
- Run native desktop app (zero ports): `cargo run` (or `cargo run -- --portable`)
- Diagnostics: `cargo run -- doctor`
- Live Oracle integration: `cargo test oracle_ -- --ignored --test-threads=1` using the disposable fixture in `MEMORY.md`. Session Browser and Editor details are in `docs/session_browser.md` and `docs/editor.md`.
- Windows cross build: `cargo build --release --target x86_64-pc-windows-gnu` (needs `gcc-mingw-w64-x86-64`)
- Full release (sign + installer + zip + tar): `scripts/package-windows-release.sh`
- Scan: `clamscan -r dist/` and `yara`; verify signature: `osslsigncode verify -in <exe>`

## Rules
- Never commit `.pfx/.key/.pem`, `dist/`, or secrets. Real signing uses secrets `WINDOWS_PFX_BASE64` / `WINDOWS_PFX_PASSWORD`.
- No UPX/packers. Keep PE metadata + manifest intact.
- Zero WebView, zero TCP ports, zero raw JSON in UI, zero external DLLs on Windows.
- Features must hit real Oracle through `OracleBackend`; the sandbox may mirror it but mock-only data is NOT "done".
- Every completed module must include positive AND negative unit tests.
- Database tools must own MDI tabs, parameters and typed results per connection. Do not substitute a floating form, a shared Diagnose page, or a SQL template requiring execution in Editor. Follow the DFM tool/page structure where established; confirmation and login dialogs remain dialogs.
- Default application release workflow: once tests & Windows check pass for runtime changes, bump version (`Cargo.toml`, `assets/windows/voad.rc`, `assets/windows/voad.manifest`), commit, tag `vX.Y.Z`, and push `main` + tag to trigger GitHub Release. Skill/documentation-only changes are committed and pushed without an application version bump or binary release unless requested by the user.
- Reply in Indonesian, concise.

## Gap backlog (tick when closed)

### A. Implemented but unproven
- [x] A1 Verify `oracle-rs` Thin against Oracle XE 21c with the opt-in release smoke test
- [ ] A2 Replace mock DBA data with real queries (V$/DBA_*/DBMS_*): Health Check, Database Probe, AWR/ADDM, SGA Trace/Top SQL, Alert Log (V$DIAG_ALERT_EXT), Log Switch Map (V$LOG_HISTORY), ASM, NLS, PL/SQL Profiler (DBMS_PROFILER/HPROF)
- [ ] A3 utPLSQL: run tests live (ut.run), parse reporters
- [ ] A4 Team Coding: back with real VCS (Git) + DB object DDL; Automation Designer: persistent real actions
- [ ] A5 Connections: TCPS/wallet, LDAP, OS auth, SYSDBA/SYSOPER, proxy auth, Oracle Client Home — test each
- [ ] A6 Browser-verify all 14 enterprise menus + Jump Search + Workspaces + Ctrl+Space/F/G
- [ ] A7 Run `.exe` + installer on Windows (Portable vs Installed mode, uninstall, shortcuts)
- [ ] A8 Restart preview server on v1.0.0 binary

### B. Missing / not equal to Toad
- [ ] B1 PL/SQL Debugger (DBMS_DEBUG_JDWP: breakpoints, step in/over/out, watch, call stack, modify vars)
- [x] B2 Session Browser: kill and disconnect, blocker/waiter navigation, session SQL and plan, waits and long operations
- [ ] B3 Export/Import: Export Dataset to Excel/PDF/XML/HTML/CSV/JSON/INSERTs, Export Wizard, Data Pump/EXP/IMP runners
- [ ] B4 SQL*Plus-compatible Script Runner (`@file`, `DEFINE`, `ACCEPT`, `SPOOL`, `WHENEVER`, `SET`, `PROMPT`, substitution vars)
- [ ] B5 Git/SVN integration for Team Coding (commit, diff, history, branches)
- [ ] B6 Native-like desktop UX: docking MDI windows, themes/skins, full keyboard shortcut map, Preferences (Options) parity
- [ ] B7 Optional Toad-suite modules: Data Modeler-lite, Spotlight-style monitor (decide scope with user)

### C. Not audited
- [ ] C1 Diff all 1,085 DFM forms vs Voad windows; produce per-form checklist (dialogs, tabs, options, shortcuts)
- [ ] C2 Compare Preferences/Options tree, menu bar and toolbar item-by-item
- [ ] C3 Object-type tabs: verify each of 55 types shows the exact Toad tabs with real data
- [ ] C4 Re-verify Schema Compare/Data Compare/Rebuild Table/Dependency/Generate Schema Script depth

### D. Distribution
- [ ] D1 Real OV/EV code-signing cert in GitHub secrets (self-signed now -> SmartScreen warns)
- [ ] D2 Optional MSI/winget/scoop packages; arm64 Windows build; macOS build
- [ ] D3 Auto-update check + signed release feed
