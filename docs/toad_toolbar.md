# Toad toolbar reference

The [toolbar inventory](toad_toolbar_inventory.tsv) covers 292 DevExpress `TdxBar` and 248 VCL `TToolBar` definitions across all 1,085 extracted Toad 14.0 DFM files. It records 2,905 declared item links or controls in display order. Where a resource exposes the information, the inventory includes the image index, group boundary, visibility, action, event handler, shortcut and dropdown.

The archive contains compiled forms and an extracted 16 × 16 image list. It identifies references such as `bbExecuteGroup → actExecute / pmExecute / ImageIndex 33`. The Pascal handler bodies, runtime plugins, user customizations and dynamically generated commands require additional evidence. The user's screenshot supplies the appearance and placement of the visible bars. The DFM records the shipped defaults of the audited version.

| Area | VOAD implementation |
| --- | --- |
| Main | Editor, Schema Browser, connection history, opening and ending a connection, ping, schema refresh, DBA tools, commit, rollback and options. |
| Workspaces | Save the active connection's open tools and editor documents as a named workspace. Restore the workspace and its selected window. Restore checks for running work and unsaved editor changes. |
| Editor file and formatting | SQL, PL/SQL, Text and Hex tabs, open files, Close Tab, Reload File, Save, Save As, Save All, formatter, case conversion, Make/Strip Code, SQL Recall and Code Analysis. |
| Editor execution | Execute Statement and Script, Explain Plan, cancellation, Query Viewer and read-only worker connections. |
| Data grids | The shared native painter draws visible rows and columns in the Editor, Schema Browser, Tablespaces, Database Browser, Object Search, comparison results, reports and Session Browser detail grids. Session Browser's tree, Login and Query Viewer retain specialized cell widgets and skip horizontally clipped cell content. |

The toolbar uses native egui controls and embedded Toad PNG assets. The bitmaps use the original transparency mask from `TFRMBITMAPS` where the source image has no alpha channel. A split button has independent focus and click targets for the primary action and the dropdown. The arrow is a painted triangle. Separators and labels follow the screenshot's compact Windows spacing. Rendered dimensions and glyph rasterization depend on OS font and scale.

Full functional parity remains open for the PL/SQL debugger and profiling toolchain, external tools and Code Tester launchers, macro recording, toolbar docking and customization, the full workspace and desktop-layout model, and actions gated by a Quest service or product module. The static inventory is an audit reference, and its inclusion does not mark an action as implemented.
