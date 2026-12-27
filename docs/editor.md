# Editor

Verify SQL reports success in the originating document’s status. A failed verification reveals Messages for that document. Starting F9 or Explain supersedes the previous verification. If you edited the SQL in the meantime, verify the revised text again.

Open **Database → Editor**. The Editor uses the native egui layout and original VOAD icons rendered in Blender. Choose **System**, **Light** or **Dark** in the menu bar to change the theme. On narrow windows, use the compact theme switch. The connection bar switches workspaces. Right-click a worksheet tab and open **New Tab** to choose SQL, PL/SQL, Text, or Hex. Each Editor document has its own text, results, selection, and pending job. Drag the divider to resize Results. The title bar minimizes Results to a right-side tab or closes the pane. Click the right-side tab or use **Editor → Desktop** to reopen it. Closing or minimizing Results preserves fetched rows and the pending job.

On short windows, the top and bottom Data Grid layouts reserve room for both the worksheet and the result. Expanding the window restores the preferred panel height. Open **⌄** to filter tabs, use the arrow keys to move and press Enter to switch. Escape closes the menu first.

**If Oracle reports “Transaction outcome unknown”**, disconnect the affected session, reconnect and verify the change in the database before submitting it again. A lost reply can hide a successful commit. VOAD blocks further statements, Commit and Rollback on that connection. It never resends a write automatically. DDL, PL/SQL and locking reads are tracked conservatively until explicit Commit or Rollback. A separate read session cannot resolve a transaction on the original session.

| Action | Workflow |
| --- | --- |
| F9 | Execute the selected text or the statement at the caret. Type the bind values if the Variables dialog opens. |
| Ctrl+Enter or Shift+F9 | Execute SQL at the caret, including selected or embedded SQL in a PL/SQL block. |
| F5 | Run a script in sequence. Script Output shows output, source-line errors, per-statement grids and variables. |
| Ctrl+E | Generate an Oracle Explain Plan. |
| Ctrl+T, Ctrl+Period or Ctrl+Space | Open Code Insight. Ctrl+Shift+T bypasses aliases in the active statement. Tab extends the common prefix if possible, Enter or double-click inserts, and Escape dismisses. |
| Ctrl+H | Highlight the SQL snippet at the caret. |
| Ctrl+Shift+F | Format the highlighted SQL or the entire worksheet when there is no selection. Undo restores the prior text and selection. |
| Alt+Up / Alt+Down | Browse SQL Recall, then return to the draft. |
| Ctrl+D | Open Quick Describe. |
| Ctrl+Shift+0–9 / Ctrl+0–9 | Toggle or jump to a worksheet bookmark. |
| F4 / F8 | Describe the object at the caret / open SQL Recall. |
| F2 / Shift+F2 | Toggle the full statement pane / full result pane. |
| F6 | Move focus between the statement editor and Results. |
| Ctrl+Alt+Page Up / Page Down | Select the previous or next Results tab. |
| F10 | Open the context menu for the focused SQL editor or data grid. |
| Ctrl+F / Ctrl+R / F3 / Shift+F3 | Find, Find and Replace, next match, previous match. |
| Ctrl+B / Ctrl+Shift+B | Comment or uncomment the selected lines. |
| Ctrl+M / Ctrl+P | Make or Strip Code Statement. |
| Ctrl+S / Ctrl+Shift+S | Save or Save As. Use **Editor → Save Named SQL** to add an entry to SQL Recall. |
| Ctrl+Tab / Ctrl+Shift+Tab | Move to the next or previous worksheet in the current connection. |
| Ctrl+N | Open another SQL Editor document. Use the adjacent type menu for PL/SQL, Text and Hex. |

## Results and diagnostics in v1.4.21

An ordinary F9 SELECT opens **Data Grid** in the originating worksheet when the first batch arrives, even for a grid with headers and no rows. A hidden or minimized panel reopens. The Editor exits F2 mode. A visible Query Viewer can remain selected to monitor execution. Selecting a different tab during a fetch keeps that choice when the last batch arrives.

To put the grid on the right while keeping errors below the SQL, select **Data Grid → Desktop → Dock Data Grid tab → Right**. Use **Desktop → Dock Results** to move the whole group. These settings switch the position of one result area. A saved workspace retains the dock preferences.

When a connection drops before the first result, **Messages → Errors → Connection** shows the full warning. Text wraps to the available width. A connection failure has no SQL line marker. If the transaction outcome is unknown, reconnect and check the affected data before deciding whether to repeat the statement. A failure after a partial page stays under **Fetch** with the row count.

An execution failure opens **Messages → Errors**. Double-click **Execution** or the message to return to the statement when a source location is available. VOAD converts Oracle parse offsets from UTF-8 bytes into worksheet positions, including partial selections. If the driver supplies no valid parse position, the marker points to the first SQL token after comments. Editing the source clears its link. Successful F9 timing appears in the status area.

The foreground progress dialog blocks conflicting input until the job ends. Use **Stop** to request cancellation. For threaded reads choose **Editor → Escape during threaded query** to select **Prompt**, **Always cancel** or **Never cancel**. A locking SELECT stays on the workspace connection. A cancellation request does not roll back your transaction.

If another session holds a row lock, Oracle may defer Stop until the lock is released. **Cancel pending** means the server outcome is unknown. A statement that finishes after Stop may have changed data. Inspect the affected rows and transaction before choosing Commit or Rollback. VOAD does not retry that write.

If an active Editor call has not returned 15 seconds after Stop, VOAD closes its local connection. This also covers fetching the next page and checking the session after an interrupt. An ordinary query without a Stop request has no such limit. A top-level COMMIT or ROLLBACK has its own 60-second confirmation limit once the call starts. This includes automatic commit after Editor DML and the transaction requested by WHENEVER SQLERROR EXIT. Time waiting in a queue is separate.

