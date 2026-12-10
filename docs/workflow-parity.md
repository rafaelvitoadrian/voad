# Workflow parity verification

The Toad 14 DFM inventory establishes form and menu structure. Relevant forms include `TCOMPARESCHEMASFORM`, `TDATACOMPAREFORM`, `TFMQUERYBUILDER`, `TFORMERD`, `TFORMTOADAPPDESIGNER`, `TTEAMCODINGFRAME`, `TFORMTOADEDITOR` and `TSESSIONBROWSERFORM`. Runtime evidence here comes from VOAD and a disposable Oracle XE fixture.

| Workflow | Positive scenario | Negative scenario |
| --- | --- | --- |
| Compare Data and Export DDL | Compare 241 rows with a one-value difference after row 200. Verify full counts, the changed value, and selected-table DDL. | Reject incompatible columns, duplicate comparison keys, and a requested DDL object that does not exist. Without a common primary key, compare entire row values as a multiset. |
| Compare Schemas | Count equal definitions after normalizing each owner qualifier. Show source-only, target-only and changed definitions. | Propagate catalog and metadata errors. Other owners require dictionary and metadata rights. |
| Automation and tests | Run selected health or DDL actions. Read both pass and failure from a utPLSQL JUnit suite. | Report an unavailable suite or malformed JUnit results as errors. The SQL assertion must return one numeric cell with 1 or 0. |
| Team Coding | Use two Oracle sessions to confirm that only the checkout owner can verify the lock. Commit object DDL and inspect its Git history. | Reject conflicting checkouts and unchanged revisions. Git errors leave the checkout available to retry or release. |
| Editor | Toggle split and render both panes. Parse DELETE through Oracle, then confirm the row count is unchanged. Break on line 4 of a debug-compiled procedure and Step Over to line 5. | Refuse DDL verification because Oracle executes DDL during parse. Find a nested alias without leaking a sibling alias. |
| Query Builder and Diagram | Generate and execute a query joined using the catalog FK. Switch diagram schema and inspect its keys in both themes. | Reject joins with no condition, except CROSS JOIN. Empty table filters display no cards. |
| CSV and Grid | Parse embedded delimiters, doubled quotes and multiline fields. Preview filtered rows, pivot counts, and inspect a selected range. | Reject mismatched row width, duplicate headers and incomplete quotes. Reject an overly wide pivot until the data is filtered. |

Oracle Compare materializes both tables and reads them in separate queries. It reports differences for review. Schema comparison and DDL export cover common schema object types. Query Builder and ER Diagram load tables and relationships within the selected schema. The builder generates joins using explicit conditions or the corresponding catalog foreign keys.

Team Coding uses Oracle `DBMS_LOCK` with the checkout tied to the Oracle session. It needs `EXECUTE` on `DBMS_LOCK` and Git on PATH. Check-in records the current database DDL on the local repository's `voad-team-coding` branch. Git synchronization uses the repository's regular Git workflow.

The debugger uses two Oracle sessions and needs the Oracle debugging privileges for the connected user and program unit. Compile stored program units with debug information to use their line breakpoints. RMAN uses a local client on PATH and the named `ORACLE_SID` with OS authentication. The Oracle SQL Tuning Advisor action requires Oracle Tuning Pack and the ADVISOR privilege. The application checks CONTROL_MANAGEMENT_PACK_ACCESS before creating a tuning task. The XE fixture verified the disabled-pack response. A report and cleanup on a licensed instance still require verification.

The Editor and Session Browser offer Quest SQL Optimizer handoff with clipboard and SQL file import. Set the installed executable in Options. A configured launcher can receive the file path when it supports that argument. VOAD supplies the statement text without connection credentials. The SQL handoff and file overwrite guard are covered by tests. Native Quest execution requires the Windows optimizer installation.

RMAN was tested against disposable XE with LIST INCARNATION and an invalid command. Print Preview was submitted through the actual Linux lp client to a local CUPS print queue, whose backend captured the report. A physical printer and the Windows print path were outside this fixture.

Schema Browser offers a catalog action for all 55 object categories, plus category-specific controls including source compilation, index rebuild, trigger state, grants, arguments, partitions, job runs, and package tests. Specialized Toad administration dialogs still differ in coverage.
