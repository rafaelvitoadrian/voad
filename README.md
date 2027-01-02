# VOAD

[![CI](https://github.com/rafaelvitoadrian/voad/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/rafaelvitoadrian/voad/actions/workflows/ci.yml)
[![Windows UI regression](https://github.com/rafaelvitoadrian/voad/actions/workflows/windows-regression.yml/badge.svg)](https://github.com/rafaelvitoadrian/voad/actions/workflows/windows-regression.yml)
[![Antivirus](https://github.com/rafaelvitoadrian/voad/actions/workflows/antivirus.yml/badge.svg)](https://github.com/rafaelvitoadrian/voad/actions/workflows/antivirus.yml)
[![License MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

VOAD is an open-source desktop client for Oracle Database on Windows and Linux. Write SQL and PL/SQL, browse schemas, inspect query plans and monitor sessions in one workspace. The native Rust client connects through a bundled Thin driver. No Oracle Instant Client is required for direct connections.

**[Download v1.4.57](https://github.com/rafaelvitoadrian/voad/releases/tag/v1.4.57)** · [Verify a download](#verify-a-download) · [Try the sandbox](#quick-start) · [Panduan Indonesia](docs/mulai.md) · [Get help](SUPPORT.md)

![VOAD SQL Editor and Data Grid with sample employees from the local HR sandbox](docs/screenshots/editor.png)

## Install

Choose one package from [the v1.4.57 release](https://github.com/rafaelvitoadrian/voad/releases/tag/v1.4.57). Download **SHA256SUMS.txt** from the same release. [Check the file](#verify-a-download) before launching it.

| Platform | Package | How to start | Local data |
| --- | --- | --- | --- |
| Windows x64 | `*-portable.exe` | Save in a writable folder and keep “portable” in the filename | `voad-data` next to the EXE |
| Windows x64 | `*-portable.zip` | Extract the folder and run `voad-portable.exe` | `voad-data` next to the EXE |
| Windows x64 | `*-setup.exe` | Run the installer and open VOAD from Start | `%APPDATA%\Voad` |
| Linux x64 | `*-linux-x64.tar.gz` | Extract the archive and run `./voad` in a graphical session | `~/.voad` |

[Troubleshooting and login logs](https://github.com/rafaelvitoadrian/voad/blob/main/docs/database_login.md) · [Online guide](https://github.com/rafaelvitoadrian/voad#readme)

The Linux package needs glibc 2.39 or later. On Ubuntu 24.04 with X11, install `libxkbcommon-x11-0` and a working OpenGL driver (Mesa package `libgl1-mesa-dri`). For older distributions, [build from source](#build-from-source). Before upgrading, close VOAD and back up its local data directory securely. Keep portable data separate from shared software packages.

## Verify a download

For **v1.4.57**, check the matching SHA256SUMS.txt, antivirus.txt and defender.txt on the [release page](https://github.com/rafaelvitoadrian/voad/releases/tag/v1.4.57). Windows may show an unknown publisher. Back up local data before upgrading. Existing profiles require renewed consent before storing credentials in the OS vault. Linux users who enable Save Pwd need Secret Service and /usr/bin/secret-tool (libsecret-tools on Ubuntu).

**[v1.4.56 scan report](docs/security/v1.4.56-dual.txt)** · [GitHub Actions scan log](https://github.com/rafaelvitoadrian/voad/actions/runs/53178687375) · [Latest weekly check](https://github.com/rafaelvitoadrian/voad/actions/workflows/antivirus.yml)

On 1 January 2027 UTC, ClamAV 1.5.5 and Microsoft Defender each reported **0 detections across the same 6 files** for the published v1.4.56 release. The report records each SHA-256 digest, scan time, engine and definition version. Check the version and hash before relying on a result. A scan cannot rule out all threats. The weekly check scans the latest public release, including its Windows EXE, installer, ZIP and Linux archive. It does not scan unreleased changes on main.

The published v1.4.56 executable failed to start on a Windows Server 2022 test VM. See the [candidate checks](https://github.com/rafaelvitoadrian/voad/pull/7) before deploying to that environment.

### Windows PowerShell

Open PowerShell in the download folder. Change the filename if you chose a different package. This example checks the downloaded file against its exact entry in the manifest.

```powershell
$file = "voad-v1.4.57-windows-x64-portable.exe"
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash
$entry = "$hash  $file"
if ((Get-Content -LiteralPath .\SHA256SUMS.txt) -notcontains $entry) {
    throw "Missing entry or SHA-256 mismatch. Do not run this file."
}
"SHA-256 matches"
```

If Microsoft Defender is active, use **Scan with Microsoft Defender** on the file or run `Start-MpScan -ScanType CustomScan -ScanPath (Resolve-Path -LiteralPath $file).Path`. Review Windows Security for findings. For an EXE, check **Properties → Digital Signatures**. Check defender.txt for the signer and timestamp. If the release includes voad-codesign-public.cer, its Windows packages are self-signed. Windows may warn about an unknown publisher. Keep protection enabled and do not install a downloaded certificate as a trusted root.

### Linux

```sh
file=voad-v1.4.57-linux-x64.tar.gz
digest=$(sha256sum -- "$file") && grep -Fx -- "$digest" SHA256SUMS.txt && echo "$file: OK"
```

Proceed only if the exact filename reports `OK`. Compare the digest with the linked report as well. If a hash differs or a scanner flags the file, stop and follow [SECURITY.md](SECURITY.md). Checksums verify integrity. They do not independently authenticate the publisher.

## Quick start

Try VOAD without a database account. The HR sandbox uses local sample data and emulates a subset of Oracle behavior.

1. If Database Login opens, close it. Choose **Session → Connect Sandbox (HR)**.
2. Paste this query into the Editor and press **F9**.

   ```sql
   SELECT employee_id, first_name, last_name, department_id
   FROM employees
   ORDER BY employee_id;
   ```

3. Check the Data Grid. An unmodified v1.4.56 sandbox returns 17 rows. Open **Database → Schema Browser** to inspect EMPLOYEES or **Database → Monitor → Session Browser** to explore sample sessions.

### Connect to Oracle

Open **New Connection** and select **Direct**. Use the host, listener port, service name or SID supplied by your DBA. For a local alias select **TNS**. Choose **Test**, then **Connect**. See the [login and troubleshooting guide](docs/database_login.md).

Start with a least-privileged test account. Leave **Save Pwd** unchecked on shared computers and removable media. Keep profiles, logs and SQL history private. Review transaction mode before editing data. Oracle DDL can commit changes automatically. After a lost connection, verify the transaction outcome before retrying a write.

## What you can do

| Tool | Workflows |
| --- | --- |
| **SQL and PL/SQL Editor** | Run statements and scripts, jump from an execution error to its statement, use bind variables and autocomplete, inspect execution plans and DBMS Output, and track or cancel queries in Query Viewer. |
| **Data Grid** | Browse results as Oracle rows arrive, sort and filter rows, resize columns, inspect long values, and export CSV, JSON, or SQL INSERTs. Minimize Results to the right-side tab and restore it without losing fetched rows. |
| **Schema Browser** | Inspect objects, columns, indexes, constraints, and DDL. Filter and edit table rows where your connection permits it. |
| **Session Browser and Tablespaces** | Use **Details** to place session details on the left, right, or below the list. Drag the divider to resize or double-click to reset. Inspect sessions, locks, waits, and storage usage. Session cancellation, tracing, and other administrative actions depend on Oracle grants. |
| **Query Builder** | [Build a query](docs/voad_1_4_56.md) with CTEs, choose aliases and edit nested conditions. |
| **Workspaces** | Switch between connections with separate worksheet and tool tabs. Save and restore named workspaces. |

### Editor shortcuts

| Shortcut | Action |
| --- | --- |
| `F9` / `Ctrl+Enter` | Run a statement or selected SQL |
| `F5` | Run a script |
| `Ctrl+E` | Explain the statement |
| `F4` | Describe the object at the cursor |
| `F6` | Switch focus between Editor and Results |
| `F10` | Open the context menu in the focused Editor or Data Grid |
| `Ctrl+Space` | Open SQL and schema suggestions |
| `Ctrl+R` | Find and Replace |

## Screenshots

These screenshots use the HR sandbox on Linux. The main branch may differ from packaged releases.

[Dark Editor](docs/screenshots/editor-dark.png) · [Dark Session Browser](docs/screenshots/session-browser-dark.png) · [Compact Session Browser](docs/screenshots/session-browser-compact.png) · [Dark Login](docs/screenshots/login-dark.png)

### Schema Browser

![Schema Browser showing column names, Oracle types, nullable fields, and the primary key for HR.EMPLOYEES](docs/screenshots/schema-browser.png)

### Session Browser

![Session Browser showing sessions grouped by program and the selected session's details](docs/screenshots/session-browser.png)

### Database Login

![VOAD Database Login with the saved HR sandbox profile and TNS settings](docs/screenshots/login.png)

## Build from source

Install [Rust stable](https://rustup.rs/), Git and a C toolchain. On Windows, install Visual Studio Build Tools with **Desktop development with C++** for the default MSVC toolchain. On Ubuntu and Debian, install the native build dependencies first.

```sh
sudo apt install build-essential cmake pkg-config libgl1-mesa-dev \
  libx11-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev
```

```sh
git clone https://github.com/rafaelvitoadrian/voad.git
cd voad
cargo run --locked --release
```

Use `cargo run --locked --release -- --portable` to store app data beside the executable. From the source checkout, these commands run the local tests, check the runtime configuration, and execute a sandbox query.

```sh
cargo test --locked --all
cargo clippy --all-targets
cargo run -- doctor
cargo run -- exec 'SELECT * FROM departments'
```

For Windows cross-compilation from Linux, install the x86-64 MinGW-w64 toolchain and run `rustup target add x86_64-pc-windows-gnu` before `cargo build --locked --release --target x86_64-pc-windows-gnu`.

## Release readiness

[Published packages](https://github.com/rafaelvitoadrian/voad/releases) are built from release tags. The source tag matches the published version. See the [stability checklist](docs/stable.md) for remaining validation, including Windows upgrades, credential storage, live Oracle coverage and UI timing. The [release evidence](docs/voad_1_4_56.md) distinguishes sandbox checks from tests against Oracle XE.

## Guides

[Login](docs/database_login.md) · [Editor](docs/editor.md) · [Query Builder](docs/voad_1_4_56.md) · [Session Browser](docs/session_browser.md) · [Roadmap](todo.md)

## Join the project

Try a query in the HR sandbox, improve a guide, or help reproduce an [open issue](https://github.com/rafaelvitoadrian/voad/issues). Reports and pull requests in English or Indonesian are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for the fork workflow and checks. Read the [code of conduct](CODE_OF_CONDUCT.md) before participating.

Keep database credentials, customer data and private SQL out of issues. Follow the [security policy](SECURITY.md) for sensitive reports.

## License

VOAD source is available under the [MIT license](LICENSE). See [third-party notices](THIRD_PARTY_NOTICES.md) for the bundled driver and fonts. VOAD is an independent project. Oracle Database and optional commercial tools require their own licenses.
