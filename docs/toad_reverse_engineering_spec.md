# Reverse Engineering Specification — Toad for Oracle 2020 R2 (v14.0.75.662 x64) → Rust (`voad`)

## 1. Artifact Identity & REA Evidence

| Artifact | Path / Origin | Size | SHA-256 | REA Evidence ID |
|---|---|---|---|---|
| Suite Bundle Installer | Google Drive `Toad/Toad_for_Oracle_2020R2_x64_Full.exe` | 568,881,888 B | `1e7bc6b2af095aef3f9c2b207be64e64068907ccafcdb4719d732855a32e86ea` | `ev_6b9ceed2e847370dbfe20a938372db176e5fbbefdc8307ce720e749db89c6fea` |
| Main Application Executable | `Toad.exe` (PE32+ x64, Delphi, 1,085 `TPF0` DFM forms) | 163,917,312 B | `562d803ba77c4e74f6809780b3f7d0642ec1e883a3f06952e38c53332b7b6a50` | `ev_f6ea0b113a7a85fbe1613c17954949b1c8ffd7cd93eb93d78cadcdeb0ebb3215`, `ev_bf44722d32d11870eff455e3142fed7dd13ffbd355c04a791cf924e6cfb42a56` |

### Bundle Composition (WiX Burn v2 `.wixburn`)
- Stub PE32 (`0x0..0x7a200`, 500,224 B) + UX MSZIP CAB (`0x7a200`, 2,601,969 B, 45 files incl. `BurnManifest`) + Authenticode signature (`0x2f55f8`, 6,304 B) + Attached MSZIP CAB (`0x2f6e98`, 565,767,079 B):
  - `a0`: `ToadforOracle_14.0.75.662_x64_En.msi` (170.3 MB — 592 files across `cab1.cab`, `cab2.cab`, `cab3.cab`)
  - `a1`: `SpotlightOnOracle_10.10.0.82_x64_En.msi` (67.1 MB)
  - `a2`: `SQLOptimizerForOracle_9.3.3.1526_x64_En.msi` (130.9 MB)
  - `a3`: `BenchmarkFactory_8.4.0.411_x64_En.msi` (51.4 MB)
  - `a4`: `CodeTesterOracle_3.6.0.113_x64_En.msi` (55.0 MB)
  - `a5`: `ToadDataModeler_7.3.0.252_x64_En.msi` (105.5 MB)

### Bundled Documentation & Data Files Analyzed
- `docs/GuideToUsingToadForOracle.pdf` (291 sections), `docs/ReleaseNotes.pdf` (104 sections), `docs/InstallationGuide.pdf` (29 sections), `docs/TeamCoding_GettingStarted.pdf` (25 sections), `docs/Toad.chm` (2.6 MB).
- `ClientFiles/User Files/EditorDesktopLayout_SQL.lay`, `EditorDesktopLayout_PLSQL.lay`, `OriginalMainFormLayout_default.lay`
- `ClientFiles/User Files/ExplainPlancolumnDefs.xml`, `TOAD_SESSBROWFILTERS.INI`, `ToadStyles.ini`, `Workspaces.dat`, `CodeSnippets.dat`, `ToadActions.dat`
- `RuleUniverse.xml` (Code Analysis rules), `DatabaseProbe.txt` (70 health alerts), `ClientFiles/ScriptMgr/{DBA,Schema Objects}/*.sql`

---

## 2. Exact Window, Tab & Active-Tab Inventory (from `TPF0` DFM Resources)

### 2.1 Database Login Window (`TFRMLOGIN.dfm`)
- **Left Panel (`LHSPanel`)**:
  - View styles: `Grid`, `Multi-tab`, `Tabbed by User`, `Tabbed by Server`, `Tabbed by Connect Method`.
  - Saved Connection Grid Columns: `User`, `Database`, `Home`, `Last Connect`, `Mode`, `Auto Connect`, `Save Pwd`, `Favorite`, `Alias`, `Color`, `Read Only`, `Action`, `Connect Method`.
  - Bottom checkboxes: `Save passwords`, `Show favorites only`, `Show selected home only`.
  - Toolbar: `Set view style`, `Refresh`, `Edit custom fields`, `Export...`, `Import...`, `Test Connections`, `Add Login Record`, `Edit Login Record`, `Connection Bar Button Order`, `TNSPing`, `Delete Login Record`.
