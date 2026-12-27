# Session Browser

Drag the horizontal divider in Locks, the Locks detail tab or Waits. Each keeps its own position. Use the arrow keys with the divider focused, or press Home or double-click to reset it. When height is limited, choose a tab to switch sections. Enlarging the window restores both sections.

[Long Ops progress, refresh intervals and Current Statement in v1.4.35](voad_1_4_35.md)

Connect to Oracle and choose **Database → Monitor → Session Browser**. Open a second connection to see its independent set of window tabs and session selections. The title bar shows the selected connection and window name.

## Oracle 11g

In an 11g non-CDB, VOAD uses container 0 alongside the instance, SID and serial number. Newer databases supply their own container IDs. Each grid reads one Oracle cursor up to the page's row limit. On 11g, Open Cursors matches the parent address, SQL ID and instance to look up the SQL text. An aged-out cursor can show just the short text.

**Cancel SQL** for another session is unavailable on 11g. VOAD reports the limitation and leaves that session alone. **Stop** in the Editor interrupts the current operation on its own connection. If the network fails to carry the interrupt, check the transaction and locks before retrying. Closing a refresh in Session Browser only discards its pending result.

## Layout and refresh

On a short window, open **Options** for refresh, detail fetching and RAC settings. With **Details → Dock below**, drag the horizontal divider to adjust the list and detail heights. Both panes retain space at 680 × 480. The compact **Current Statement** view puts **SQL actions** beside the statement tabs. Widen or expand the window to expose more actions directly.

New profiles place the session list on the left. Use **Details → Dock left**, **Dock right** or **Dock below** to move the details. Drag the divider or double-click it to reset the current orientation. **Reset split** resets both orientations and both internal dividers. On short windows a side dock leaves more room for the selected SQL.

In **Sessions → Open Cursors**, select a cursor and drag the divider above **Full Statement**. In **Sessions → Waits**, drag between **Current Waits** and **Total Waits**. Each divider keeps its own ratio. Double-click to reset just that divider. If the detail pane is too short, switch between **Cursors** and **SQL**, or between the two wait tables. A cursor selection opens SQL in the short layout. If a refresh loses the selected session or SQL ID, select another cursor.

**Current Statement** keeps statement tabs below the text. **Open Cursors** places them above it. Use the arrow to search for Explain Plan or Information when the width is limited. The same SQL ID can have multiple child cursors in a session. Selecting a specific child by address still needs verification.

Open **…** next to the detail tabs. Edit labels in **New name**, use **First**, **Up**, **Down** or **Last**, and uncheck **Show** to hide a tab. At least one tab must remain visible. **OK** applies the draft. **Cancel** or Escape discards it. If the active tab becomes hidden, the first visible tab takes its place. On narrow panels use the arrow menu for hidden tabs and **SQL actions** for statement tools.

Use **⌄** to filter the main pages or details by name. Press ↑ or ↓ to select a match and Enter to open it. In **Configure Detail Tabs**, click an original name. Ctrl+↑ and Ctrl+↓ move the selected row one place. Ctrl+T and Ctrl+B move it to the first or last position. **Only Session** keeps just the Session page visible. **Show all** restores visibility without changing labels or order. The active tab appears in bold. Moving a row selects it for the next move and scrolls it into view.

While a monitor read is pending, pressing F5 again with the same request reuses the in-flight refresh. A changed filter or page starts a new request. F6 keeps the last successful statement visible for the same target with **Refreshing…** in place of the actions. Selecting a different session clears the previous SQL. The divider can still be dragged while Oracle responds.

Stopping a refresh invalidates pending read results. A read can finish on the server. **Cancel SQL** targets a selected Oracle session and requires the appropriate privileges.

| View | Workflow |
| --- | --- |
| Sessions | Group rows, expand the program tree and parallel query groups, select multiple sessions with Ctrl, configure the visible columns and search the Oracle session list. Save and test custom filters, or apply the built-in presets. |
| Locks | Switch between user and system locks. Filter by blocking or blocked locks, inspect both ends of a lock wait, and jump back to its session. |
| RBS Usage | Inspect active transactions and undo usage, then select a transaction row to jump to the owning session. |
| Waits | Inspect recent changes in system wait counters, group cumulative waits by session or event, hide idle events and change time units. |
| Session details | Session, Process, IO, Waits, Current Statement, Open Cursors, Access, Locks, RBS Usage, Long Ops and Statistics. Use F6 to refresh details and F5 to refresh the browser. Use the detail configuration to reorder and hide tabs. |
| SQL inspection | Read and format full SQL with the Editor formatter. Copy follows the display setting. Load in Editor retains the database text. View the cached cursor plan, request an estimated plan, or inspect total and per-execution metrics. |
| Session actions | Kill immediately, disconnect immediately or after a transaction, cancel the current SQL, or change SQL tracing settings. Review each target in the batch confirmation and inspect per-session outcomes. |

## Verification

```shell
cargo test
cargo clippy --all-targets
cargo check --target x86_64-pc-windows-gnu
cargo test oracle_ -- --ignored --test-threads=1 --nocapture
```

The last command uses the disposable Oracle fixture in [MEMORY.md](../MEMORY.md). The Session Browser integration test creates a real row-lock wait, checks both session identities and the object, inspects the SQL, rejects stale identity and SQL ID, and verifies targeted cancellation on XE 21c while the blocking transaction still holds its lock. On XE 11g the waiter remains blocked until its owner is unblocked by rollback. Run `cargo test oracle_session_browser_cursor_boundaries -- --ignored --nocapture` to check row limits, LONG values, error recovery and all presets. It also exercises details, Oracle trace and session termination. The focused integration test is `cargo test oracle_session_browser_blocker_waiter_flow -- --ignored --nocapture`.

To log activity during a manual test, start the application with `RUST_LOG=voad=info cargo run -- --portable 2>&1 | tee voad-session-browser.log`. Entries include login outcomes, refresh duration, row count, unavailable views and action results. Passwords and SQL statement text are excluded from these events. Oracle privilege and view errors are shown in the interface.

## Differences from Toad 14

Voad uses Oracle's `DBMS_MONITOR` tracing and provides CSV export and Print Preview. Quest SQL Optimizer is available through the file and clipboard handoff. The SQL Tuning Advisor requires the Oracle Tuning Pack and suitable privileges. The SGA button shows SQL Information. See the [Editor and Session Browser audit](toad-editor-session-audit.md) for the remaining differences. The last-minute wait view measures differences between Oracle counter samples. Actual execution plans, remote administrative actions, and each grid's available metadata depend on the Oracle instance, container, and grants. The integration fixture is single-instance XE with both `V$` and `GV$` query paths.
