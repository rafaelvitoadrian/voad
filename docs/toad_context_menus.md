# Toad context menus and Editor layout

The [DFM inventory](toad_context_menu_inventory.tsv) includes all 1,085 forms from the supplied Toad 14.0 archive. It lists 633 popup definitions and 3,572 static menu entries, including toolbar dropdowns. A `PopupMenu` assignment identifies 272 of those definitions as attached to a control. The inventory also records external menu references and context handlers. Where a menu is built at runtime, the DFM records the handler name and may contain no item definitions. The Toad help topics **Customize the Editor Layout**, **Popular Shortcut Keys**, **Comment Out Code Block**, and **About the Editor** give additional behavioral evidence.

| Surface | Implemented in VOAD | Remaining gaps |
| --- | --- | --- |
| Editor text | Clipboard actions, Find/Replace, Go to Line, Describe, Execute and Explain, Format, comment commands and the Desktop submenu. F10 opens this menu with keyboard focus. | Split Editor Layout, bookmarking and waypoint workflows, full refactor commands, external editor, debugger, and custom desktops. |
| Worksheet tabs | **New Tab** submenu with SQL, PL/SQL, Text, and Hex (from `TFORMTOADEDITOR.pmTabs`), close, close all, close others and rename. Closing modified worksheets prompts before discarding changes. | RMAN script tabs, Compare To, rotation, custom tab-strip placement and multiline mode. |
| Results | Resize, minimize to a right-side tab, close and restore from Desktop. Result type and scroll/selection state are scoped to the worksheet. | Arbitrary dock sites, floating panels, independently pinned panels and saved Editor desktops. |
| Data Grid | Column sorting, copy cell/row, full-value viewer, filters, export, and insert/update/delete for editable results. Shared tables also offer Copy Row. | Pivot, print, selected-range calculations, grouping, and the full grid customization menu. |
| Query Viewer | Show SQL, Show Error and Copy SQL. Existing panel actions include Cancel Query and Go to Editor. | The full Toad live tracing and query optimization menus. |
| Schema Browser | Describe, Copy Qualified Name and open a query in Editor. | Favorite folders and the full menus for each object type. |
| Login | Connect, test, edit, delete with confirmation and copy the user/database label. Login uses side-by-side panes on wide viewports and stacks them at narrower widths. | Toad-specific dialog views and Oracle Client Home options. |
| Session Browser | Existing session actions and navigation from the session and wait grids. | Print, the full grid layout menu, and edition-dependent optimization actions. |

The supplied DFM defaults and help do not identify a `Ctrl+Shift+H` action. VOAD consumes it in the focused worksheet to prevent the egui Ctrl+H deletion. Both the DFM and the Toad help map Ctrl+H to Highlight Snippet. The reference material does establish `Ctrl+R` for Find and Replace, `F10` for the focused context menu, and `F6` to move between Editor and Results.