- **Right Panel (`pnlRight`)**:
  - Credentials: `User/Schema` (`txtUser`), `Password` (`txtPassword`).
  - **Connection Method PageControl (`pcDatabase`) — Active Tab: `TNS` (`tabTNS`)**:
    1. **`TNS`** *(Active)*: `Database` selector (`cboDatabase`) + Context menu (`Show TNSNames entry`, `Send TNSNames entry to "Direct" tab`).
    2. **`Direct`**: `Host`, `Port` (default `1521`), radio **`Service Name`** *(Checked)* vs `SID`, Service/SID input, expandable `more`: `Instance Name`, `Protocol` (`TCP` default, `TCPS`).
    3. **`LDAP`**: `LDAP Descriptor` (`cboLDAP`).
  - **Session Options**:
    - `Connect as`: `Normal` *(default)*, `SysASM`, `SysBackup`, `SysDBA`, `SysDG`, `SysKM`, `SysOper`.
    - `Color`: Per-connection UI color coding.
  - **Installed Clients (`GroupBox1`)**:
    - `Connect Using` (`cboHomes`), `...` Home Properties, `Make this the TOAD default home`.
    - Live file status indicators + editors: **`SQLNET Editor`**, **`TNSNames Editor`**, **`LDAP Editor`**.
  - **Actions & Status**: `Connect` (default), `Close`, Security indicator (`Connection is secure` / `Connection may not be secure`).

### 2.2 Main Window (`TFRMMAIN.dfm`)
- **Bars**: `Main Menu` (15 menus), `Standard` toolbar, `Connection Bar`, `Window Bar`, `Jump Search`, `Workspaces`, `Desktops`.
- **Main Menus**: `File`, `Edit`, `Search`, `Editor`, `Session`, `Database` (Editor, Schema Browser, Administer, Compare, Create [Schema/Non-Schema/Scheduler], Diagnose, Export, Import, Monitor, Optimize, Report, Spool SQL), `Debug`, `View`, `Team Coding`, `Unit Testing`, `Utilities`, `Rerun`, `Window`, `Help`, `User Profile`.

### 2.3 SQL / PL/SQL Editor (`TFORMTOADEDITOR.dfm` + `EditorDesktopLayout_*.lay`)
- **Editor Tab Modes**: `SQL`, `PL/SQL`, `Text`, `RMAN`, `Hex`.
- **Left Dock (`dsLeft`)**: `Navigator` (`dpNavigator`, visible in both SQL & PL/SQL modes).
- **Bottom Dock (`dxTabContainerDockSite1`)**:
  - **SQL Desktop Layout (`ActiveChildIndex = 1` → `Data Grid`)**:
    - Visible tabs: `Messages` (0), **`Data Grid` (1, ACTIVE)**, `Auto Trace` (2), `DBMS Output` (3), `Query Viewer` (4), `Explain Plan` (5), `Script Output` (6).
    - Hidden in SQL mode: `Breakpoints`, `Watches`, `PL/SQL Results`, `Call Stack`, `Profiler`, `Team Coding`.
  - **PL/SQL Desktop Layout (`ActiveChildIndex = 2` → `Call Stack`)**:
    - Visible tabs: `Messages` (0), `DBMS Output` (1), **`Call Stack` (2, ACTIVE)**, `Breakpoints` (3), `Watches` (4), `Profiler` (5), `PL/SQL Results` (6).
- **Auto Trace Sub-tabs (`TAUTOTRACEFRAME.dfm`)**: `Auto Trace` (Enabled checkbox + Description/Value stats grid), `SQL Trace (tkprof)` *(Active)* (Enabled + Retrieve trace file).
- **Key Shortcuts**: `F9` Execute Statement, `F5` Execute as Script, `Shift+F9` Execute Snippet, `Ctrl+E` Explain Plan, `F4` Describe Object, `F8` SQL Recall, `Ctrl+Shift+F` Format Code, `Ctrl+B` Comment / `Ctrl+Shift+B` Uncomment, `F2` Toggle Fullscreen Editor, `Ctrl+G` Goto Line, `Ctrl+T` Pick-list.