**Transaction outcome unknown** means Oracle may have saved your changes. Disconnect, reconnect and check the affected data before deciding whether to retry. The interrupted session rejects further transaction commands. Closing a local connection does not confirm that a server operation stopped or rolled back.

Progress appears in the status bar so the worksheet tabs and SQL stay in place. The foreground dialog still receives Stop and Escape while the statement runs.

## Fetch and cancellation

When the next batch fails, **Messages → Errors → Fetch** shows the number of rows received and the original error. A fetch error does not point at a syntax position. **Data Grid** retains the received rows with a **Partial** label. These rows are read-only. A stopped fetch also shows **Partial** without creating an execution error. A fresh run replaces this state.

In **Script Output**, use **⌄** to find Output, Errors, Grids or Environment. Each grid identifies its source line. A partial grid stays separate from later SELECTs. F5 and batch execution stop on connection loss, even if the script normally continues on SQL errors. A failed exit Commit or Rollback is reported with the original error. Confirm the effect on another connection before retrying.

In ORCL_SANDBOX the Editor streams regular SQLite SELECT results in batches of up to 500 rows. Stop interrupts a running aggregate as well as a fetch. Cancelling a queued read leaves the current owner of the connection alone. Threaded reads of a file-backed sandbox use separate read-only connections and see committed data. Virtual Oracle views and writes keep their existing execution paths.

The Data Grid draws rows and columns within the viewport. The header and row selector remain visible as you scroll. SQL `NULL` is shown in muted italics. An empty string has a blank cell. Click a header to sort, drag its edge to resize, or double-click the edge to fit a sample of loaded data. Use the arrow keys and Page Up/Down to select cells, and Ctrl+Home/End to reach the first or last loaded cell. Double-click a cell to see the full value. Right-click a cell to copy it, copy its row, inspect the full value, filter, export the dataset or edit an editable row. Right-click a column header to sort or clear the sort.

F9 starts a forward-only Oracle cursor. The grid appends batches until Oracle reports the end of the cursor. Rows become available as they arrive. The grid exposes the first-result time and the number fetched, and Query Viewer records the elapsed job time. Use the grid navigators, header sort, filter, resizable columns, horizontal scrollbar, and double-click viewer. The export menu provides CSV, JSON and INSERT output. Run `EDIT table` to open a single Oracle table with its ROWID and enable insert, update and delete. Review edits in the Post/Revert dialog.

Open **Query Viewer** to see the status, database, start and stop times, duration, SQL, errors, and processed rows. **Cancel Query** sends an Oracle interrupt. During an in-flight call, **Cancel pending** persists until Oracle responds or the Stop deadline closes the connection. Already fetched rows remain visible. Use **Editor → Execute read queries in threads** for separate read-only Oracle sessions. DML and scripts use the workspace connection, and each background read has its own Oracle snapshot. Metadata completion uses another session so browsing schema suggestions can continue while a query runs.

**Trace** can gather session statistics from Oracle dynamic performance views when accessible. Enable **DBMS Output** before executing PL/SQL to retrieve the session buffer after the statement. Script controls include `@file`, `DEFINE`, `UNDEFINE`, `ACCEPT`, `PROMPT`, `SET ECHO`, `SET SERVEROUTPUT`, `SET AUTOCOMMIT`, `WHENEVER SQLERROR`, and `SPOOL`.

## Verification

Ctrl+F / Ctrl+R opens the native Find/Replace dialog. Choose **Selected text** to restrict search and replacement to the selection captured when opening the dialog. **Use current selection** captures it again. Other document edits invalidate the scope and disable replacement until it is selected again; switching to Global explicitly searches the whole worksheet. Replacement text is literal, and Replace/Replace All support Undo/Redo. The remaining Toad dialog options and macros are tracked in [the remaining gaps](toad_remaining_gaps.md).

```shell
cargo test
cargo clippy --all-targets
cargo check --target x86_64-pc-windows-gnu
cargo test oracle_ -- --ignored --test-threads=1 --nocapture
```

Set the Oracle XE fixture variables from MEMORY.md before the last command. The Editor tests cover results across multiple Oracle fetches and network packets, CLOB text, typed binds, catalog completion, actual Oracle cancellation with transaction preservation, cancellation between batches, DBMS output, script errors and read-only worker sessions.

## Toad parity gaps

See the [Toad Editor and Session Browser audit](toad-editor-session-audit.md) and the [Editor shortcut scenarios](toad_editor_shortcuts.md).

The native formatter covers common Oracle DML, including nested SELECT statements, CASE, joins, hints and quoted literals. Format Case Only leaves whitespace intact. Full QPS profile/layout compatibility, refactoring, external TSR/SQL*Plus and the remaining SQL*Plus commands are open. See [workflow verification](workflow-parity.md) for the PL/SQL debugger and RMAN coverage.

Version 1.4.15 adds native named formatter profiles through **Formatter Options** in the Format dropdown or **Options → Formatter**. Edit a draft, inspect the preview, then Apply/OK to activate it; Cancel restores the last applied settings. Profiles can be created, renamed, deleted, and loaded/saved as VOAD JSON files. Case, indentation, tabs, THEN placement, blank lines and SQL projection width affect both Editor formatting and Session Browser Current Statement. Nested PL/SQL blocks, routines, conditionals, loops, CASE, exception handlers and embedded SQL have native layout support. Full QPS 5.439 settings, native profile compatibility and identical output remain unproven; see [the formatter audit](toad_formatter_qps_audit.md).
