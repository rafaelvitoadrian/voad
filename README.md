# Voad

Voad is a native Rust desktop client for Oracle Database with a SQL and PL/SQL editor, schema browsing, session monitoring, and a built-in sandbox. It uses egui for the desktop UI and `oracle-rs` for Oracle Thin connections.

**[Download VOAD](https://github.com/rafaelvitoadrian/voad/releases/latest)** · [Report a bug](https://github.com/rafaelvitoadrian/voad/issues/new/choose) · [Contribute](CONTRIBUTING.md) · [Security](SECURITY.md)

![Voad SQL Editor showing employees and salaries in the Data Grid](docs/screenshots/editor.png)

*SQL Editor and Data Grid with sample records from the built-in sandbox.*

## Install

| Download | Run | Local data |
| --- | --- | --- |
| Windows x64 portable EXE or ZIP | Run the downloaded EXE, or extract the ZIP and run `voad-portable.exe`. | `voad-data` beside the executable |
| Windows x64 installer | Run the `-setup.exe` package and open Voad from the Start menu. | `%APPDATA%\Voad` |
| Linux x64 tarball | Extract the archive and run `./voad` in a desktop session. | `~/.voad` |

Voad connects directly to Oracle through its bundled Thin driver, with no Oracle Instant Client installation required. Each release includes `SHA256SUMS.txt` for download verification. The v1.4.56 Windows packages use a self-signed certificate, which may trigger a Windows publisher warning. The v1.4.56 Linux tarball requires **glibc 2.39 or later**. On older Linux systems, build Voad locally using the instructions below.

The [VOAD icon set](docs/voad_1_4_53.md) is rendered in Blender and included in the application. The Linux archive also includes a [desktop entry](assets/linux/voad.desktop). With `voad` installed on your PATH, install the entry under `~/.local/share/applications/` and `assets/icons/voad.png` under `~/.local/share/icons/hicolor/256x256/apps/` for a launcher icon.

## Quick start

1. Launch Voad. If **Database Login** opens, click **Close**, then choose **Session → Connect Sandbox (HR)**.
2. Paste this query into the SQL Editor and press **F9**.

   ```sql
   SELECT employee_id, first_name, last_name, job_id, hire_date, salary, department_id
   FROM employees
   ORDER BY employee_id;
   ```

3. Open **Database → Schema Browser** and select **EMPLOYEES** to inspect its columns. To try monitoring, open **Database → Monitor → Session Browser**.

The sandbox runs locally with sample data. To connect to a real Oracle instance, open **New Connection**, select **Direct**, enter your host, port, service name or SID, and credentials, then click **Connect**. Choose **TNS** to use an alias from `tnsnames.ora`. Use **Save Pwd** if you want Voad to store the password encrypted on this machine. [Database Login guide](https://github.com/rafaelvitoadrian/voad/blob/main/docs/database_login.md)

## What you can do

| Tool | Workflows |
| --- | --- |
| **SQL and PL/SQL Editor** | Run statements and scripts, jump from an execution error to its statement, use bind variables and autocomplete, inspect execution plans and DBMS Output, and track or cancel queries in Query Viewer. |
| **Data Grid** | Browse results as Oracle rows arrive, sort and filter rows, resize columns, inspect long values, and export CSV, JSON, or SQL INSERTs. Minimize Results to the right-side tab and restore it without losing fetched rows. |
| **Schema Browser** | Inspect objects, columns, indexes, constraints, and DDL. Filter and edit table rows where your connection permits it. |
| **Session Browser and Tablespaces** | Use **Details** to place session details on the left, right, or below the list. Drag the divider to resize or double-click to reset. Inspect sessions, locks, waits, and storage usage. Session cancellation, tracing, and other administrative actions depend on Oracle grants. |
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

Screenshots show Voad v1.4.53 with the built-in sandbox on Linux.

[Dark Editor](docs/screenshots/editor-dark.png) · [Dark Session Browser](docs/screenshots/session-browser-dark.png) · [Compact Session Browser](docs/screenshots/session-browser-compact.png) · [Dark Login](docs/screenshots/login-dark.png)

### Schema Browser

![Schema Browser showing column names, Oracle types, nullable fields, and the primary key for HR.EMPLOYEES](docs/screenshots/schema-browser.png)

### Session Browser

![Session Browser showing sessions grouped by program and the selected session's details](docs/screenshots/session-browser.png)

### Database Login

![Voad Database Login with the saved HR sandbox profile and TNS settings](docs/screenshots/login.png)

## Build from source

Use a current stable Rust toolchain and a C toolchain. On Ubuntu and Debian, install the native build dependencies first.

```sh
sudo apt install build-essential cmake pkg-config libgl1-mesa-dev \
  libx11-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev
```

```sh
git clone https://github.com/rafaelvitoadrian/voad.git
cd voad
cargo run --release
```

Use `cargo run --release -- --portable` to store app data beside the executable. From the source checkout, these commands run the local tests, check the runtime configuration, and execute a sandbox query.

```sh
cargo test
cargo clippy --all-targets
cargo run -- doctor
cargo run -- exec 'SELECT * FROM departments'
```

For Windows cross-compilation from Linux, install the x86-64 MinGW-w64 toolchain and run `rustup target add x86_64-pc-windows-gnu` before `cargo build --release --target x86_64-pc-windows-gnu`.

## Guides

[Login](docs/database_login.md) · [Editor](docs/editor.md) · [Query Builder](docs/voad_1_4_56.md) · [Session Browser](docs/session_browser.md) · [Roadmap](todo.md)

## Join the project

Try a query in the HR sandbox, improve a guide, or help reproduce an [open issue](https://github.com/rafaelvitoadrian/voad/issues). Reports and pull requests in English or Indonesian are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for the fork workflow and checks. Read the [code of conduct](CODE_OF_CONDUCT.md) before participating.

Keep database credentials, customer data and private SQL out of issues. Follow the [security policy](SECURITY.md) for sensitive reports.

## License

VOAD source is available under the [MIT license](LICENSE). See [third-party notices](THIRD_PARTY_NOTICES.md) for the bundled driver and fonts. VOAD is an independent project. Oracle Database and optional commercial tools require their own licenses.