### 2.4 Schema Browser (`TFRMOBJECTS.dfm` + 55 `TFRM*OBJECT.dfm` Forms)
- **LHS Display Styles**: `Dropdown`, `Tabbed (multi line tabs)`, `Tabbed (single row of tabs)`, `Treeview`.
- **LHS Controls**: Schema dropdown (filterable by all users / object owners), Object Type selector, Quick Filter, Saved Filters, Favorites tree, Refresh All / Current / RHS, Compile Invalid Objects, Icon Legend, Back / Forward / Browse Up, Toggle RHS (`F12`).
- **Representative Object Types & Exact RHS Tabs (Active Tab in Bold)**:
  - **Tables (`TFRMTABLEOBJECT`)**: **`Columns`**, `Indexes`, `Constraints`, `Triggers`, `Data`, `Script`, `Partitioning`, `Grants`, `Synonyms`, `Stats/Size`, `Referential`, `Used By`, `Policies`, `Auditing`.
  - **Views (`TFRMVIEWOBJECT`)**: **`Columns`**, `Script`, `Data`, `Grants`, `Synonyms`, `Deps (Uses)`, `Deps (Used by)`, `Triggers`, `Constraints`, `Errors`, `Auditing`, `Policies`.
  - **Indexes (`TFRMINDEXOBJECT`)**: **`Columns`**, `Constraints`, `Partitioning`, `Usage`, `Script`.
  - **Procs / Funcs / Packages (`TFRMPROCOBJECT`)**: **`Source`**, `Arguments`, `Deps (Uses)`, `Deps (Used By)`, `Errors`, `Grants`, `Code Role Grants`, `Synonyms`, `Auditing`.
  - **Triggers (`TFRMTRIGGEROBJECT`)**: **`Source`**, `Columns`, `Errors`.
  - **Materialized Views (`TFRMSNAPOBJECT`)**: `Columns`, `Info`, **`Indexes`**, `Data`, `Grants`, `Partitioning`, `Materialized View Query`, `Script`, `Synonyms`, `Auditing`, `Deps (Uses)`, `Deps (Used By)`, `Uses Materialized View Log`.
  - **Sequences (`TFRMSEQOBJECT`)**: **`Info`**, `Grants`, `Synonyms`, `Used By`, `Script`, `Auditing`.
  - **Types (`TFRMUSERTYPEOBJECT`)**: **`Info`**, `Attributes & Methods`, `Errors`, `Spec`, `Body`, `Script`, `Deps (Uses)`, `Deps (Used By)`, `Synonyms`, `Grants`, `Auditing`.
  - **Users (`TFRMUSEROBJECT`)**: `Info`, **`Role Grants`**, `Code Role Grants`, `System Privileges`, `Object Grants`, `Objects`, `Quotas`, `Resource Groups`, `Proxies`, `Container Data Restrictions`, `Script`.
  - **Tablespaces (`TFRMSPACEOBJECT`)**: **`Datafiles`**, `Free Space`, `Fragmentation`, `Objects`, `Quotas`, `Properties`, `Script`.
  - Plus all remaining 45 object types (`Constraints`, `DB Links`, `Directories`, `Jobs`, `Scheduler Jobs`, `Queues`, `Queue Tables`, `Profiles`, `Roles`, `Recycle Bin`, `Invalid Objects`, `Segments`, `Clusters`, `Contexts`, `Credentials`, `Editions`, `Flashback Archives`, `Audit Policies`, `Unified Audit Policies`, `Redaction Policies`, `Resource Plans`, `Resource Consumer Groups`, `Schedules`, `Windows`, `Window Groups`, `Chains`, `Programs`, `Job Classes`, `Java Sources`, `Libraries`, `Dimensions`, `Refresh Groups`, `MView Logs`, `Analytic Views`, `Attribute Dimensions`, `Hierarchies`, `Zone Maps`, etc.).

### 2.5 Session Browser (`TSESSIONBROWSERFORM.dfm`)
- **Top Tabs (`PageControl3`)**: **`Sessions`** *(Active)*, `Locks` (`User` [Blocked locks / Blocking locks] / `System`), `RBS Usage`, `Waits` (**`Last 60 seconds`**, `By Session`, `By Wait`).
- **Session Detail Tabs (`PageControl1`)**: **`Session`** *(Active, Multi/Single)*, `Process` (Multi/Single), `IO` (Multi/Single), `Waits`, `Current Statement` (**`Statement`**, `Explain Plan`, `Information`), `Open Cursors` (**`Full Statement`**, `Explain Plan`, `Information`), `Access`, `Locks` (`User`/`System`), `RBS Usage`, `Long Ops`, `Statistics`.
- **Actions & Filters**: Disconnect, Kill Session, Cancel SQL, Start/Stop Trace, Quick Filter (`Oracle User`, `OS User`, `Program`, `Status`, `Machine`, `Terminal`, `Session ID`), Preset Filters (`TOAD`, `SAME USER`, `WAIT FOR LOCK`, `LAST CALL > 10 MIN`, `DUPLICATE USERNAMES`, `DUPLICATE PROGRAMS`).

### 2.6 DBA, Comparison & Utility Windows
- **Database Browser (`TDBROWSERFORM`)**: `Overview` (`Graphs`/`Grids`), **`Pluggable DBs`**, `Instance`, `Database`, `Options`, `Parameters`, `Sessions`, `Top Sessions`, `RBS Activity`, `Space Usage`, `Datafile IO`, `Redo Logs` (`Log Switch Frequency Map`, `Redo Log Manager`).
- **Tablespaces (`TFRMTABLESPACES`)**: **`Space`**, `Files`, `Objects`, `Space History`, `IO History`.
- **DB Health Check (`TDBHEALTHCHECKFORM`)**: `Checks`, `Settings`, `Schemas`, **`Report Output`**, `Diffs Since Last Run`.
- **Compare Schemas (`TCOMPARESCHEMASFORM`)**: **`Schemas`** (`One:Many`, `Many:Many`, `Many:ManySnapshots`), `Options`, `Results` (`Difference Details`, `Difference Summary`, `Sync Script`).
- **Compare Data (`TDATACOMPAREFORM`)**: **`Select Tables`** (`Tables`/`Options`), `Select Columns`, `Row by Row Method` (`Row Counts`, `Source Only`, `Target Only`, `Differences`, `Matches`, `Synchronization`), `Minus Method`.
- **Object Search (`TFORMOBJECTSEARCH`)**: `Options`, **`Results`**.
- **Export DDL (`TFORMEXPORTDDL`)**: **`Objects & Output`**, `Script Options` (20 object-type option sub-tabs).
- **Options (`TFRMOPTIONS`)**: 45 categorized option tabs covering General, Startup, Oracle, Transactions, Editor (Behavior/Display/Execution/Debugging/Code Assist/Templates/AutoReplace/Lexers), Schema Browser (LHS/RHS/Data Tab), Data Grids, Formatter, Code Analysis, Scripts, Toolbars, Shortcuts, Themes (`ToadStyles.ini`).

---

## 3. Clean-Room Rust Implementation (`voad`)
- **Language & Runtime**: 100% Rust (`tokio`, `axum`, `oracle-rs`, `rusqlite`, `sqlparser`, `serde`, `aes-gcm`, `clap`), single compiled binary with embedded desktop-grade Toad IDE UI.
- **Dual Oracle Engine**:
  1. **Real Oracle Thin Driver (`oracle-rs`)**: Native pure-Rust TNS/TTC TCP & TCPS connections for `Direct`, `TNS` (`tnsnames.ora`), and `LDAP` (`ldap.ora`) with full privilege modes (`Normal`, `SysDBA`, `SysOper`, `SysASM`, `SysBackup`, `SysDG`, `SysKM`) plus real TCP `TNSPing`.
  2. **Built-in Oracle-Compatible Local Sandbox (`ORCL_SANDBOX`)**: Immediate zero-setup working database with `HR`, `SCOTT`, `SALES`, `SYS` schemas, Oracle SQL translation (`DUAL`, `SYSDATE`, `NVL`, `DECODE`, `ROWNUM`, `DBMS_OUTPUT`, `EXPLAIN PLAN`), and live data dictionary views so every window, tab, and feature works end-to-end out of the box.
