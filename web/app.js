/* Voad — Rust Oracle Database IDE (Toad for Oracle 14.0 Clean-Room UI) */
const state = {
  options: null,
  savedConnections: [],
  tnsEntries: [],
  networkStatus: null,
  sessions: [],
  activeSessionId: null,
  windows: [],
  activeWindowId: null,
  selectedLoginId: null,
  loginMethod: 'tns',
  loginViewStyle: 'grid',
  loginGroupFilter: 'ALL',
  editorCounter: 0,
};

// -------------------- API Helpers --------------------
async function api(url, opts = {}) {
  const res = await fetch(url, {
    headers: { 'Content-Type': 'application/json', ...(opts.headers || {}) },
    ...opts,
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(data.error || `HTTP ${res.status}`);
  return data;
}

function toast(msg, kind = 'info') {
  const c = document.getElementById('toast-container');
  const el = document.createElement('div');
  el.className = `toast ${kind}`;
  el.textContent = msg;
  c.appendChild(el);
  setTimeout(() => el.remove(), 3800);
}

function esc(s) {
  if (s === null || s === undefined) return '';
  return String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

function activeSession() {
  return state.sessions.find(s => s.session_id === state.activeSessionId) || null;
}

function requireSession() {
  const s = activeSession();
  if (!s) {
    toast('No active Oracle connection. Opening Database Login...', 'err');
    openLoginModal();
    return null;
  }
  return s;
}

// -------------------- Main Menu Definition (TFRMMAIN.dfm) --------------------
const MENUS = [
  {
    label: 'File', items: [
      { label: 'New Connection...', shortcut: 'Ctrl+N', action: () => openLoginModal() },
      { label: 'Load SQL File into Editor...', action: () => loadSqlFile() },
      { label: 'Save Editor to .sql File', shortcut: 'Ctrl+S', action: () => saveEditorFile() },
      { divider: true },
      { label: 'Save Workspace Layout...', action: () => saveWorkspacePrompt() },
      { label: 'Load Workspace Layout...', action: () => openWorkspacesModal() },
      { divider: true },
      { label: 'Run Script Manager...', action: () => openWindow('script-manager') },
      { label: 'Export DDL / Schema Script...', action: () => openWindow('export-ddl') },
    ]
  },
  {
    label: 'Edit', items: [
      { label: 'Find & Replace in Editor...', shortcut: 'Ctrl+F', action: () => openFindReplaceModal() },
      { label: 'Goto Line...', shortcut: 'Ctrl+G', action: () => gotoLinePrompt() },
      { label: 'Pick-list Code Completion...', shortcut: 'Ctrl+Space', action: () => openAutocompleteModal() },
      { divider: true },
      { label: 'Format Code', shortcut: 'Ctrl+Shift+F', action: () => editorOp('format') },
      { label: 'Format Case Only', action: () => editorOp('format_case') },
      { label: 'Upper Case', action: () => editorOp('upper') },
      { label: 'Lower Case', action: () => editorOp('lower') },
      { label: 'Initial Caps', action: () => editorOp('initcap') },
      { divider: true },
      { label: 'Comment Block', shortcut: 'Ctrl+B', action: () => editorOp('comment') },
      { label: 'Uncomment Block', shortcut: 'Ctrl+Shift+B', action: () => editorOp('uncomment') },
      { label: 'Toggle Fullscreen Editor', shortcut: 'F2', action: () => editorOp('fullscreen') },
      { label: 'Describe Object at Cursor', shortcut: 'F4', action: () => describeAtCursor() },
    ]
  },
  {
    label: 'Search', items: [
      { label: 'Jump Search...', shortcut: 'Ctrl+J', action: () => document.getElementById('jump-search').focus() },
      { label: 'Object Search (Objects, Columns, Source)...', action: () => openWindow('object-search') },
      { label: 'Sensitive Data Protection (PII Search)...', action: () => openWindow('governance', { tab: 'pii' }) },
      { label: 'Data Duplicates Finder...', action: () => openWindow('diff-dups', { tab: 'dups' }) },
      { label: 'SQL Recall (History & Named)...', shortcut: 'F8', action: () => openSqlRecallModal() },
    ]
  },
  {
    label: 'Editor', items: [
      { label: 'New SQL Editor Window', action: () => openWindow('editor', { forceNew: true, mode: 'SQL' }) },
      { label: 'New PL/SQL Editor Window', action: () => openWindow('editor', { forceNew: true, mode: 'PLSQL' }) },
      { divider: true },
      { label: 'Execute Statement', shortcut: 'F9', action: () => editorExec('statement') },
      { label: 'Execute as Script', shortcut: 'F5', action: () => editorExec('script') },
      { label: 'Explain Plan Current SQL', shortcut: 'Ctrl+E', action: () => editorExec('explain') },
      { label: 'Run Code Analysis', action: () => editorExec('analyze') },
      { divider: true },
      { label: 'Make Code Statement (Rust/Java/Python/PLSQL)', action: () => openMakeCodeModal() },
      { label: 'Strip Code Statement', action: () => editorOp('strip_code') },
      { label: 'Add to Saved SQL (Named Recall)', action: () => saveCurrentSqlNamed() },
    ]
  },
  {
    label: 'Session', items: [
      { label: 'New Connection...', action: () => openLoginModal() },
      { label: 'Test Active Connection (Ping)', action: () => pingActiveSession() },
      { label: 'End Active Connection', action: () => disconnectActive() },
      { label: 'End All Connections', action: () => disconnectAll() },
      { divider: true },
      { label: 'Commit', shortcut: 'F11', action: () => doCommit() },
      { label: 'Rollback', shortcut: 'F12', action: () => doRollback() },
    ]
  },
  {
    label: 'Database', items: [
      { label: 'Editor', action: () => openWindow('editor') },
      { label: 'Schema Browser (55 Object Types)', action: () => openWindow('schema-browser') },
      { group: 'Create' },
      { label: 'Create Object Wizard (Table, View, User, Sequence, Job...)', action: () => openWindow('create-object') },
      { group: 'Administer' },
      { label: 'Tablespaces', action: () => openWindow('tablespaces') },
      { label: 'ASM Manager & NLS Parameters', action: () => openWindow('diagnose-suite', { tab: 'asm' }) },
      { label: 'Users (Schema Browser)', action: () => openWindow('schema-browser', { objectType: 'USERS' }) },
      { group: 'Compare' },
      { label: 'Compare Schemas', action: () => openWindow('compare-schemas') },
      { label: 'Compare Data', action: () => openWindow('compare-data') },
      { label: 'Compare Files / Diff & Data Duplicates', action: () => openWindow('diff-dups') },
      { group: 'Diagnose, Monitor & Optimize' },
      { label: 'Session Browser', action: () => openWindow('session-browser') },
      { label: 'Database Browser', action: () => openWindow('database-browser') },
      { label: 'SGA Trace, Alert Log, Log Switch Map & AWR', action: () => openWindow('diagnose-suite') },
      { label: 'DB Health Check', action: () => openWindow('health-check') },
      { group: 'Import & Export' },
      { label: 'Import Table Data & Generate Synthetic Data', action: () => openWindow('import-gen') },
      { label: 'Export DDL / Generate Schema Script', action: () => openWindow('export-ddl') },
      { group: 'Report & Modeling' },
      { label: 'Visual Query Builder', action: () => openWindow('query-builder') },
      { label: 'ER Diagram & Master-Detail Browser', action: () => openWindow('er-diagram') },
      { label: 'HTML Schema Doc Generator & PII Audit', action: () => openWindow('governance') },
      { group: 'Spool SQL' },
      { label: 'Spool SQL to Screen', action: () => openWindow('spool-sql') },
    ]
  },
  {
    label: 'Team Coding', items: [
      { label: 'Team Coding Manager (Check-Out / Check-In / Revisions)', action: () => openWindow('team-coding') },
      { label: 'Compare Object / File Revisions', action: () => openWindow('diff-dups', { tab: 'diff' }) },
    ]
  },
  {
    label: 'Unit Testing', items: [
      { label: 'utPLSQL Unit Test Manager & Suite Runner', action: () => openWindow('unit-testing') },
    ]
  },
  {
    label: 'Debug', items: [
      { label: 'Switch to PL/SQL Debug Desktop', action: () => switchEditorDesktop('PLSQL') },
      { label: 'Switch to SQL Desktop', action: () => switchEditorDesktop('SQL') },
      { label: 'PL/SQL Profiler Breakdown', action: () => openWindow('diagnose-suite', { tab: 'profiler' }) },
      { divider: true },
      { label: 'Toggle Breakpoint on Current Line', action: () => toggleEditorBreakpoint() },
      { label: 'Add Watch Expression...', action: () => addEditorWatch() },
    ]
  },
  {
    label: 'Utilities', items: [
      { label: 'Automation Designer (Batch DBA Pipelines)', action: () => openWindow('automation') },
      { label: 'Compare Files / Side-by-Side Diff', action: () => openWindow('diff-dups', { tab: 'diff' }) },
      { divider: true },
      { label: 'TNSNames Editor', action: () => openWindow('tns-editor', { file: 'tnsnames' }) },
      { label: 'SQLNET Editor', action: () => openWindow('tns-editor', { file: 'sqlnet' }) },
      { label: 'LDAP Editor', action: () => openWindow('tns-editor', { file: 'ldap' }) },
      { divider: true },
      { label: 'Script Manager (DBA & Schema)', action: () => openWindow('script-manager') },
      { label: 'Toad Options...', action: () => openWindow('options') },
    ]
  },
  {
    label: 'Window', items: [
      { label: 'Save Workspace...', action: () => saveWorkspacePrompt() },
      { label: 'Load Workspace...', action: () => openWorkspacesModal() },
      { divider: true },
      { label: 'Close Active Window', action: () => state.activeWindowId && closeWindow(state.activeWindowId) },
      { label: 'Close All Windows', action: () => { state.windows = []; state.activeWindowId = null; renderWindows(); } },
    ]
  },
  {
    label: 'Help', items: [
      { label: 'Keyboard Shortcuts Reference', action: () => openShortcutsModal() },
      { label: 'About Voad v1.0.0 (Rust Oracle IDE)', action: () => openAboutModal() },
    ]
  }
];

function renderMenubar() {
  const nav = document.getElementById('main-menus');
  nav.innerHTML = '';
  MENUS.forEach(m => {
    const root = document.createElement('div');
    root.className = 'menu-root';
    const btn = document.createElement('button');
    btn.className = 'menu-trigger';
    btn.textContent = m.label;
    const dd = document.createElement('div');
    dd.className = 'menu-dropdown hidden';
    m.items.forEach(it => {
      if (it.divider) {
        const d = document.createElement('div');
        d.className = 'menu-divider';
        dd.appendChild(d);
      } else if (it.group) {
        const g = document.createElement('div');
        g.className = 'menu-group-label';
        g.textContent = it.group;
        dd.appendChild(g);
      } else {
        const row = document.createElement('div');
        row.className = 'menu-entry';
        row.innerHTML = `<span>${esc(it.label)}</span>${it.shortcut ? `<span class="shortcut">${esc(it.shortcut)}</span>` : ''}`;
        row.onclick = (e) => {
          e.stopPropagation();
          closeAllMenus();
          it.action();
        };
        dd.appendChild(row);
      }
    });
    btn.onclick = (e) => {
      e.stopPropagation();
      const wasOpen = root.classList.contains('open');
      closeAllMenus();
      if (!wasOpen) {
        root.classList.add('open');
        dd.classList.remove('hidden');
      }
    };
    root.appendChild(btn);
    root.appendChild(dd);
    nav.appendChild(root);
  });
  document.addEventListener('click', closeAllMenus);
}

function closeAllMenus() {
  document.querySelectorAll('.menu-root.open').forEach(el => {
    el.classList.remove('open');
    el.querySelector('.menu-dropdown')?.classList.add('hidden');
  });
}

// -------------------- Jump Search (Ctrl+J) --------------------
function setupJumpSearch() {
  const input = document.getElementById('jump-search');
  const dd = document.getElementById('jump-results');
  const catalog = [
    { label: 'Database Login / New Connection', cat: 'Session', run: () => openLoginModal() },
    { label: 'SQL / PLSQL Editor', cat: 'Editor', run: () => openWindow('editor') },
    { label: 'Schema Browser (55 Object Types)', cat: 'Database', run: () => openWindow('schema-browser') },
    { label: 'Visual Query Builder (ANSI SQL Modeler)', cat: 'Report', run: () => openWindow('query-builder') },
    { label: 'ER Diagram & Master-Detail Browser', cat: 'Report', run: () => openWindow('er-diagram') },
    { label: 'Create Object Wizard (Table, View, User, Sequence, Job)', cat: 'Create', run: () => openWindow('create-object') },
    { label: 'Import Table Data & Generate Synthetic Data', cat: 'Import', run: () => openWindow('import-gen') },
    { label: 'Team Coding Manager (Check-Out / Check-In / Revisions)', cat: 'Team Coding', run: () => openWindow('team-coding') },
    { label: 'utPLSQL Unit Test Manager & Runner', cat: 'Unit Testing', run: () => openWindow('unit-testing') },
    { label: 'Automation Designer (Batch Pipelines)', cat: 'Utilities', run: () => openWindow('automation') },
    { label: 'SGA Trace, Alert Log, Log Switch Map, ASM, NLS & AWR', cat: 'Diagnose', run: () => openWindow('diagnose-suite') },
    { label: 'HTML Schema Doc Generator & Sensitive Data PII Search', cat: 'Report', run: () => openWindow('governance') },
    { label: 'Compare Files / Diff & Data Duplicates Finder', cat: 'Compare', run: () => openWindow('diff-dups') },
    { label: 'Session Browser (Locks, Waits, Long Ops)', cat: 'Monitor', run: () => openWindow('session-browser') },
    { label: 'Database Browser (PDBs, Instance, Parameters, Redo)', cat: 'Monitor', run: () => openWindow('database-browser') },
    { label: 'Tablespaces (Space, Files, Objects, IO History)', cat: 'Administer', run: () => openWindow('tablespaces') },
    { label: 'DB Health Check & Database Probe', cat: 'Diagnose', run: () => openWindow('health-check') },
    { label: 'Compare Schemas (Sync Script)', cat: 'Compare', run: () => openWindow('compare-schemas') },
    { label: 'Compare Data (Row by Row)', cat: 'Compare', run: () => openWindow('compare-data') },
    { label: 'Object Search (Objects, Columns, Source)', cat: 'Search', run: () => openWindow('object-search') },
    { label: 'Export DDL / Generate Schema Script', cat: 'Export', run: () => openWindow('export-ddl') },
    { label: 'TNSNames / SQLNET / LDAP Editor & TNSPing', cat: 'Utilities', run: () => openWindow('tns-editor') },
    { label: 'SQL Recall (F8)', cat: 'Editor', run: () => openSqlRecallModal() },
    { label: 'Spool SQL to Screen', cat: 'Spool SQL', run: () => openWindow('spool-sql') },
    { label: 'Script Manager (DBA & Schema Scripts)', cat: 'Utilities', run: () => openWindow('script-manager') },
    { label: 'Toad Options & Themes', cat: 'View', run: () => openWindow('options') },
  ];

  input.addEventListener('input', () => {
    const q = input.value.trim().toLowerCase();
    if (!q) { dd.classList.add('hidden'); return; }
    const hits = catalog.filter(c => c.label.toLowerCase().includes(q) || c.cat.toLowerCase().includes(q));
    dd.innerHTML = hits.length
      ? hits.map((h, i) => `<div class="jump-item" data-idx="${i}"><span>${esc(h.label)}</span><span class="jump-cat">${esc(h.cat)}</span></div>`).join('')
      : '<div class="jump-item"><span>No matching feature</span></div>';
    dd.classList.remove('hidden');
    dd.querySelectorAll('.jump-item[data-idx]').forEach(el => {
      el.onclick = () => {
        hits[Number(el.dataset.idx)].run();
        input.value = '';
        dd.classList.add('hidden');
      };
    });
  });
  input.addEventListener('blur', () => setTimeout(() => dd.classList.add('hidden'), 180));
}

// -------------------- TfrmLogin Modal --------------------
async function openLoginModal() {
  document.getElementById('login-modal').classList.remove('hidden');
  await refreshLoginData();
}

function closeLoginModal() {
  document.getElementById('login-modal').classList.add('hidden');
}

async function refreshLoginData() {
  try {
    const [cRes, tRes, nRes] = await Promise.all([
      api('/api/connections'),
      api('/api/network/tns'),
      api('/api/network/status'),
    ]);
    state.savedConnections = cRes.connections || [];
    state.tnsEntries = tRes.entries || [];
    state.networkStatus = nRes;

    // Populate TNS dropdown
    const tnsSel = document.getElementById('login-tns-db');
    tnsSel.innerHTML = state.tnsEntries
      .map(e => `<option value="${esc(e.alias)}">${esc(e.alias)} (${esc(e.host)}:${e.port}/${esc(e.service_name || e.sid)})</option>`)
      .join('');

    // Populate Oracle Homes
    const homeSel = document.getElementById('login-oracle-home');
    homeSel.innerHTML = (nRes.oracle_homes || [])
      .map(h => `<option value="${esc(h.name)}">${esc(h.name)}</option>`)
      .join('');

    // File badges
    const badge = (label, ok, ro) => `<span style="color:${ok ? 'var(--ok)' : 'var(--err)'}">${ok ? (ro ? '🔒' : '✅') : '❌'} ${label}</span>`;
    document.getElementById('login-net-status').innerHTML =
      badge('tnsnames.ora', nRes.tnsnames_exists, nRes.tnsnames_readonly) +
      badge('sqlnet.ora', nRes.sqlnet_exists, nRes.sqlnet_readonly) +
      badge('ldap.ora', nRes.ldap_exists, nRes.ldap_readonly);
    document.getElementById('login-tns-dir').textContent = `TNS_ADMIN: ${nRes.tns_admin_dir}`;

    renderLoginGrid();
    if (!state.selectedLoginId && state.savedConnections.length) {
      selectLoginRecord(state.savedConnections[0]);
    }
  } catch (e) {
    setLoginFeedback(e.message, true);
  }
}

function setLoginFeedback(msg, isErr = false) {
  const el = document.getElementById('login-feedback');
  el.textContent = msg;
  el.className = `feedback-line ${isErr ? 'error' : ''}`;
}

function setLoginMethodTab(method) {
  state.loginMethod = method;
  document.querySelectorAll('#login-method-headers .tab-btn').forEach(b => {
    b.classList.toggle('active', b.dataset.method === method);
  });
  ['tns', 'direct', 'ldap'].forEach(m => {
    document.getElementById(`pane-method-${m}`).classList.toggle('active', m === method);
  });
}

function renderLoginGrid() {
  const favOnly = document.getElementById('chk-favorites-only').checked;
  const homeOnly = document.getElementById('chk-home-only').checked;
  const selHome = document.getElementById('login-oracle-home').value;
  let rows = state.savedConnections.filter(c => {
    if (favOnly && !c.favorite) return false;
    if (homeOnly && selHome && c.oracle_home !== selHome) return false;
    return true;
  });

  // Group tabs if view style is tabbed_*
  const gbar = document.getElementById('login-group-tabs');
  if (state.loginViewStyle !== 'grid') {
    const keyFn = state.loginViewStyle === 'tabbed_user' ? c => c.user
      : state.loginViewStyle === 'tabbed_server' ? c => c.database
      : c => c.method.toUpperCase();
    const groups = ['ALL', ...new Set(rows.map(keyFn))];
    if (!groups.includes(state.loginGroupFilter)) state.loginGroupFilter = 'ALL';
    gbar.classList.remove('hidden');
    gbar.innerHTML = groups.map(g => `<button class="tab-btn ${g === state.loginGroupFilter ? 'active' : ''}" data-grp="${esc(g)}">${esc(g)}</button>`).join('');
    gbar.querySelectorAll('.tab-btn').forEach(b => {
      b.onclick = () => { state.loginGroupFilter = b.dataset.grp; renderLoginGrid(); };
    });
    if (state.loginGroupFilter !== 'ALL') {
      rows = rows.filter(c => keyFn(c) === state.loginGroupFilter);
    }
  } else {
    gbar.classList.add('hidden');
  }

  const tbody = document.getElementById('login-grid-body');
  tbody.innerHTML = rows.map(c => `
    <tr data-cid="${esc(c.id)}" class="${c.id === state.selectedLoginId ? 'selected' : ''}">
      <td>${c.favorite ? '★' : '☆'}</td>
      <td><span style="display:inline-block;width:14px;height:14px;border-radius:3px;background:${esc(c.color)}"></span></td>
      <td><strong>${esc(c.user)}</strong></td>
      <td>${esc(c.database)}</td>
      <td>${esc((c.method || 'tns').toUpperCase())}</td>
      <td>${esc(c.connect_as || 'Normal')}</td>
      <td>${c.read_only ? '🔒' : ''}</td>
      <td>${c.save_password ? '✔' : ''}</td>
      <td>${esc(c.alias)}</td>
      <td>${c.last_connect ? esc(c.last_connect.slice(0, 19).replace('T', ' ')) : '—'}</td>
    </tr>
  `).join('');

  tbody.querySelectorAll('tr').forEach(tr => {
    const rec = state.savedConnections.find(x => x.id === tr.dataset.cid);
    tr.onclick = () => rec && selectLoginRecord(rec);
    tr.ondblclick = () => { if (rec) { selectLoginRecord(rec); doConnect(); } };
  });
}

function selectLoginRecord(c) {
  state.selectedLoginId = c.id;
  document.getElementById('login-user').value = c.user || '';
  document.getElementById('login-pass').value = '';
  document.getElementById('login-pass').placeholder = c.save_password ? '•••••••• (saved encrypted)' : 'Enter password';
  setLoginMethodTab(c.method === 'sandbox' ? 'tns' : (c.method || 'tns'));
  if (c.database) document.getElementById('login-tns-db').value = c.database;
  document.getElementById('login-direct-host').value = c.host || '127.0.0.1';
  document.getElementById('login-direct-port').value = c.port || 1521;
  document.getElementById('login-direct-service').value = c.target_type === 'sid' ? (c.sid || '') : (c.service_name || '');
  const radio = document.querySelector(`input[name="direct-target-type"][value="${c.target_type || 'service_name'}"]`);
  if (radio) radio.checked = true;
  document.getElementById('login-direct-instance').value = c.instance_name || '';
  document.getElementById('login-direct-protocol').value = c.protocol || 'TCP';
  document.getElementById('login-wallet-path').value = c.wallet_path || '';
  document.getElementById('login-ldap-desc').value = c.ldap_descriptor || '';
  document.getElementById('login-connect-as').value = c.connect_as || 'Normal';
  document.getElementById('login-color').value = c.color || '#2b6cb0';
  document.getElementById('login-readonly').checked = !!c.read_only;
  document.getElementById('login-favorite').checked = !!c.favorite;
  document.getElementById('chk-save-pwds').checked = !!c.save_password;
  renderLoginGrid();
}

function buildConnectPayload() {
  const method = state.loginMethod;
  const targetType = document.querySelector('input[name="direct-target-type"]:checked')?.value || 'service_name';
  const svcVal = document.getElementById('login-direct-service').value.trim();
  const tnsDb = document.getElementById('login-tns-db').value;
  return {
    connection_id: state.selectedLoginId || null,
    user: document.getElementById('login-user').value.trim() || 'HR',
    password: document.getElementById('login-pass').value,
    database: method === 'tns' ? tnsDb : (method === 'ldap' ? document.getElementById('login-ldap-desc').value.trim() : `${document.getElementById('login-direct-host').value.trim()}:${document.getElementById('login-direct-port').value}/${svcVal}`),
    method,
    connect_as: document.getElementById('login-connect-as').value,
    host: document.getElementById('login-direct-host').value.trim(),
    port: Number(document.getElementById('login-direct-port').value) || 1521,
    target_type: targetType,
    service_name: targetType === 'service_name' ? svcVal : '',
    sid: targetType === 'sid' ? svcVal : '',
    instance_name: document.getElementById('login-direct-instance').value.trim(),
    protocol: document.getElementById('login-direct-protocol').value,
    ldap_descriptor: document.getElementById('login-ldap-desc').value.trim(),
    oracle_home: document.getElementById('login-oracle-home').value,
    wallet_path: document.getElementById('login-wallet-path').value.trim(),
    save_password: document.getElementById('chk-save-pwds').checked,
    read_only: document.getElementById('login-readonly').checked,
    favorite: document.getElementById('login-favorite').checked,
    auto_connect: false,
    color: document.getElementById('login-color').value,
    alias: '',
  };
}

async function doConnect(customPayload = null) {
  const btn = document.getElementById('btn-do-connect');
  btn.disabled = true;
  btn.textContent = 'Connecting...';
  setLoginFeedback('Connecting to Oracle database...');
  try {
    const payload = customPayload || buildConnectPayload();
    const res = await api('/api/sessions/connect', { method: 'POST', body: JSON.stringify(payload) });
    const sess = res.session;
    await refreshSessions();
    state.activeSessionId = sess.session_id;
    renderConnectionBar();
    updateStatusBar();
    closeLoginModal();
    toast(`Connected: ${sess.user}@${sess.database} (${sess.connect_as})`, 'ok');
    // Open SQL Editor automatically if no window is open (exact Toad startup behavior)
    if (state.windows.length === 0) {
      openWindow('editor', { mode: state.options?.default_editor_desktop || 'SQL' });
    } else {
      renderActiveWindow();
    }
  } catch (e) {
    setLoginFeedback(e.message, true);
    toast(e.message, 'err');
  } finally {
    btn.disabled = false;
    btn.textContent = 'Connect';
  }
}

function wireLoginEvents() {
  document.getElementById('login-close-x').onclick = closeLoginModal;
  document.getElementById('btn-login-close').onclick = closeLoginModal;
  document.getElementById('btn-do-connect').onclick = () => doConnect();
  document.querySelectorAll('#login-method-headers .tab-btn').forEach(b => {
    b.onclick = () => setLoginMethodTab(b.dataset.method);
  });
  document.getElementById('login-view-style').onchange = (e) => {
    state.loginViewStyle = e.target.value;
    state.loginGroupFilter = 'ALL';
    renderLoginGrid();
  };
  document.getElementById('chk-favorites-only').onchange = renderLoginGrid;
  document.getElementById('chk-home-only').onchange = renderLoginGrid;
  document.getElementById('btn-login-refresh').onclick = refreshLoginData;

  document.getElementById('btn-show-tns-entry').onclick = () => {
    const alias = document.getElementById('login-tns-db').value;
    const entry = state.tnsEntries.find(e => e.alias === alias);
    const pre = document.getElementById('tns-entry-preview');
    if (entry) {
      pre.textContent = `${entry.alias} = ${entry.raw_block}`;
      pre.classList.toggle('hidden');
    }
  };
  document.getElementById('btn-send-to-direct').onclick = () => {
    const alias = document.getElementById('login-tns-db').value;
    const entry = state.tnsEntries.find(e => e.alias === alias);
    if (!entry) return;
    document.getElementById('login-direct-host').value = entry.host;
    document.getElementById('login-direct-port').value = entry.port;
    document.getElementById('login-direct-protocol').value = entry.protocol === 'TCPS' ? 'TCPS' : 'TCP';
    const isSid = !entry.service_name && !!entry.sid;
    document.querySelector(`input[name="direct-target-type"][value="${isSid ? 'sid' : 'service_name'}"]`).checked = true;
    document.getElementById('login-direct-service').value = entry.service_name || entry.sid;
    setLoginMethodTab('direct');
    setLoginFeedback(`Transferred TNS entry '${entry.alias}' to Direct tab.`);
  };
  document.getElementById('btn-login-tnsping').onclick = async () => {
    const target = state.loginMethod === 'tns' ? document.getElementById('login-tns-db').value : document.getElementById('login-direct-host').value;
    const port = Number(document.getElementById('login-direct-port').value) || 1521;
    setLoginFeedback(`Running TNSPing against ${target}...`);
    const res = await api('/api/network/tnsping', {
      method: 'POST',
      body: JSON.stringify({ target, host: state.loginMethod === 'direct' ? target : null, port }),
    });
    setLoginFeedback(res.message, !res.ok);
  };
  document.getElementById('btn-login-test').onclick = async () => {
    const ids = state.savedConnections.map(c => c.id);
    setLoginFeedback(`Testing ${ids.length} saved connection(s)...`);
    const res = await api('/api/connections/test', { method: 'POST', body: JSON.stringify({ ids }) });
    const summary = (res.results || []).map(r => `${r.user}@${r.database}: ${r.ok ? 'OK (' + r.latency_ms + 'ms)' : 'FAIL'}`).join(' | ');
    setLoginFeedback(summary);
  };
  document.getElementById('btn-login-add').onclick = () => {
    state.selectedLoginId = null;
    document.getElementById('login-user').value = '';
    document.getElementById('login-pass').value = '';
    document.getElementById('login-user').focus();
    setLoginFeedback('Fill connection details and click Connect to save.');
  };
  document.getElementById('btn-login-del').onclick = async () => {
    if (!state.selectedLoginId) return;
    await api(`/api/connections/${encodeURIComponent(state.selectedLoginId)}`, { method: 'DELETE' });
    state.selectedLoginId = null;
    await refreshLoginData();
    setLoginFeedback('Deleted login record.');
  };
  document.getElementById('btn-login-export').onclick = async () => {
    const passphrase = prompt('Optional encryption passphrase for exported passwords (leave blank for default key):', '');
    const res = await api('/api/connections/export', { method: 'POST', body: JSON.stringify({ passphrase: passphrase || null }) });
    downloadText('voad_connections_encrypted.json', JSON.stringify(res.connections, null, 2));
    toast(`Exported ${res.connections.length} connection(s) with AES-256-GCM encrypted passwords.`, 'ok');
  };
  document.getElementById('btn-login-import').onclick = () => {
    const inp = document.createElement('input');
    inp.type = 'file';
    inp.accept = '.json';
    inp.onchange = async () => {
      const f = inp.files[0];
      if (!f) return;
      const items = JSON.parse(await f.text());
      const passphrase = prompt('Passphrase used during export (leave blank if none):', '');
      const res = await api('/api/connections/import', { method: 'POST', body: JSON.stringify({ connections: items, passphrase: passphrase || null }) });
      await refreshLoginData();
      toast(`Imported ${res.imported} connection(s).`, 'ok');
    };
    inp.click();
  };
  document.querySelectorAll('[data-net-edit]').forEach(btn => {
    btn.onclick = () => {
      closeLoginModal();
      openWindow('tns-editor', { file: btn.dataset.netEdit });
    };
  });
}

// -------------------- Connection Bar & Session Actions --------------------
async function refreshSessions() {
  const res = await api('/api/sessions');
  state.sessions = res.sessions || [];
  if (state.activeSessionId && !state.sessions.find(s => s.session_id === state.activeSessionId)) {
    state.activeSessionId = state.sessions[0]?.session_id || null;
  }
  renderConnectionBar();
  updateStatusBar();
}

function renderConnectionBar() {
  const strip = document.getElementById('connection-pills');
  if (!state.sessions.length) {
    strip.innerHTML = '<span style="color:var(--text-muted);font-size:11.5px;">No active Oracle sessions</span>';
    return;
  }
  strip.innerHTML = state.sessions.map(s => `
    <div class="conn-pill ${s.session_id === state.activeSessionId ? 'active' : ''}" data-sid="${esc(s.session_id)}" style="border-left-color:${esc(s.color)}">
      <span>${s.read_only ? '🔒 ' : ''}${esc(s.user)}@${esc(s.database)}${s.connect_as !== 'Normal' ? ` [${esc(s.connect_as)}]` : ''}${s.uncommitted_changes ? ' ●' : ''}</span>
      <span class="close-x" data-close-sid="${esc(s.session_id)}" title="Disconnect">✕</span>
    </div>
  `).join('');
  strip.querySelectorAll('.conn-pill').forEach(p => {
    p.onclick = () => {
      state.activeSessionId = p.dataset.sid;
      renderConnectionBar();
      updateStatusBar();
      renderActiveWindow();
    };
  });
  strip.querySelectorAll('[data-close-sid]').forEach(x => {
    x.onclick = async (e) => {
      e.stopPropagation();
      await api(`/api/sessions/${encodeURIComponent(x.dataset.closeSid)}/disconnect`, { method: 'POST' });
      await refreshSessions();
      toast('Session disconnected.');
    };
  });
}

function updateStatusBar(elapsedText = null) {
  const s = activeSession();
  document.getElementById('sb-conn').textContent = s ? `${s.user}@${s.database} (${s.connect_as})` : 'Not Connected';
  document.getElementById('sb-version').textContent = s ? s.server_version : 'Ready';
  document.getElementById('sb-schema').textContent = s ? `Schema: ${s.current_schema}` : 'Schema: —';
  document.getElementById('sb-tx').textContent = s ? (s.uncommitted_changes ? `Tx: ${s.uncommitted_changes} uncommitted` : 'Tx: Clean') : 'Tx: —';
  if (elapsedText !== null) document.getElementById('sb-exec').textContent = elapsedText;
  document.getElementById('sb-spool').textContent = `Spool: ${s?.spool_enabled === false ? 'OFF' : 'ON'}`;
}

async function doCommit() {
  const s = requireSession(); if (!s) return;
  const r = await api(`/api/sessions/${s.session_id}/commit`, { method: 'POST' });
  await refreshSessions();
  toast(r.message, 'ok');
}
async function doRollback() {
  const s = requireSession(); if (!s) return;
  const r = await api(`/api/sessions/${s.session_id}/rollback`, { method: 'POST' });
  await refreshSessions();
  toast(r.message, 'ok');
}
async function pingActiveSession() {
  const s = requireSession(); if (!s) return;
  const r = await api(`/api/sessions/${s.session_id}/ping`, { method: 'POST' });
  toast(r.message, 'ok');
}
async function disconnectActive() {
  const s = activeSession(); if (!s) return;
  await api(`/api/sessions/${s.session_id}/disconnect`, { method: 'POST' });
  await refreshSessions();
  toast('Disconnected active session.');
}
async function disconnectAll() {
  await api('/api/sessions/disconnect-all', { method: 'POST' });
  await refreshSessions();
  toast('Ended all connections.');
}

// -------------------- MDI Window Manager --------------------
const WINDOW_META = {
  'editor': { title: 'Editor', icon: '📝', needsConn: true },
  'schema-browser': { title: 'Schema Browser', icon: '🗂️', needsConn: true },
  'query-builder': { title: 'Query Builder', icon: '🧱', needsConn: true },
  'er-diagram': { title: 'ER Diagram', icon: '🕸️', needsConn: true },
  'create-object': { title: 'Create Object', icon: '➕', needsConn: true },
  'import-gen': { title: 'Import & Data Gen', icon: '📥', needsConn: true },
  'diagnose-suite': { title: 'Diagnose & SGA', icon: '📊', needsConn: true },
  'team-coding': { title: 'Team Coding', icon: '🌿', needsConn: false },
  'unit-testing': { title: 'utPLSQL Tests', icon: '🧪', needsConn: true },
  'automation': { title: 'Automation Designer', icon: '🤖', needsConn: true },
  'governance': { title: 'Schema Doc & PII', icon: '🛡️', needsConn: true },
  'diff-dups': { title: 'Diff & Duplicates', icon: '🔍', needsConn: false },
  'session-browser': { title: 'Session Browser', icon: '👥', needsConn: true },
  'database-browser': { title: 'Database Browser', icon: '🏛️', needsConn: true },
  'tablespaces': { title: 'Tablespaces', icon: '💾', needsConn: true },
  'health-check': { title: 'DB Health Check', icon: '🩺', needsConn: true },
  'compare-schemas': { title: 'Compare Schemas', icon: '⚖️', needsConn: true },
  'compare-data': { title: 'Compare Data', icon: '🔀', needsConn: true },
  'object-search': { title: 'Object Search', icon: '🔍', needsConn: true },
  'export-ddl': { title: 'Export DDL', icon: '📤', needsConn: true },
  'tns-editor': { title: 'TNSNames / Network Editor', icon: '🌐', needsConn: false },
  'spool-sql': { title: 'Spool SQL', icon: '📜', needsConn: false },
  'script-manager': { title: 'Script Manager', icon: '📚', needsConn: false },
  'options': { title: 'Toad Options', icon: '⚙️', needsConn: false },
};

function openWindow(kind, opts = {}) {
  const meta = WINDOW_META[kind];
  if (!meta) return;
  if (meta.needsConn && !activeSession()) {
    toast(`Connect to Oracle first to open ${meta.title}`, 'err');
    openLoginModal();
    return;
  }
  if (!opts.forceNew) {
    const existing = state.windows.find(w => w.kind === kind);
    if (existing) {
      Object.assign(existing.data, opts);
      state.activeWindowId = existing.id;
      renderWindows();
      return existing;
    }
  }
  const id = `${kind}-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
  let title = meta.title;
  const data = { ...opts };
  if (kind === 'editor') {
    state.editorCounter += 1;
    const mode = opts.mode || 'SQL';
    title = `Editor ${state.editorCounter} (${mode})`;
    Object.assign(data, {
      desktopMode: mode,
      activeDockTab: mode === 'PLSQL' ? 'call_stack' : 'data_grid',
      leftDockMode: 'navigator',
      tabs: [
        {
          id: 'tab-1',
          name: mode === 'PLSQL' ? 'PL/SQL 1' : 'SQL 1',
          mode,
          sql: opts.initialSql || (mode === 'PLSQL'
            ? "DECLARE\n  v_msg VARCHAR2(100) := 'Voad Rust PL/SQL Engine Ready';\nBEGIN\n  DBMS_OUTPUT.PUT_LINE(v_msg);\nEND;\n/"
            : "-- Welcome to Voad (Toad for Oracle Rust Edition)\n-- Press F9 to Execute Statement, F5 for Script, Ctrl+E for Explain Plan\nSELECT e.employee_id,\n       e.first_name || ' ' || e.last_name AS full_name,\n       j.job_title,\n       d.department_name,\n       e.salary\n  FROM hr.employees e\n  JOIN hr.jobs j ON e.job_id = j.job_id\n  JOIN hr.departments d ON e.department_id = d.department_id\n ORDER BY e.salary DESC;"),
        }
      ],
      activeTabId: 'tab-1',
      lastQueryResult: null,
      lastScriptResult: null,
      lastExplain: null,
      lastAnalysis: null,
      messages: ['Editor initialized. Press F9 (Statement), F5 (Script), Ctrl+E (Explain Plan), F8 (SQL Recall), Ctrl+Space (Autocomplete).'],
      dbmsOutput: [],
      autoTrace: [],
      queryViewer: [],
      breakpoints: [],
      watches: [{ expr: 'v_count', value: '<not running>' }],
      callStack: [{ level: 0, object: 'ANONYMOUS BLOCK', line: 1 }],
      fullscreen: false,
    });
  } else if (kind === 'schema-browser') {
    Object.assign(data, {
      style: state.options?.schema_browser_style || 'dropdown',
      schema: activeSession()?.current_schema || 'HR',
      objectType: opts.objectType || 'TABLES',
      filter: '',
      objects: [],
      selectedObject: null,
      detail: null,
      activeRhsTab: null,
      showRhs: true,
      showFavorites: false,
    });
  } else if (kind === 'session-browser') {
    Object.assign(data, { topTab: 'sessions', detailTab: 'session', filter: '', selectedSid: null, payload: null, detail: null });
  } else if (kind === 'database-browser') {
    Object.assign(data, { activeTab: 'pluggable', payload: null });
  } else if (kind === 'tablespaces') {
    Object.assign(data, { activeTab: 'space', payload: null });
  } else if (kind === 'health-check') {
    Object.assign(data, { activeTab: 'report', run: null, history: [] });
  } else if (kind === 'compare-schemas') {
    Object.assign(data, { activeTab: 'schemas', source: 'HR', target: 'SCOTT', result: null, resultSubTab: 'details' });
  } else if (kind === 'compare-data') {
    Object.assign(data, { activeTab: 'select', sourceSchema: 'HR', sourceTable: 'EMPLOYEES', targetSchema: 'HR', targetTable: 'EMPLOYEES', result: null, rowSubTab: 'counts' });
  } else if (kind === 'object-search') {
    Object.assign(data, { activeTab: 'options', term: 'EMP', results: [] });
  } else if (kind === 'export-ddl') {
    Object.assign(data, { activeTab: 'objects', schema: activeSession()?.current_schema || 'HR', ddl: '' });
  } else if (kind === 'tns-editor') {
    Object.assign(data, { file: opts.file || 'tnsnames', content: '', path: '' });
  } else if (kind === 'query-builder') {
    Object.assign(data, { schema: activeSession()?.current_schema || 'HR', selectedTables: ['EMPLOYEES', 'DEPARTMENTS'], selectedCols: [], joins: [{ join_type: 'INNER JOIN', left_table: 'EMPLOYEES', left_column: 'DEPARTMENT_ID', right_table: 'DEPARTMENTS', right_column: 'DEPARTMENT_ID' }], where: '', groupBy: '', orderBy: 'EMPLOYEES.SALARY DESC', limit: 50, generatedSql: '', result: null });
  } else if (kind === 'er-diagram') {
    Object.assign(data, { schema: activeSession()?.current_schema || 'HR', tab: 'diagram', masterTable: 'DEPARTMENTS', detailTable: 'EMPLOYEES', joinCol: 'DEPARTMENT_ID', masterVal: 60 });
  } else if (kind === 'create-object') {
    Object.assign(data, { schema: activeSession()?.current_schema || 'HR', objectKind: 'TABLE', name: 'AUDIT_TRAIL_EVENTS', ddl: '' });
  } else if (kind === 'import-gen') {
    Object.assign(data, { tab: 'import', schema: activeSession()?.current_schema || 'HR', table: 'REGIONS', format: 'csv', payload: 'REGION_ID,REGION_NAME\n10,Oceania\n11,Antarctica', genCount: 5, output: null });
  } else if (kind === 'diagnose-suite') {
    Object.assign(data, { tab: opts.tab || 'sga', payload: null });
  } else if (kind === 'team-coding') {
    Object.assign(data, { tab: 'locks', schema: 'HR', objectType: 'PACKAGE', objectName: 'PKG_HR_PAYROLL', comment: 'Refactor payroll tax formula' });
  } else if (kind === 'unit-testing') {
    Object.assign(data, { runResult: null, exportedDdl: '' });
  } else if (kind === 'automation') {
    Object.assign(data, { runLogs: null });
  } else if (kind === 'governance') {
    Object.assign(data, { tab: opts.tab || 'pii', schema: activeSession()?.current_schema || 'HR', pii: null, docHtml: '' });
  } else if (kind === 'diff-dups') {
    Object.assign(data, { tab: opts.tab || 'diff', leftText: "SELECT employee_id, salary\n  FROM hr.employees\n WHERE department_id = 60;", rightText: "SELECT employee_id, ROUND(salary * 1.05, 2) AS salary\n  FROM hr.employees\n WHERE department_id = 60\n ORDER BY employee_id;", diffResult: null, dupSchema: 'HR', dupTable: 'EMPLOYEES', dupCols: 'JOB_ID, DEPARTMENT_ID', dupResult: null });
  }

  const win = { id, kind, title, icon: meta.icon, data };
  state.windows.push(win);
  state.activeWindowId = id;
  renderWindows();
  return win;
}

function closeWindow(id) {
  const idx = state.windows.findIndex(w => w.id === id);
  if (idx === -1) return;
  state.windows.splice(idx, 1);
  if (state.activeWindowId === id) {
    state.activeWindowId = state.windows[Math.max(0, idx - 1)]?.id || null;
  }
  renderWindows();
}

function renderWindows() {
  const strip = document.getElementById('window-tabs');
  strip.innerHTML = state.windows.map(w => `
    <div class="win-tab ${w.id === state.activeWindowId ? 'active' : ''}" data-wid="${esc(w.id)}">
      <span>${w.icon} ${esc(w.title)}</span>
      <span class="close-x" data-close-wid="${esc(w.id)}">✕</span>
    </div>
  `).join('');
  strip.querySelectorAll('.win-tab').forEach(el => {
    el.onclick = () => { state.activeWindowId = el.dataset.wid; renderWindows(); };
  });
  strip.querySelectorAll('[data-close-wid]').forEach(el => {
    el.onclick = (e) => { e.stopPropagation(); closeWindow(el.dataset.closeWid); };
  });

  const empty = document.getElementById('empty-workspace');
  const container = document.getElementById('window-container');
  if (!state.activeWindowId) {
    empty.classList.remove('hidden');
    container.classList.add('hidden');
    container.innerHTML = '';
    return;
  }
  empty.classList.add('hidden');
  container.classList.remove('hidden');
  renderActiveWindow();
}

function activeWindow() {
  return state.windows.find(w => w.id === state.activeWindowId) || null;
}

function renderActiveWindow() {
  const win = activeWindow();
  const container = document.getElementById('window-container');
  if (!win) return;
  switch (win.kind) {
    case 'editor': renderEditorWindow(container, win); break;
    case 'schema-browser': renderSchemaBrowser(container, win); break;
    case 'query-builder': renderQueryBuilder(container, win); break;
    case 'er-diagram': renderErDiagram(container, win); break;
    case 'create-object': renderCreateObjectWizard(container, win); break;
    case 'import-gen': renderImportGenWindow(container, win); break;
    case 'diagnose-suite': renderDiagnoseSuite(container, win); break;
    case 'team-coding': renderTeamCoding(container, win); break;
    case 'unit-testing': renderUnitTesting(container, win); break;
    case 'automation': renderAutomationDesigner(container, win); break;
    case 'governance': renderGovernanceWindow(container, win); break;
    case 'diff-dups': renderDiffAndDups(container, win); break;
    case 'session-browser': renderSessionBrowser(container, win); break;
    case 'database-browser': renderDatabaseBrowser(container, win); break;
    case 'tablespaces': renderTablespaces(container, win); break;
    case 'health-check': renderHealthCheck(container, win); break;
    case 'compare-schemas': renderCompareSchemas(container, win); break;
    case 'compare-data': renderCompareData(container, win); break;
    case 'object-search': renderObjectSearch(container, win); break;
    case 'export-ddl': renderExportDdl(container, win); break;
    case 'tns-editor': renderTnsEditor(container, win); break;
    case 'spool-sql': renderSpoolSql(container, win); break;
    case 'script-manager': renderScriptManager(container, win); break;
    case 'options': renderOptionsWindow(container, win); break;
  }
}

// -------------------- Reusable Grid Renderer --------------------
function renderDataGridHtml(columns, rows, opts = {}) {
  if (!columns || !columns.length) return '<div style="padding:12px;color:var(--text-muted);">No rows / columns returned.</div>';
  const showRowNum = state.options?.show_row_numbers !== false;
  const nullDisp = state.options?.null_display || '(null)';
  const ths = (showRowNum ? '<th style="width:42px;">#</th>' : '') + columns.map((c, i) => `<th data-col-idx="${i}">${esc(c.name || c)}</th>`).join('');
  const trs = rows.map((r, ri) => {
    const tds = (showRowNum ? `<td style="color:var(--text-muted);text-align:right;">${ri + 1}</td>` : '') +
      columns.map((_, ci) => {
        const v = Array.isArray(r) ? r[ci] : r[columns[ci].name];
        const isNull = v === null || v === undefined;
        return `<td class="${isNull ? 'null-val' : ''}" data-ri="${ri}" data-ci="${ci}" title="${esc(isNull ? nullDisp : v)}">${esc(isNull ? nullDisp : v)}</td>`;
      }).join('');
    return `<tr data-ri="${ri}">${tds}</tr>`;
  }).join('');
  return `<div class="grid-scroll"><table class="data-table ${opts.compact ? 'compact' : ''}"><thead><tr>${ths}</tr></thead><tbody>${trs}</tbody></table></div>`;
}

function exportRowsAs(columns, rows, format, tableName = 'EXPORT_TABLE') {
  const names = columns.map(c => c.name || c);
  if (format === 'csv') {
    const csvCell = v => v == null ? '' : `"${String(v).replace(/"/g, '""')}"`;
    const body = [names.map(csvCell).join(','), ...rows.map(r => r.map(csvCell).join(','))].join('\n');
    downloadText(`${tableName}.csv`, body);
  } else if (format === 'json') {
    const objs = rows.map(r => Object.fromEntries(names.map((n, i) => [n, r[i]])));
    downloadText(`${tableName}.json`, JSON.stringify(objs, null, 2));
  } else if (format === 'sql') {
    const sqlVal = v => v == null ? 'NULL' : (typeof v === 'number' ? String(v) : `'${String(v).replace(/'/g, "''")}'`);
    const lines = rows.map(r => `INSERT INTO ${tableName} (${names.join(', ')}) VALUES (${r.map(sqlVal).join(', ')});`);
    downloadText(`${tableName}_inserts.sql`, lines.join('\n') + '\nCOMMIT;\n');
  }
  toast(`Exported ${rows.length} row(s) as ${format.toUpperCase()}`, 'ok');
}

function downloadText(filename, content) {
  const blob = new Blob([content], { type: 'text/plain;charset=utf-8' });
  const a = document.createElement('a');
  a.href = URL.createObjectURL(blob);
  a.download = filename;
  a.click();
  URL.revokeObjectURL(a.href);
}

// =========================================================================
// 1. SQL / PLSQL EDITOR WINDOW (TFORMTOADEDITOR.dfm + SQL/PLSQL Layouts)
// =========================================================================
function renderEditorWindow(container, win) {
  const d = win.data;
  const activeTab = d.tabs.find(t => t.id === d.activeTabId) || d.tabs[0];
  const sess = activeSession();

  // Exact Toad EditorDesktopLayout_SQL.lay vs EditorDesktopLayout_PLSQL.lay tabs!
  const sqlDockTabs = [
    { id: 'messages', label: 'Messages' },
    { id: 'data_grid', label: 'Data Grid' },
    { id: 'auto_trace', label: 'Auto Trace' },
    { id: 'dbms_output', label: 'DBMS Output' },
    { id: 'query_viewer', label: 'Query Viewer' },
    { id: 'explain_plan', label: 'Explain Plan' },
    { id: 'script_output', label: 'Script Output' },
    { id: 'code_analysis', label: 'Code Analysis' },
  ];
  const plsqlDockTabs = [
    { id: 'messages', label: 'Messages' },
    { id: 'dbms_output', label: 'DBMS Output' },
    { id: 'call_stack', label: 'Call Stack' },
    { id: 'breakpoints', label: 'Breakpoints' },
    { id: 'watches', label: 'Watches' },
    { id: 'profiler', label: 'Profiler' },
    { id: 'plsql_results', label: 'PL/SQL Results' },
    { id: 'code_analysis', label: 'Code Analysis' },
  ];
  const dockTabs = d.desktopMode === 'PLSQL' ? plsqlDockTabs : sqlDockTabs;
  if (!dockTabs.some(t => t.id === d.activeDockTab)) {
    d.activeDockTab = d.desktopMode === 'PLSQL' ? 'call_stack' : 'data_grid';
  }

  container.innerHTML = `
    <div class="editor-layout">
      <div class="editor-subbar">
        <button class="tb-btn primary" id="ed-exec-stmt" title="Execute Statement (F9)">▶ Run (F9)</button>
        <button class="tb-btn" id="ed-exec-script" title="Execute as Script (F5)">⏩ Script (F5)</button>
        <button class="tb-btn" id="ed-explain" title="Explain Plan (Ctrl+E)">🧭 Explain Plan</button>
        <button class="tb-btn" id="ed-analyze" title="Code Analysis">🧪 Analyze Code</button>
        <span class="tb-sep"></span>
        <button class="tb-btn" id="ed-format" title="Format Code (Ctrl+Shift+F)">✨ Format</button>
        <button class="tb-btn" id="ed-recall" title="SQL Recall (F8)">🕒 Recall (F8)</button>
        <button class="tb-btn" id="ed-describe" title="Describe Object (F4)">ℹ Describe (F4)</button>
        <button class="tb-btn" id="ed-save-named" title="Save to Named SQL Recall">💾 Save SQL</button>
        <span class="tb-sep"></span>
        <label style="font-size:11.5px;">Desktop:
          <select id="ed-desktop-sel" class="mini-select">
            <option value="SQL" ${d.desktopMode === 'SQL' ? 'selected' : ''}>SQL (Data Grid active)</option>
            <option value="PLSQL" ${d.desktopMode === 'PLSQL' ? 'selected' : ''}>PL/SQL (Call Stack active)</option>
          </select>
        </label>
        <label style="font-size:11.5px;">Schema:
          <select id="ed-schema-sel" class="mini-select">
            ${['HR', 'SCOTT', 'SALES', 'SYS', 'SYSTEM'].map(sc => `<option value="${sc}" ${sess?.current_schema === sc ? 'selected' : ''}>${sc}</option>`).join('')}
          </select>
        </label>
        <button class="mini-btn" id="ed-new-sql-tab">+ SQL Tab</button>
        <button class="mini-btn" id="ed-new-plsql-tab">+ PL/SQL Tab</button>
        <button class="mini-btn" id="ed-fullscreen" title="Toggle Fullscreen Editor (F2)">${d.fullscreen ? '🗗 Restore' : '⛶ Full (F2)'}</button>
      </div>

      <!-- Multi-Tab Strip inside Editor -->
      <div class="tab-headers" id="ed-file-tabs">
        ${d.tabs.map(t => `<button class="tab-btn ${t.id === activeTab.id ? 'active' : ''}" data-ed-tab="${esc(t.id)}">${esc(t.name)} <span style="opacity:.6;font-size:10px;">[${esc(t.mode)}]</span></button>`).join('')}
      </div>

      <div class="editor-main-split">
        <!-- Left Dock: Navigator / Snippets (dpNavigator) -->
        <aside class="editor-left-dock ${d.fullscreen ? 'hidden' : ''}">
          <div class="tab-headers">
            <button class="tab-btn ${d.leftDockMode === 'navigator' ? 'active' : ''}" data-left-mode="navigator">Navigator</button>
            <button class="tab-btn ${d.leftDockMode === 'snippets' ? 'active' : ''}" data-left-mode="snippets">Snippets</button>
          </div>
          <div id="ed-left-body" style="flex:1;overflow:auto;"></div>
        </aside>

        <!-- Center: Code Editor + Bottom Dock -->
        <div class="editor-center-col">
          <div class="code-area-wrap">
            <div class="line-gutter" id="ed-gutter">1</div>
            <textarea class="sql-textarea" id="ed-textarea" spellcheck="false">${esc(activeTab.sql)}</textarea>
          </div>

          <!-- Bottom Dock (dxTabContainerDockSite1) -->
          <div class="editor-bottom-dock ${d.fullscreen ? 'hidden' : ''}">
            <div class="tab-headers" id="ed-dock-tabs">
              ${dockTabs.map(t => `<button class="tab-btn ${t.id === d.activeDockTab ? 'active' : ''}" data-dock-tab="${t.id}">${esc(t.label)}</button>`).join('')}
            </div>
            <div class="dock-body" id="ed-dock-body"></div>
          </div>
        </div>
      </div>
    </div>
  `;

  const ta = document.getElementById('ed-textarea');
  const gutter = document.getElementById('ed-gutter');
  const syncGutter = () => {
    const count = ta.value.split('\n').length;
    gutter.innerHTML = Array.from({ length: count }, (_, i) => {
      const ln = i + 1;
      const bp = d.breakpoints.includes(ln) ? '🔴' : '';
      return `${bp}${ln}`;
    }).join('<br>');
  };
  syncGutter();
  ta.onscroll = () => { gutter.scrollTop = ta.scrollTop; };
  ta.oninput = () => {
    activeTab.sql = ta.value;
    syncGutter();
    refreshEditorNavigator(win);
  };
  ta.onkeyup = ta.onclick = () => {
    const pos = ta.selectionStart;
    const before = ta.value.slice(0, pos).split('\n');
    document.getElementById('sb-cursor').textContent = `Ln ${before.length}, Col ${before[before.length - 1].length + 1}`;
  };

  document.getElementById('ed-exec-stmt').onclick = () => editorExec('statement');
  document.getElementById('ed-exec-script').onclick = () => editorExec('script');
  document.getElementById('ed-explain').onclick = () => editorExec('explain');
  document.getElementById('ed-analyze').onclick = () => editorExec('analyze');
  document.getElementById('ed-format').onclick = () => editorOp('format');
  document.getElementById('ed-recall').onclick = () => openSqlRecallModal();
  document.getElementById('ed-describe').onclick = () => describeAtCursor();
  document.getElementById('ed-save-named').onclick = () => saveCurrentSqlNamed();
  document.getElementById('ed-fullscreen').onclick = () => { d.fullscreen = !d.fullscreen; renderEditorWindow(container, win); };
  document.getElementById('ed-desktop-sel').onchange = (e) => switchEditorDesktop(e.target.value);
  document.getElementById('ed-schema-sel').onchange = async (e) => {
    const s = requireSession(); if (!s) return;
    await api(`/api/sessions/${s.session_id}/schema`, { method: 'POST', body: JSON.stringify({ schema: e.target.value }) });
    await refreshSessions();
    toast(`Current schema changed to ${e.target.value}`, 'ok');
  };
  document.getElementById('ed-new-sql-tab').onclick = () => {
    const nid = `tab-${Date.now()}`;
    d.tabs.push({ id: nid, name: `SQL ${d.tabs.length + 1}`, mode: 'SQL', sql: 'SELECT * FROM hr.departments;\n' });
    d.activeTabId = nid;
    renderEditorWindow(container, win);
  };
  document.getElementById('ed-new-plsql-tab').onclick = () => {
    const nid = `tab-${Date.now()}`;
    d.tabs.push({ id: nid, name: `PL/SQL ${d.tabs.length + 1}`, mode: 'PLSQL', sql: "BEGIN\n  DBMS_OUTPUT.PUT_LINE('Hello from Voad PL/SQL!');\nEND;\n/" });
    d.activeTabId = nid;
    d.desktopMode = 'PLSQL';
    d.activeDockTab = 'call_stack';
    renderEditorWindow(container, win);
  };

  container.querySelectorAll('[data-ed-tab]').forEach(b => {
    b.onclick = () => { d.activeTabId = b.dataset.edTab; renderEditorWindow(container, win); };
  });
  container.querySelectorAll('[data-dock-tab]').forEach(b => {
    b.onclick = () => { d.activeDockTab = b.dataset.dockTab; renderEditorDockBody(win); container.querySelectorAll('[data-dock-tab]').forEach(x => x.classList.toggle('active', x.dataset.dockTab === d.activeDockTab)); };
  });
  container.querySelectorAll('[data-left-mode]').forEach(b => {
    b.onclick = () => { d.leftDockMode = b.dataset.leftMode; renderEditorWindow(container, win); };
  });

  renderEditorLeftDock(win);
  renderEditorDockBody(win);
}

async function renderEditorLeftDock(win) {
  const box = document.getElementById('ed-left-body');
  if (!box) return;
  if (win.data.leftDockMode === 'navigator') {
    await refreshEditorNavigator(win);
  } else {
    const res = await api('/api/snippets');
    const snips = res.snippets || [];
    box.innerHTML = snips.map((s, i) => `
      <div class="nav-item" data-snip="${i}" title="${esc(s.description)}">
        <div style="font-size:10px;color:var(--text-muted);">${esc(s.category)}</div>
        <strong>${esc(s.name)}</strong>
      </div>
    `).join('');
    box.querySelectorAll('[data-snip]').forEach(el => {
      el.onclick = () => {
        const sn = snips[Number(el.dataset.snip)];
        const ta = document.getElementById('ed-textarea');
        if (ta) {
          ta.value = sn.body;
          ta.dispatchEvent(new Event('input'));
          toast(`Inserted snippet: ${sn.name}`);
        }
      };
    });
  }
}

async function refreshEditorNavigator(win) {
  const box = document.getElementById('ed-left-body');
  if (!box || win.data.leftDockMode !== 'navigator') return;
  const activeTab = win.data.tabs.find(t => t.id === win.data.activeTabId);
  if (!activeTab) return;
  try {
    const res = await api('/api/sql/navigator', { method: 'POST', body: JSON.stringify({ sql: activeTab.sql }) });
    const nodes = res.nodes || [];
    if (!nodes.length) {
      box.innerHTML = '<div style="padding:10px;color:var(--text-muted);font-size:11.5px;">Navigator outline updates as you type SQL or PL/SQL.</div>';
      return;
    }
    const renderNode = (n, child = false) => `
      <div class="nav-item ${child ? 'nav-child' : ''}" data-line="${n.line}">
        <span style="color:var(--accent);font-weight:600;font-size:10.5px;">${esc(n.kind)}</span> ${esc(n.name)}
        <span style="float:right;color:var(--text-muted);font-size:10px;">L${n.line}</span>
      </div>
      ${(n.children || []).map(ch => renderNode(ch, true)).join('')}
    `;
    box.innerHTML = nodes.map(n => renderNode(n)).join('');
    box.querySelectorAll('.nav-item').forEach(el => {
      el.onclick = () => jumpEditorToLine(Number(el.dataset.line));
    });
  } catch (_) {}
}

function jumpEditorToLine(lineNo) {
  const ta = document.getElementById('ed-textarea');
  if (!ta) return;
  const lines = ta.value.split('\n');
  let offset = 0;
  for (let i = 0; i < Math.min(lineNo - 1, lines.length); i++) offset += lines[i].length + 1;
  ta.focus();
  ta.setSelectionRange(offset, offset + (lines[lineNo - 1]?.length || 0));
}

function renderEditorDockBody(win) {
  const body = document.getElementById('ed-dock-body');
  if (!body) return;
  const d = win.data;
  switch (d.activeDockTab) {
    case 'data_grid': {
      const qr = d.lastQueryResult;
      if (!qr) {
        body.innerHTML = '<div style="padding:12px;color:var(--text-muted);">Press <strong>F9 (Run)</strong> to execute SQL and view results in the Data Grid.</div>';
        return;
      }
      body.innerHTML = `
        <div style="display:flex;gap:6px;align-items:center;margin-bottom:5px;flex-wrap:wrap;">
          <span style="font-size:11.5px;font-weight:600;color:var(--ok);">${esc(qr.message)}</span>
          ${qr.editable_table ? `<span class="obj-badge">Editable: ${esc(qr.editable_table)}</span>` : ''}
          <span style="flex:1"></span>
          <button class="mini-btn" id="grid-exp-csv">Export CSV</button>
          <button class="mini-btn" id="grid-exp-json">Export JSON</button>
          <button class="mini-btn" id="grid-exp-sql">Export INSERTs</button>
          <button class="mini-btn" id="grid-calc">∑ Stats</button>
        </div>
        ${renderDataGridHtml(qr.columns, qr.rows)}
      `;
      document.getElementById('grid-exp-csv').onclick = () => exportRowsAs(qr.columns, qr.rows, 'csv', qr.editable_table || 'QUERY_RESULT');
      document.getElementById('grid-exp-json').onclick = () => exportRowsAs(qr.columns, qr.rows, 'json', qr.editable_table || 'QUERY_RESULT');
      document.getElementById('grid-exp-sql').onclick = () => exportRowsAs(qr.columns, qr.rows, 'sql', qr.editable_table || 'QUERY_RESULT');
      document.getElementById('grid-calc').onclick = () => {
        const numCols = qr.columns.map((c, idx) => {
          const vals = qr.rows.map(r => Number(r[idx])).filter(v => !Number.isNaN(v) && v !== null);
          if (!vals.length) return null;
          const sum = vals.reduce((a, b) => a + b, 0);
          return `${c.name}: Count=${vals.length}, Sum=${sum.toFixed(2)}, Avg=${(sum / vals.length).toFixed(2)}, Min=${Math.min(...vals)}, Max=${Math.max(...vals)}`;
        }).filter(Boolean);
        openGenericModal('Grid Column Calculations', `<pre class="code-view">${esc(numCols.join('\n') || 'No numeric columns in resultset.')}</pre>`);
      };
      break;
    }
    case 'messages':
      body.innerHTML = `<pre class="code-view">${esc(d.messages.join('\n'))}</pre>`;
      break;
    case 'dbms_output':
      body.innerHTML = `<pre class="code-view">${esc(d.dbmsOutput.length ? d.dbmsOutput.join('\n') : '(DBMS Output buffer is empty — execute a PL/SQL block with DBMS_OUTPUT.PUT_LINE)')}</pre>`;
      break;
    case 'auto_trace':
      body.innerHTML = d.autoTrace.length
        ? renderDataGridHtml([{ name: 'Statistic Description' }, { name: 'Value' }], d.autoTrace.map(s => [s.name, s.value]), { compact: true })
        : '<div style="padding:12px;color:var(--text-muted);">Execute a query to inspect Auto Trace statistics.</div>';
      break;
    case 'explain_plan': {
      const ep = d.lastExplain;
      if (!ep) {
        body.innerHTML = '<div style="padding:12px;color:var(--text-muted);">Press <strong>Ctrl+E (Explain Plan)</strong> to inspect the Oracle execution plan & DBMS_XPLAN tree.</div>';
        return;
      }
      body.innerHTML = `
        <div style="margin-bottom:6px;font-size:11.5px;"><strong>Explain Plan</strong> (${ep.elapsed_ms} ms) — ${ep.nodes.length} step(s)</div>
        ${renderDataGridHtml(
          [{ name: 'ID' }, { name: 'Operation' }, { name: 'Options' }, { name: 'Object' }, { name: 'Cost' }, { name: 'Rows' }, { name: 'Bytes' }, { name: 'Predicates / Access' }],
          ep.nodes.map(n => [n.id, '  '.repeat(n.depth) + n.operation, n.options, n.object_owner ? `${n.object_owner}.${n.object_name}` : n.object_name, n.cost, n.cardinality, n.bytes, n.access_predicates]),
          { compact: true }
        )}
        <pre class="code-view" style="max-height:140px;margin-top:6px;">${esc(ep.dbms_xplan_text)}</pre>
      `;
      break;
    }
    case 'script_output':
      body.innerHTML = `<pre class="code-view">${esc(d.lastScriptResult?.script_output || 'Press F5 (Execute as Script) to view multi-statement script output.')}</pre>`;
      break;
    case 'query_viewer':
      body.innerHTML = renderDataGridHtml(
        [{ name: 'Time' }, { name: 'Status' }, { name: 'Elapsed (ms)' }, { name: 'Rows' }, { name: 'SQL Preview' }],
        d.queryViewer.map(q => [q.time, q.status, q.elapsed, q.rows, q.sql.slice(0, 120)]),
        { compact: true }
      );
      break;
    case 'code_analysis': {
      const rep = d.lastAnalysis;
      if (!rep) {
        body.innerHTML = '<div style="padding:12px;color:var(--text-muted);">Click <strong>🧪 Analyze Code</strong> to run Code Analysis rules, McCabe Cyclomatic Complexity, Halstead Volume, and Maintainability Index.</div>';
        return;
      }
      body.innerHTML = `
        <div class="kpi-grid">
          <div class="kpi-card"><div class="kpi-label">Rating</div><div class="kpi-val">${esc(rep.rating)}</div></div>
          <div class="kpi-card"><div class="kpi-label">Maintainability Index</div><div class="kpi-val">${rep.maintainability_index}</div></div>
          <div class="kpi-card"><div class="kpi-label">Cyclomatic Complexity</div><div class="kpi-val">${rep.cyclomatic_complexity}</div></div>
          <div class="kpi-card"><div class="kpi-label">Halstead Volume</div><div class="kpi-val">${rep.halstead_volume}</div></div>
          <div class="kpi-card"><div class="kpi-label">Violations</div><div class="kpi-val">${rep.violations.length}</div></div>
        </div>
        ${renderDataGridHtml(
          [{ name: 'Rule' }, { name: 'Severity' }, { name: 'Category' }, { name: 'Line' }, { name: 'Finding' }, { name: 'Tip' }],
          rep.violations.map(v => [v.rule_id, v.severity, v.category, v.line, v.message, v.tip]),
          { compact: true }
        )}
      `;
      break;
    }
    case 'call_stack':
      body.innerHTML = renderDataGridHtml([{ name: 'Level' }, { name: 'Object' }, { name: 'Line' }], d.callStack.map(c => [c.level, c.object, c.line]), { compact: true });
      break;
    case 'breakpoints':
      body.innerHTML = `
        <div style="margin-bottom:6px;"><button class="mini-btn" id="bp-add">+ Toggle Breakpoint at Current Line</button></div>
        ${renderDataGridHtml([{ name: 'Line' }, { name: 'Condition' }, { name: 'Enabled' }], d.breakpoints.map(l => [l, 'Always', 'YES']), { compact: true })}
      `;
      document.getElementById('bp-add').onclick = toggleEditorBreakpoint;
      break;
    case 'watches':
      body.innerHTML = `
        <div style="margin-bottom:6px;"><button class="mini-btn" id="watch-add">+ Add Watch</button></div>
        ${renderDataGridHtml([{ name: 'Expression' }, { name: 'Evaluated Value' }], d.watches.map(w => [w.expr, w.value]), { compact: true })}
      `;
      document.getElementById('watch-add').onclick = addEditorWatch;
      break;
    case 'profiler':
      body.innerHTML = '<div style="padding:12px;color:var(--text-muted);">PL/SQL Hierarchical Profiler ready. Run a PL/SQL block in PL/SQL Desktop mode to capture timing breakdown.</div>';
      break;
    case 'plsql_results':
      body.innerHTML = `<pre class="code-view">${esc(d.lastQueryResult?.message || 'Execute a PL/SQL block or procedure to inspect OUT parameters and REF CURSOR results.')}</pre>`;
      break;
  }
}

async function editorExec(kind) {
  const s = requireSession(); if (!s) return;
  let win = activeWindow();
  if (!win || win.kind !== 'editor') win = openWindow('editor');
  const ta = document.getElementById('ed-textarea');
  const activeTab = win.data.tabs.find(t => t.id === win.data.activeTabId);
  const fullSql = ta ? ta.value : (activeTab?.sql || '');
  const selectedSql = ta && ta.selectionStart !== ta.selectionEnd
    ? ta.value.slice(ta.selectionStart, ta.selectionEnd)
    : fullSql;

  if (kind === 'analyze') {
    const rep = await api('/api/sql/analyze', { method: 'POST', body: JSON.stringify({ sql: fullSql }) });
    win.data.lastAnalysis = rep;
    win.data.activeDockTab = 'code_analysis';
    renderActiveWindow();
    toast(`Code Analysis: ${rep.rating} (${rep.violations.length} finding(s))`, 'ok');
    return;
  }

  // Prompt for bind/substitution variables if present
  let binds = {};
  if (kind === 'statement' || kind === 'script') {
    const vRes = await api('/api/sql/variables', { method: 'POST', body: JSON.stringify({ sql: selectedSql }) });
    if (vRes.variables && vRes.variables.length) {
      for (const v of vRes.variables) {
        const val = prompt(`Enter value for variable ${v}:`, '100');
        if (val === null) return;
        binds[v] = val;
      }
    }
  }

  try {
    if (kind === 'statement') {
      const qr = await api(`/api/sessions/${s.session_id}/execute`, { method: 'POST', body: JSON.stringify({ sql: selectedSql, binds }) });
      win.data.lastQueryResult = qr;
      win.data.autoTrace = qr.auto_trace || [];
      if (qr.dbms_output?.length) win.data.dbmsOutput.push(...qr.dbms_output);
      win.data.messages.push(`[${new Date().toLocaleTimeString()}] ${qr.message}`);
      win.data.queryViewer.unshift({ time: new Date().toLocaleTimeString(), status: 'OK', elapsed: qr.elapsed_ms, rows: qr.rows?.length || qr.rows_affected, sql: selectedSql });
      win.data.activeDockTab = qr.statement_type === 'PL/SQL' ? 'dbms_output' : 'data_grid';
      updateStatusBar(`Elapsed: ${qr.elapsed_ms} ms | Rows: ${qr.rows?.length || qr.rows_affected}`);
      await refreshSessions();
      renderActiveWindow();
    } else if (kind === 'script') {
      const sr = await api(`/api/sessions/${s.session_id}/execute-script`, { method: 'POST', body: JSON.stringify({ sql: selectedSql, binds }) });
      win.data.lastScriptResult = sr;
      if (sr.dbms_output?.length) win.data.dbmsOutput.push(...sr.dbms_output);
      win.data.messages.push(`[${new Date().toLocaleTimeString()}] Script executed: ${sr.statements.length} statement(s), ${sr.error_count} error(s) in ${sr.total_elapsed_ms} ms`);
      win.data.activeDockTab = 'script_output';
      updateStatusBar(`Script: ${sr.statements.length} stmts (${sr.total_elapsed_ms} ms)`);
      renderActiveWindow();
    } else if (kind === 'explain') {
      const ep = await api(`/api/sessions/${s.session_id}/explain`, { method: 'POST', body: JSON.stringify({ sql: selectedSql }) });
      win.data.lastExplain = ep;
      win.data.activeDockTab = 'explain_plan';
      win.data.messages.push(`[${new Date().toLocaleTimeString()}] Explain Plan generated (${ep.nodes.length} steps, ${ep.elapsed_ms} ms)`);
      renderActiveWindow();
    }
  } catch (e) {
    win.data.messages.push(`[${new Date().toLocaleTimeString()}] ERROR: ${e.message}`);
    win.data.activeDockTab = 'messages';
    toast(e.message, 'err');
    renderActiveWindow();
  }
}

async function editorOp(op) {
  const win = activeWindow();
  if (!win || win.kind !== 'editor') return;
  const ta = document.getElementById('ed-textarea');
  if (!ta) return;
  const activeTab = win.data.tabs.find(t => t.id === win.data.activeTabId);
  if (op === 'format' || op === 'format_case') {
    const res = await api('/api/sql/format', { method: 'POST', body: JSON.stringify({ sql: ta.value, uppercase_keywords: state.options?.uppercase_keywords !== false, case_only: op === 'format_case' }) });
    ta.value = res.sql;
  } else if (op === 'upper' || op === 'lower' || op === 'initcap') {
    const res = await api('/api/sql/case', { method: 'POST', body: JSON.stringify({ sql: ta.value, mode: op }) });
    ta.value = res.sql;
  } else if (op === 'comment') {
    ta.value = ta.value.split('\n').map(l => `-- ${l}`).join('\n');
  } else if (op === 'uncomment') {
    ta.value = ta.value.split('\n').map(l => l.replace(/^\s*--\s?/, '')).join('\n');
  } else if (op === 'strip_code') {
    const res = await api('/api/sql/strip-code', { method: 'POST', body: JSON.stringify({ sql: ta.value }) });
    ta.value = res.sql;
  } else if (op === 'fullscreen') {
    win.data.fullscreen = !win.data.fullscreen;
    renderActiveWindow();
    return;
  }
  activeTab.sql = ta.value;
  ta.dispatchEvent(new Event('input'));
}

function switchEditorDesktop(mode) {
  const win = activeWindow();
  if (!win || win.kind !== 'editor') return;
  win.data.desktopMode = mode;
  win.data.activeDockTab = mode === 'PLSQL' ? 'call_stack' : 'data_grid';
  renderActiveWindow();
  toast(`Switched Editor Desktop to ${mode} layout (Active tab: ${mode === 'PLSQL' ? 'Call Stack' : 'Data Grid'})`);
}

function toggleEditorBreakpoint() {
  const win = activeWindow();
  const ta = document.getElementById('ed-textarea');
  if (!win || win.kind !== 'editor' || !ta) return;
  const ln = ta.value.slice(0, ta.selectionStart).split('\n').length;
  const idx = win.data.breakpoints.indexOf(ln);
  if (idx >= 0) win.data.breakpoints.splice(idx, 1);
  else win.data.breakpoints.push(ln);
  renderActiveWindow();
}

function addEditorWatch() {
  const win = activeWindow();
  if (!win || win.kind !== 'editor') return;
  const expr = prompt('Watch variable/expression:', 'v_count');
  if (!expr) return;
  win.data.watches.push({ expr, value: '<pending execution>' });
  renderEditorDockBody(win);
}

// =========================================================================
// 2. SCHEMA BROWSER (TFRMOBJECTS.dfm + 55 RHS Object Types & Exact Active Tabs)
// =========================================================================
const SB_OBJECT_TYPES = [
  'TABLES', 'VIEWS', 'INDEXES', 'PROCEDURES', 'FUNCTIONS', 'PACKAGES', 'PACKAGE BODIES',
  'TRIGGERS', 'SEQUENCES', 'SYNONYMS', 'MATERIALIZED VIEWS', 'MVIEW LOGS', 'TYPES', 'TYPE BODIES',
  'CONSTRAINTS', 'DB LINKS', 'DIRECTORIES', 'JOBS', 'SCHEDULER JOBS', 'JOB CLASSES', 'PROGRAMS',
  'SCHEDULES', 'CHAINS', 'WINDOWS', 'WINDOW GROUPS', 'QUEUES', 'QUEUE TABLES', 'TRANSFORMATIONS',
  'USERS', 'ROLES', 'PROFILES', 'SYSTEM PRIVILEGES', 'TABLESPACES', 'SEGMENTS', 'CLUSTERS',
  'CONTEXTS', 'CREDENTIALS', 'DIMENSIONS', 'EDITIONS', 'FLASHBACK ARCHIVES', 'JAVA SOURCES',
  'LIBRARIES', 'POLICIES', 'POLICY GROUPS', 'AUDIT POLICIES', 'UNIFIED AUDIT POLICIES',
  'REDACTION POLICIES', 'REFRESH GROUPS', 'RESOURCE PLANS', 'RESOURCE CONSUMER GROUPS',
  'CDB RESOURCE PLANS', 'ANALYTIC VIEWS', 'ATTRIBUTE DIMENSIONS', 'HIERARCHIES', 'ZONE MAPS',
  'RECYCLE BIN', 'INVALID OBJECTS'
];

async function renderSchemaBrowser(container, win) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  const schemasRes = await api(`/api/sessions/${s.session_id}/schemas`);
  const schemas = schemasRes.schemas || ['HR', 'SCOTT', 'SALES', 'SYS'];
  if (!schemas.includes(d.schema)) d.schema = schemas[0];

  const objsRes = await api(`/api/sessions/${s.session_id}/objects?schema=${encodeURIComponent(d.schema)}&object_type=${encodeURIComponent(d.objectType)}&filter=${encodeURIComponent(d.filter)}`);
  d.objects = objsRes.objects || [];

  const renderStylePicker = () => `
    <select id="sb-style-sel" class="mini-select" title="LHS Display Style">
      <option value="dropdown" ${d.style === 'dropdown' ? 'selected' : ''}>Style: Dropdown</option>
      <option value="tabbed_multi" ${d.style === 'tabbed_multi' ? 'selected' : ''}>Style: Tabbed (Multi-line)</option>
      <option value="tabbed_single" ${d.style === 'tabbed_single' ? 'selected' : ''}>Style: Tabbed (Single row)</option>
      <option value="treeview" ${d.style === 'treeview' ? 'selected' : ''}>Style: Treeview</option>
    </select>
  `;

  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="editor-subbar">
        ${renderStylePicker()}
        <button class="mini-btn" id="sb-refresh-all">↻ Refresh All</button>
        <button class="mini-btn" id="sb-compile-inv">🛠 Compile Invalid</button>
        <button class="mini-btn" id="sb-toggle-rhs">${d.showRhs ? '◧ Hide RHS (F12)' : '◨ Show RHS (F12)'}</button>
        <button class="mini-btn" id="sb-send-editor">📝 Send to Editor</button>
        <button class="mini-btn" id="sb-add-fav">★ Add to Favorites</button>
      </div>
      <div class="split-h">
        <aside class="sb-lhs">
          <div class="sb-controls">
            <select id="sb-schema-sel">
              ${schemas.map(sc => `<option value="${esc(sc)}" ${sc === d.schema ? 'selected' : ''}>Schema: ${esc(sc)}</option>`).join('')}
            </select>
            ${d.style === 'dropdown' ? `
              <select id="sb-type-sel">
                ${SB_OBJECT_TYPES.map(t => `<option value="${esc(t)}" ${t === d.objectType ? 'selected' : ''}>${esc(t)}</option>`).join('')}
              </select>
            ` : `
              <div class="tab-headers" style="flex-wrap:${d.style === 'tabbed_multi' ? 'wrap' : 'nowrap'};max-height:92px;overflow:auto;">
                ${SB_OBJECT_TYPES.map(t => `<button class="tab-btn ${t === d.objectType ? 'active' : ''}" data-sb-type="${esc(t)}">${esc(t)}</button>`).join('')}
              </div>
            `}
            <input id="sb-filter" type="text" value="${esc(d.filter)}" placeholder="Quick filter objects..." />
          </div>
          <div class="obj-list" id="sb-obj-list">
            ${d.objects.length ? d.objects.map(o => `
              <div class="obj-row ${d.selectedObject?.name === o.name ? 'selected' : ''}" data-obj-name="${esc(o.name)}" data-obj-type="${esc(o.object_type)}">
                <span>${esc(o.name)}</span>
                <span class="obj-badge ${o.status !== 'VALID' && o.status !== 'OPEN' && o.status !== 'ONLINE' ? 'invalid' : ''}">${esc(o.status)}</span>
              </div>
            `).join('') : '<div style="padding:12px;color:var(--text-muted);">No objects found.</div>'}
          </div>
        </aside>
        <section class="sb-rhs ${d.showRhs ? '' : 'hidden'}" id="sb-rhs">
          <div style="padding:16px;color:var(--text-muted);">Select an object on the left to inspect its Toad RHS tabs.</div>
        </section>
      </div>
    </div>
  `;

  document.getElementById('sb-style-sel').onchange = (e) => { d.style = e.target.value; renderSchemaBrowser(container, win); };
  document.getElementById('sb-schema-sel').onchange = (e) => { d.schema = e.target.value; d.selectedObject = null; d.detail = null; renderSchemaBrowser(container, win); };
  const typeSel = document.getElementById('sb-type-sel');
  if (typeSel) typeSel.onchange = (e) => { d.objectType = e.target.value; d.selectedObject = null; d.detail = null; renderSchemaBrowser(container, win); };
  container.querySelectorAll('[data-sb-type]').forEach(b => {
    b.onclick = () => { d.objectType = b.dataset.sbType; d.selectedObject = null; d.detail = null; renderSchemaBrowser(container, win); };
  });
  document.getElementById('sb-filter').oninput = (e) => { d.filter = e.target.value; renderSchemaBrowser(container, win); };
  document.getElementById('sb-refresh-all').onclick = () => renderSchemaBrowser(container, win);
  document.getElementById('sb-toggle-rhs').onclick = () => { d.showRhs = !d.showRhs; renderSchemaBrowser(container, win); };
  document.getElementById('sb-compile-inv').onclick = async () => {
    const res = await api(`/api/sessions/${s.session_id}/objects/compile-invalid`, { method: 'POST', body: JSON.stringify({ schema: d.schema }) });
    toast(res.message || `Compiled ${res.compiled} object(s)`, 'ok');
    renderSchemaBrowser(container, win);
  };
  document.getElementById('sb-send-editor').onclick = () => {
    if (!d.detail) return toast('Select an object first', 'err');
    const codeTab = d.detail.tabs.find(t => t.kind === 'code');
    const sql = codeTab?.text || `SELECT * FROM ${d.schema}.${d.detail.name};`;
    openWindow('editor', { forceNew: true, initialSql: sql });
  };
  document.getElementById('sb-add-fav').onclick = async () => {
    if (!d.selectedObject) return toast('Select an object first', 'err');
    await api('/api/favorites', { method: 'POST', body: JSON.stringify({ folder: 'Default', schema: d.schema, object_type: d.selectedObject.object_type, object_name: d.selectedObject.name }) });
    toast(`Added ${d.schema}.${d.selectedObject.name} to Favorites`, 'ok');
  };

  container.querySelectorAll('.obj-row').forEach(el => {
    el.onclick = () => loadSchemaObjectDetail(win, el.dataset.objName, el.dataset.objType);
  });

  if (d.selectedObject && d.objects.some(o => o.name === d.selectedObject.name)) {
    renderSchemaRhs(win);
  } else if (d.objects.length) {
    loadSchemaObjectDetail(win, d.objects[0].name, d.objects[0].object_type);
  }
}

async function loadSchemaObjectDetail(win, name, objectType) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  d.selectedObject = { name, object_type: objectType };
  document.querySelectorAll('#sb-obj-list .obj-row').forEach(el => el.classList.toggle('selected', el.dataset.objName === name));
  const detail = await api(`/api/sessions/${s.session_id}/objects/detail?schema=${encodeURIComponent(d.schema)}&object_type=${encodeURIComponent(objectType)}&name=${encodeURIComponent(name)}`);
  d.detail = detail;
  d.activeRhsTab = detail.active_tab; // EXACT Toad default active RHS tab!
  renderSchemaRhs(win);
}

function renderSchemaRhs(win) {
  const rhs = document.getElementById('sb-rhs');
  const d = win.data;
  if (!rhs || !d.detail) return;
  const det = d.detail;
  const tab = det.tabs.find(t => t.tab_id === d.activeRhsTab) || det.tabs[0];

  rhs.innerHTML = `
    <div style="padding:6px 10px;background:var(--surface-2);border-bottom:1px solid var(--border);display:flex;justify-content:space-between;align-items:center;">
      <strong>${esc(det.object_type)}: ${esc(det.owner)}.${esc(det.name)}</strong>
      <span style="font-size:11px;color:var(--text-muted);">${det.tabs.length} Toad RHS Tabs (Default Active: ${esc(det.active_tab)})</span>
    </div>
    <div class="tab-headers">
      ${det.tabs.map(t => `<button class="tab-btn ${t.tab_id === tab.tab_id ? 'active' : ''}" data-rhs-tab="${esc(t.tab_id)}">${esc(t.label)}</button>`).join('')}
    </div>
    <div class="dock-body" id="sb-rhs-body"></div>
  `;

  rhs.querySelectorAll('[data-rhs-tab]').forEach(b => {
    b.onclick = () => { d.activeRhsTab = b.dataset.rhsTab; renderSchemaRhs(win); };
  });

  const body = document.getElementById('sb-rhs-body');
  if (tab.kind === 'code') {
    body.innerHTML = `
      <div style="margin-bottom:6px;display:flex;gap:6px;">
        <button class="mini-btn" id="rhs-copy-ddl">📋 Copy DDL</button>
        <button class="mini-btn" id="rhs-load-ed">📝 Load in Editor</button>
      </div>
      <pre class="code-view">${esc(tab.text || '')}</pre>
    `;
    document.getElementById('rhs-copy-ddl').onclick = () => { navigator.clipboard?.writeText(tab.text || ''); toast('Copied DDL to clipboard'); };
    document.getElementById('rhs-load-ed').onclick = () => openWindow('editor', { forceNew: true, initialSql: tab.text || '' });
  } else if (tab.kind === 'kv') {
    body.innerHTML = renderDataGridHtml([{ name: 'Property' }, { name: 'Value' }], tab.kv.map(([k, v]) => [k, v]), { compact: true });
  } else {
    const isDataTab = tab.tab_id === 'data' && det.object_type === 'TABLE';
    body.innerHTML = `
      ${isDataTab ? `
        <div style="margin-bottom:6px;display:flex;gap:6px;align-items:center;">
          <button class="mini-btn" id="sb-data-insert">+ Insert Row</button>
          <button class="mini-btn" id="sb-data-edit">✎ Edit First Row</button>
          <button class="mini-btn" id="sb-data-export">⬇ Export CSV</button>
          <span style="font-size:11px;color:var(--text-muted);">${tab.rows.length} row(s) — Double-click any row to edit</span>
        </div>
      ` : ''}
      ${renderDataGridHtml(tab.columns, tab.rows, { compact: true })}
    `;
    if (isDataTab) {
      document.getElementById('sb-data-export').onclick = () => exportRowsAs(tab.columns, tab.rows, 'csv', det.name);
      document.getElementById('sb-data-insert').onclick = () => openRowEditModal(det.owner, det.name, tab.columns, null, () => loadSchemaObjectDetail(win, det.name, det.object_type));
      document.getElementById('sb-data-edit').onclick = () => {
        if (tab.rows.length) openRowEditModal(det.owner, det.name, tab.columns, tab.rows[0], () => loadSchemaObjectDetail(win, det.name, det.object_type));
      };
      body.querySelectorAll('tbody tr').forEach((tr, ri) => {
        tr.ondblclick = () => openRowEditModal(det.owner, det.name, tab.columns, tab.rows[ri], () => loadSchemaObjectDetail(win, det.name, det.object_type));
      });
    }
  }
}

function openRowEditModal(schema, table, columns, existingRow, onDone) {
  const s = requireSession(); if (!s) return;
  const isInsert = !existingRow;
  const pkCol = columns[0].name;
  const pkVal = existingRow ? existingRow[0] : null;
  const fieldsHtml = columns.map((c, i) => `
    <label>${esc(c.name)}:</label>
    <input type="text" data-col="${esc(c.name)}" value="${existingRow && existingRow[i] !== null ? esc(existingRow[i]) : ''}" />
  `).join('');
  openGenericModal(
    `${isInsert ? 'Insert Row' : 'Edit Row'} — ${schema}.${table}`,
    `<div class="form-grid-2">${fieldsHtml}</div>`,
    [
      ...(!isInsert ? [{
        label: '🗑 Delete Row', cls: 'btn-danger', onclick: async () => {
          await api(`/api/sessions/${s.session_id}/objects/edit-row`, { method: 'POST', body: JSON.stringify({ schema, table, action: 'delete', pk_col: pkCol, pk_val: pkVal, values: {} }) });
          closeGenericModal();
          toast('Row deleted', 'ok');
          onDone();
        }
      }] : []),
      {
        label: '✔ Post Change', cls: 'btn-primary', onclick: async () => {
          const values = {};
          document.querySelectorAll('#gm-body input[data-col]').forEach(inp => {
            const v = inp.value;
            values[inp.dataset.col] = v === '' ? null : (Number.isFinite(Number(v)) && v.trim() !== '' ? Number(v) : v);
          });
          await api(`/api/sessions/${s.session_id}/objects/edit-row`, {
            method: 'POST',
            body: JSON.stringify({ schema, table, action: isInsert ? 'insert' : 'update', pk_col: pkCol, pk_val: pkVal, values })
          });
          closeGenericModal();
          toast(`Row ${isInsert ? 'inserted' : 'updated'}`, 'ok');
          onDone();
        }
      }
    ]
  );
}

// =========================================================================
// 3. SESSION BROWSER (TSESSIONBROWSERFORM.dfm — Exact Top + 11 Detail Tabs)
// =========================================================================
async function renderSessionBrowser(container, win) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  d.payload = await api(`/api/sessions/${s.session_id}/session-browser?filter=${encodeURIComponent(d.filter)}`);
  const sessRows = d.payload.sessions?.rows || [];
  if (!d.selectedSid && sessRows.length) d.selectedSid = sessRows[0][0];
  if (d.selectedSid) {
    d.detail = await api(`/api/sessions/${s.session_id}/session-browser/${d.selectedSid}`).catch(() => null);
  }

  const topTabs = [
    { id: 'sessions', label: 'Sessions' },
    { id: 'locks', label: 'Locks' },
    { id: 'rbs_usage', label: 'RBS Usage' },
    { id: 'waits', label: 'Waits' },
  ];
  const detailTabs = [
    { id: 'session', label: 'Session' },
    { id: 'process', label: 'Process' },
    { id: 'io', label: 'IO' },
    { id: 'waits', label: 'Waits' },
    { id: 'current_statement', label: 'Current Statement' },
    { id: 'open_cursors', label: 'Open Cursors' },
    { id: 'access', label: 'Access' },
    { id: 'locks', label: 'Locks' },
    { id: 'rbs', label: 'RBS Usage' },
    { id: 'long_ops', label: 'Long Ops' },
    { id: 'statistics', label: 'Statistics' },
  ];

  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="editor-subbar">
        <button class="mini-btn" id="sess-refresh">↻ Refresh</button>
        <select id="sess-preset" class="mini-select">
          <option value="">Filter Preset: All Sessions</option>
          <option value="preset:toad" ${d.filter === 'preset:toad' ? 'selected' : ''}>TOAD / VOAD</option>
          <option value="preset:active" ${d.filter === 'preset:active' ? 'selected' : ''}>ACTIVE Only</option>
          <option value="preset:wait_lock" ${d.filter === 'preset:wait_lock' ? 'selected' : ''}>WAIT FOR LOCK</option>
          <option value="preset:last_call_10m" ${d.filter === 'preset:last_call_10m' ? 'selected' : ''}>LAST CALL &gt; 10 MIN</option>
        </select>
        <input id="sess-qfilter" type="text" value="${d.filter.startsWith('preset:') ? '' : esc(d.filter)}" placeholder="Quick filter user/machine/SID..." />
        <span class="tb-sep"></span>
        <button class="mini-btn" data-sact="disconnect">⏏ Disconnect</button>
        <button class="mini-btn btn-danger" data-sact="kill">☠ Kill Session</button>
        <button class="mini-btn" data-sact="cancel_sql">⏹ Cancel SQL</button>
        <button class="mini-btn" data-sact="start_trace">▶ Start Trace</button>
        <button class="mini-btn" data-sact="stop_trace">⏹ Stop Trace</button>
      </div>
      <div class="tab-headers">
        ${topTabs.map(t => `<button class="tab-btn ${d.topTab === t.id ? 'active' : ''}" data-top-tab="${t.id}">${t.label}</button>`).join('')}
      </div>
      <div style="flex:1;overflow:auto;display:flex;flex-direction:column;padding:6px;" id="sess-top-body">
        ${renderDataGridHtml(d.payload[d.topTab]?.columns || [], d.payload[d.topTab]?.rows || [], { compact: true })}
      </div>
      <div style="height:44%;border-top:2px solid var(--border-strong);display:flex;flex-direction:column;overflow:hidden;">
        <div class="tab-headers">
          ${detailTabs.map(t => `<button class="tab-btn ${d.detailTab === t.id ? 'active' : ''}" data-det-tab="${t.id}">${t.label}</button>`).join('')}
        </div>
        <div class="dock-body" id="sess-det-body"></div>
      </div>
    </div>
  `;

  document.getElementById('sess-refresh').onclick = () => renderSessionBrowser(container, win);
  document.getElementById('sess-preset').onchange = (e) => { d.filter = e.target.value; renderSessionBrowser(container, win); };
  document.getElementById('sess-qfilter').onkeydown = (e) => { if (e.key === 'Enter') { d.filter = e.target.value; renderSessionBrowser(container, win); } };
  container.querySelectorAll('[data-top-tab]').forEach(b => b.onclick = () => { d.topTab = b.dataset.topTab; renderSessionBrowser(container, win); });
  container.querySelectorAll('[data-det-tab]').forEach(b => b.onclick = () => { d.detailTab = b.dataset.detTab; renderSessionDetailPane(win); container.querySelectorAll('[data-det-tab]').forEach(x => x.classList.toggle('active', x.dataset.detTab === d.detailTab)); });
  container.querySelectorAll('[data-sact]').forEach(b => {
    b.onclick = async () => {
      const row = sessRows.find(r => r[0] === d.selectedSid);
      if (!row) return toast('Select a session row first', 'err');
      const r = await api(`/api/sessions/${s.session_id}/session-browser/action`, { method: 'POST', body: JSON.stringify({ sid: row[0], serial: row[1], action: b.dataset.sact }) });
      toast(r.message, 'ok');
      renderSessionBrowser(container, win);
    };
  });
  container.querySelectorAll('#sess-top-body tbody tr').forEach((tr, ri) => {
    const r = (d.payload[d.topTab]?.rows || [])[ri];
    if (d.topTab === 'sessions' && r) {
      if (r[0] === d.selectedSid) tr.classList.add('selected');
      tr.onclick = async () => {
        d.selectedSid = r[0];
        d.detail = await api(`/api/sessions/${s.session_id}/session-browser/${d.selectedSid}`);
        container.querySelectorAll('#sess-top-body tbody tr').forEach(x => x.classList.remove('selected'));
        tr.classList.add('selected');
        renderSessionDetailPane(win);
      };
    }
  });
  renderSessionDetailPane(win);
}

function renderSessionDetailPane(win) {
  const el = document.getElementById('sess-det-body');
  const det = win.data.detail;
  if (!el || !det) return;
  switch (win.data.detailTab) {
    case 'session': el.innerHTML = renderDataGridHtml([{ name: 'Session Attribute' }, { name: 'Value' }], det.session_kv || [], { compact: true }); break;
    case 'process': el.innerHTML = renderDataGridHtml([{ name: 'Process Attribute' }, { name: 'Value' }], det.process_kv || [], { compact: true }); break;
    case 'io': el.innerHTML = renderDataGridHtml([{ name: 'I/O Metric' }, { name: 'Value' }], det.io_kv || [], { compact: true }); break;
    case 'current_statement':
      el.innerHTML = `<div style="margin-bottom:4px;"><button class="mini-btn" id="load-cur-sql">📝 Load in Editor</button></div><pre class="code-view">${esc(det.current_statement || '(No active SQL)')}</pre>`;
      document.getElementById('load-cur-sql').onclick = () => openWindow('editor', { forceNew: true, initialSql: det.current_statement || '' });
      break;
    case 'open_cursors': el.innerHTML = renderDataGridHtml(det.open_cursors?.columns || [], det.open_cursors?.rows || [], { compact: true }); break;
    case 'access': el.innerHTML = renderDataGridHtml(det.access?.columns || [], det.access?.rows || [], { compact: true }); break;
    case 'locks': el.innerHTML = renderDataGridHtml(det.locks?.columns || [], det.locks?.rows || [], { compact: true }); break;
    case 'long_ops': el.innerHTML = renderDataGridHtml(det.long_ops?.columns || [], det.long_ops?.rows || [], { compact: true }); break;
    case 'statistics': el.innerHTML = renderDataGridHtml(det.statistics?.columns || [], det.statistics?.rows || [], { compact: true }); break;
    default: el.innerHTML = renderDataGridHtml(win.data.payload[win.data.detailTab === 'rbs' ? 'rbs_usage' : 'waits']?.columns || [], win.data.payload[win.data.detailTab === 'rbs' ? 'rbs_usage' : 'waits']?.rows || [], { compact: true }); break;
  }
}

// =========================================================================
// 4. DATABASE BROWSER (TDBROWSERFORM — 12 Tabs, Pluggable DBs Active)
// =========================================================================
async function renderDatabaseBrowser(container, win) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  d.payload = await api(`/api/sessions/${s.session_id}/database-browser`);
  const tabs = [
    ['overview', 'Overview'], ['pluggable', 'Pluggable DBs'], ['instance', 'Instance'], ['database', 'Database'],
    ['options', 'Options'], ['parameters', 'Parameters'], ['redo_logs', 'Redo Logs']
  ];
  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="tab-headers">
        ${tabs.map(([id, lbl]) => `<button class="tab-btn ${d.activeTab === id ? 'active' : ''}" data-db-tab="${id}">${lbl}</button>`).join('')}
      </div>
      <div class="dock-body" id="db-browser-body"></div>
    </div>
  `;
  container.querySelectorAll('[data-db-tab]').forEach(b => b.onclick = () => { d.activeTab = b.dataset.dbTab; renderDatabaseBrowser(container, win); });
  const body = document.getElementById('db-browser-body');
  const p = d.payload;
  if (d.activeTab === 'overview' && p.overview) {
    const o = p.overview;
    body.innerHTML = `
      <div class="kpi-grid">
        <div class="kpi-card"><div class="kpi-label">SGA Usage</div><div class="kpi-val">${o.sga_used_mb} / ${o.sga_total_mb} MB</div></div>
        <div class="kpi-card"><div class="kpi-label">PGA Usage</div><div class="kpi-val">${o.pga_used_mb} / ${o.pga_target_mb} MB</div></div>
        <div class="kpi-card"><div class="kpi-label">Buffer Cache Hit</div><div class="kpi-val">${o.buffer_cache_hit}%</div></div>
        <div class="kpi-card"><div class="kpi-label">Library Cache Hit</div><div class="kpi-val">${o.library_cache_hit}%</div></div>
        <div class="kpi-card"><div class="kpi-label">Active Sessions</div><div class="kpi-val">${o.active_sessions} / ${o.total_sessions}</div></div>
        <div class="kpi-card"><div class="kpi-label">Uptime</div><div class="kpi-val">${esc(o.uptime)}</div></div>
      </div>
    `;
  } else {
    const key = d.activeTab === 'pluggable' ? 'pluggable_dbs' : d.activeTab;
    const g = p[key] || { columns: [], rows: [] };
    body.innerHTML = renderDataGridHtml(g.columns, g.rows, { compact: true });
  }
}

// =========================================================================
// 5. TABLESPACES (TFRMTABLESPACES — 5 Tabs, Space Active)
// =========================================================================
async function renderTablespaces(container, win) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  d.payload = await api(`/api/sessions/${s.session_id}/tablespaces`);
  const tabs = [['space', 'Space'], ['files', 'Files'], ['objects', 'Objects'], ['space_history', 'Space History'], ['io_history', 'IO History']];
  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="tab-headers">
        ${tabs.map(([id, lbl]) => `<button class="tab-btn ${d.activeTab === id ? 'active' : ''}" data-ts-tab="${id}">${lbl}</button>`).join('')}
      </div>
      <div class="dock-body" id="ts-body"></div>
    </div>
  `;
  container.querySelectorAll('[data-ts-tab]').forEach(b => b.onclick = () => { d.activeTab = b.dataset.tsTab; renderTablespaces(container, win); });
  const body = document.getElementById('ts-body');
  const p = d.payload;
  if (d.activeTab === 'space') {
    const rows = p.space?.rows || [];
    const bars = rows.map(r => {
      const pct = Number(r[6] || 0);
      const cls = pct >= 85 ? 'crit' : pct >= 70 ? 'warn' : '';
      return `<div class="kpi-card">
        <div style="display:flex;justify-content:space-between;"><strong>${esc(r[0])}</strong><span>${pct}%</span></div>
        <div class="bar-track" style="margin:6px 0;"><div class="bar-fill ${cls}" style="width:${Math.min(100, pct)}%"></div></div>
        <div style="font-size:11px;color:var(--text-muted);">${r[4]} / ${r[3]} MB (${esc(r[2])})</div>
      </div>`;
    }).join('');
    body.innerHTML = `<div class="kpi-grid">${bars}</div>` + renderDataGridHtml(p.space?.columns || [], rows, { compact: true });
  } else if (d.activeTab === 'files' || d.activeTab === 'objects') {
    body.innerHTML = renderDataGridHtml(p[d.activeTab]?.columns || [], p[d.activeTab]?.rows || [], { compact: true });
  } else if (d.activeTab === 'space_history') {
    const h = p.space_history || [];
    const cols = h.length ? Object.keys(h[0]).map(name => ({ name })) : [];
    body.innerHTML = renderDataGridHtml(cols, h.map(o => cols.map(c => o[c.name])), { compact: true });
  } else {
    const h = p.io_history || [];
    const cols = h.length ? Object.keys(h[0]).map(name => ({ name })) : [];
    body.innerHTML = renderDataGridHtml(cols, h.map(o => cols.map(c => o[c.name])), { compact: true });
  }
}

// =========================================================================
// 6. DB HEALTH CHECK (TDBHEALTHCHECKFORM — 5 Tabs, Report Output Active)
// =========================================================================
async function renderHealthCheck(container, win) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  if (!d.run) {
    d.run = await api(`/api/sessions/${s.session_id}/health-check`, { method: 'POST', body: JSON.stringify({}) });
  }
  const hRes = await api('/api/health-runs');
  d.history = hRes.runs || [];

  const tabs = [['checks', 'Checks'], ['settings', 'Settings'], ['schemas', 'Schemas'], ['report', 'Report Output'], ['diffs', 'Diffs Since Last Run']];
  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="editor-subbar">
        <button class="tb-btn primary" id="hc-run">▶ Generate Health Check Report</button>
        <span style="font-size:12px;">Last Run: <strong>${esc(d.run.timestamp.slice(0, 19).replace('T', ' '))}</strong> — ✅ ${d.run.summary_ok} OK · ⚠ ${d.run.summary_warn} Warning · 🚨 ${d.run.summary_crit} Critical</span>
      </div>
      <div class="tab-headers">
        ${tabs.map(([id, lbl]) => `<button class="tab-btn ${d.activeTab === id ? 'active' : ''}" data-hc-tab="${id}">${lbl}</button>`).join('')}
      </div>
      <div class="dock-body" id="hc-body"></div>
    </div>
  `;
  document.getElementById('hc-run').onclick = async () => {
    d.run = await api(`/api/sessions/${s.session_id}/health-check`, { method: 'POST', body: JSON.stringify({}) });
    d.activeTab = 'report';
    toast('DB Health Check report generated', 'ok');
    renderHealthCheck(container, win);
  };
  container.querySelectorAll('[data-hc-tab]').forEach(b => b.onclick = () => { d.activeTab = b.dataset.hcTab; renderHealthCheck(container, win); });
  const body = document.getElementById('hc-body');
  if (d.activeTab === 'report' || d.activeTab === 'checks') {
    body.innerHTML = `
      <div class="grid-scroll">
        <table class="data-table compact">
          <thead><tr><th>Severity</th><th>Category</th><th>Check Name</th><th>Observed</th><th>Threshold</th><th>Recommendation</th></tr></thead>
          <tbody>
            ${d.run.items.map(it => `
              <tr>
                <td><span class="sev-badge sev-${esc(it.severity)}">${esc(it.severity)}</span></td>
                <td>${esc(it.category)}</td>
                <td><strong>${esc(it.name)}</strong></td>
                <td>${esc(it.observed)}</td>
                <td>${esc(it.threshold)}</td>
                <td>${esc(it.recommendation)}</td>
              </tr>
            `).join('')}
          </tbody>
        </table>
      </div>
    `;
  } else if (d.activeTab === 'diffs') {
    body.innerHTML = renderDataGridHtml(
      [{ name: 'Run Timestamp' }, { name: 'Database' }, { name: 'OK' }, { name: 'Warnings' }, { name: 'Critical' }],
      d.history.map(r => [r.timestamp.slice(0, 19).replace('T', ' '), r.database, r.summary_ok, r.summary_warn, r.summary_crit]),
      { compact: true }
    );
  } else {
    body.innerHTML = '<div style="padding:12px;">Health Check configured to evaluate all user schemas excluding SYS/SYSTEM unless DBA mode is active.</div>';
  }
}

// =========================================================================
// 7. COMPARE SCHEMAS / COMPARE DATA / OBJECT SEARCH / EXPORT DDL
// =========================================================================
async function renderCompareSchemas(container, win) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  const schemas = (await api(`/api/sessions/${s.session_id}/schemas`)).schemas || ['HR', 'SCOTT', 'SALES'];
  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="editor-subbar">
        <label>Source Schema: <select id="cs-src">${schemas.map(x => `<option ${x === d.source ? 'selected' : ''}>${x}</option>`).join('')}</select></label>
        <label>Target Schema: <select id="cs-tgt">${schemas.map(x => `<option ${x === d.target ? 'selected' : ''}>${x}</option>`).join('')}</select></label>
        <button class="tb-btn primary" id="cs-run">⚖️ Compare Schemas</button>
      </div>
      <div class="tab-headers">
        <button class="tab-btn ${d.resultSubTab === 'details' ? 'active' : ''}" data-cs-sub="details">Difference Details</button>
        <button class="tab-btn ${d.resultSubTab === 'summary' ? 'active' : ''}" data-cs-sub="summary">Difference Summary</button>
        <button class="tab-btn ${d.resultSubTab === 'script' ? 'active' : ''}" data-cs-sub="script">Sync Script</button>
      </div>
      <div class="dock-body" id="cs-body"></div>
    </div>
  `;
  document.getElementById('cs-src').onchange = (e) => { d.source = e.target.value; };
  document.getElementById('cs-tgt').onchange = (e) => { d.target = e.target.value; };
  document.getElementById('cs-run').onclick = async () => {
    d.result = await api(`/api/sessions/${s.session_id}/compare-schemas`, { method: 'POST', body: JSON.stringify({ source_schema: d.source, target_schema: d.target }) });
    toast(`Compared ${d.source} vs ${d.target}`, 'ok');
    renderCompareSchemas(container, win);
  };
  container.querySelectorAll('[data-cs-sub]').forEach(b => b.onclick = () => { d.resultSubTab = b.dataset.csSub; renderCompareSchemas(container, win); });
  const body = document.getElementById('cs-body');
  if (!d.result) { body.innerHTML = '<div style="padding:12px;color:var(--text-muted);">Choose Source and Target schemas and click Compare Schemas.</div>'; return; }
  if (d.resultSubTab === 'script') {
    body.innerHTML = `<div style="margin-bottom:6px;"><button class="mini-btn" id="cs-to-ed">📝 Open Sync Script in Editor</button></div><pre class="code-view">${esc(d.result.sync_script)}</pre>`;
    document.getElementById('cs-to-ed').onclick = () => openWindow('editor', { forceNew: true, initialSql: d.result.sync_script });
  } else if (d.resultSubTab === 'summary') {
    body.innerHTML = renderDataGridHtml([{ name: 'Diff Category' }, { name: 'Count' }], Object.entries(d.result.summary), { compact: true });
  } else {
    body.innerHTML = renderDataGridHtml(
      [{ name: 'Type' }, { name: 'Object Name' }, { name: 'Diff' }, { name: 'Detail' }],
      d.result.items.map(i => [i.object_type, i.object_name, i.diff_kind, i.detail]),
      { compact: true }
    );
  }
}

async function renderCompareData(container, win) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="editor-subbar">
        <label>Source Table: <input id="cd-stbl" type="text" value="${esc(d.sourceTable)}" style="width:130px" /></label>
        <label>Target Table: <input id="cd-ttbl" type="text" value="${esc(d.targetTable)}" style="width:130px" /></label>
        <button class="tb-btn primary" id="cd-run">🔀 Compare Data (Row by Row)</button>
      </div>
      <div class="tab-headers">
        ${[['counts', 'Row Counts'], ['source_only', 'Source Only'], ['target_only', 'Target Only'], ['differences', 'Differences'], ['sync', 'Synchronization']].map(([id, lbl]) => `<button class="tab-btn ${d.rowSubTab === id ? 'active' : ''}" data-cd-sub="${id}">${lbl}</button>`).join('')}
      </div>
      <div class="dock-body" id="cd-body"></div>
    </div>
  `;
  document.getElementById('cd-run').onclick = async () => {
    d.sourceTable = document.getElementById('cd-stbl').value.trim();
    d.targetTable = document.getElementById('cd-ttbl').value.trim();
    d.result = await api(`/api/sessions/${s.session_id}/compare-data`, {
      method: 'POST',
      body: JSON.stringify({ source_schema: d.sourceSchema, source_table: d.sourceTable, target_schema: d.targetSchema, target_table: d.targetTable })
    });
    renderCompareData(container, win);
  };
  container.querySelectorAll('[data-cd-sub]').forEach(b => b.onclick = () => { d.rowSubTab = b.dataset.cdSub; renderCompareData(container, win); });
  const body = document.getElementById('cd-body');
  if (!d.result) { body.innerHTML = '<div style="padding:12px;color:var(--text-muted);">Specify Source & Target tables (e.g. EMPLOYEES vs EMP) and click Compare Data.</div>'; return; }
  const r = d.result;
  if (d.rowSubTab === 'counts') {
    body.innerHTML = `<div class="kpi-grid">
      <div class="kpi-card"><div class="kpi-label">Source Rows</div><div class="kpi-val">${r.source_count}</div></div>
      <div class="kpi-card"><div class="kpi-label">Target Rows</div><div class="kpi-val">${r.target_count}</div></div>
      <div class="kpi-card"><div class="kpi-label">Exact Matches</div><div class="kpi-val">${r.matches_count}</div></div>
      <div class="kpi-card"><div class="kpi-label">Source Only</div><div class="kpi-val">${r.source_only.length}</div></div>
      <div class="kpi-card"><div class="kpi-label">Differences</div><div class="kpi-val">${r.differences.length}</div></div>
    </div>`;
  } else if (d.rowSubTab === 'sync') {
    body.innerHTML = `<pre class="code-view">${esc(r.sync_script)}</pre>`;
  } else {
    body.innerHTML = `<pre class="code-view">${esc(JSON.stringify(r[d.rowSubTab] || [], null, 2))}</pre>`;
  }
}

async function renderObjectSearch(container, win) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="editor-subbar">
        <input id="os-term" type="text" value="${esc(d.term)}" placeholder="Search object names, columns, PL/SQL source..." style="width:260px;" />
        <label class="inline-chk"><input type="checkbox" id="os-obj" checked /> Object Names</label>
        <label class="inline-chk"><input type="checkbox" id="os-col" checked /> Column Names</label>
        <label class="inline-chk"><input type="checkbox" id="os-src" checked /> PL/SQL Source</label>
        <button class="tb-btn primary" id="os-go">🔍 Search</button>
      </div>
      <div class="dock-body">
        ${renderDataGridHtml(
          [{ name: 'Match In' }, { name: 'Owner' }, { name: 'Name' }, { name: 'Object Type' }, { name: 'Detail' }],
          d.results.map(r => [r.match_in, r.owner, r.name, r.object_type, r.detail]),
          { compact: true }
        )}
      </div>
    </div>
  `;
  const runSearch = async () => {
    d.term = document.getElementById('os-term').value.trim();
    const res = await api(`/api/sessions/${s.session_id}/object-search`, {
      method: 'POST',
      body: JSON.stringify({
        term: d.term,
        schemas: [],
        search_objects: document.getElementById('os-obj').checked,
        search_columns: document.getElementById('os-col').checked,
        search_source: document.getElementById('os-src').checked,
      })
    });
    d.results = res.results || [];
    renderObjectSearch(container, win);
  };
  document.getElementById('os-go').onclick = runSearch;
  document.getElementById('os-term').onkeydown = (e) => { if (e.key === 'Enter') runSearch(); };
}

async function renderExportDdl(container, win) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  const schemas = (await api(`/api/sessions/${s.session_id}/schemas`)).schemas || ['HR', 'SCOTT', 'SALES'];
  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="editor-subbar">
        <label>Schema: <select id="ex-schema">${schemas.map(x => `<option ${x === d.schema ? 'selected' : ''}>${x}</option>`).join('')}</select></label>
        <button class="tb-btn primary" id="ex-gen">📤 Generate DDL Script</button>
        <button class="mini-btn" id="ex-ed">📝 Send to Editor</button>
        <button class="mini-btn" id="ex-dl">⬇ Download .sql</button>
      </div>
      <div class="dock-body">
        <pre class="code-view">${esc(d.ddl || '-- Click Generate DDL Script to export complete Oracle schema DDL.')}</pre>
      </div>
    </div>
  `;
  document.getElementById('ex-schema').onchange = (e) => { d.schema = e.target.value; };
  document.getElementById('ex-gen').onclick = async () => {
    const res = await api(`/api/sessions/${s.session_id}/export-ddl`, { method: 'POST', body: JSON.stringify({ schema: d.schema, object_types: [], object_names: [] }) });
    d.ddl = res.ddl;
    toast(`Generated DDL for ${d.schema}`, 'ok');
    renderExportDdl(container, win);
  };
  document.getElementById('ex-ed').onclick = () => d.ddl && openWindow('editor', { forceNew: true, initialSql: d.ddl });
  document.getElementById('ex-dl').onclick = () => d.ddl && downloadText(`${d.schema}_ddl.sql`, d.ddl);
}

// =========================================================================
// 8. TNSNAMES / SQLNET / LDAP EDITOR + SPOOL SQL + SCRIPT MANAGER + OPTIONS
// =========================================================================
async function renderTnsEditor(container, win) {
  const d = win.data;
  const res = await api(`/api/network/file/${encodeURIComponent(d.file)}`);
  d.path = res.path;
  d.content = res.content;
  const tnsRes = await api('/api/network/tns');
  const entries = tnsRes.entries || [];

  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="tab-headers">
        ${[['tnsnames', 'tnsnames.ora'], ['sqlnet', 'sqlnet.ora'], ['ldap', 'ldap.ora']].map(([k, lbl]) => `<button class="tab-btn ${d.file === k ? 'active' : ''}" data-nf="${k}">${lbl}</button>`).join('')}
      </div>
      <div class="editor-subbar">
        <span style="font-size:11.5px;color:var(--text-muted);">File: <code>${esc(d.path)}</code></span>
        <span style="flex:1"></span>
        <button class="tb-btn primary" id="nf-save">💾 Save File</button>
        <button class="tb-btn" id="nf-ping">📡 TNSPing Selected Alias</button>
      </div>
      <div class="split-h">
        <div style="width:260px;border-right:1px solid var(--border);overflow:auto;background:var(--surface-2);">
          <div style="padding:6px 8px;font-weight:600;border-bottom:1px solid var(--border);">Parsed TNS Aliases (${entries.length})</div>
          ${entries.map(e => `<div class="obj-row" data-ping-alias="${esc(e.alias)}"><strong>${esc(e.alias)}</strong><span class="obj-badge">${esc(e.host)}:${e.port}</span></div>`).join('')}
        </div>
        <textarea id="nf-textarea" class="sql-textarea" style="flex:1;">${esc(d.content)}</textarea>
      </div>
    </div>
  `;
  container.querySelectorAll('[data-nf]').forEach(b => b.onclick = () => { d.file = b.dataset.nf; renderTnsEditor(container, win); });
  document.getElementById('nf-save').onclick = async () => {
    const content = document.getElementById('nf-textarea').value;
    await api(`/api/network/file/${encodeURIComponent(d.file)}`, { method: 'PUT', body: JSON.stringify({ content }) });
    toast(`Saved ${d.file}.ora`, 'ok');
    renderTnsEditor(container, win);
  };
  let chosenAlias = entries[0]?.alias || 'ORCL_SANDBOX';
  container.querySelectorAll('[data-ping-alias]').forEach(el => {
    el.onclick = () => {
      chosenAlias = el.dataset.pingAlias;
      container.querySelectorAll('[data-ping-alias]').forEach(x => x.classList.remove('selected'));
      el.classList.add('selected');
    };
  });
  document.getElementById('nf-ping').onclick = async () => {
    const p = await api('/api/network/tnsping', { method: 'POST', body: JSON.stringify({ target: chosenAlias }) });
    toast(`TNSPing ${chosenAlias}: ${p.message}`, p.ok ? 'ok' : 'err');
  };
}

async function renderSpoolSql(container) {
  const res = await api('/api/spool');
  const rows = (res.entries || []).map(e => [e.timestamp, e.session_label, e.status, e.elapsed_ms, e.rows_info, e.sql]);
  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="editor-subbar">
        <button class="mini-btn" id="sp-ref">↻ Refresh</button>
        <button class="mini-btn btn-danger" id="sp-clr">🗑 Clear Spool</button>
        <span style="font-size:11.5px;color:var(--text-muted);">${rows.length} SQL statement(s) spooled</span>
      </div>
      <div class="dock-body">
        ${renderDataGridHtml([{ name: 'Timestamp' }, { name: 'Session' }, { name: 'Status' }, { name: 'ms' }, { name: 'Result' }, { name: 'SQL' }], rows, { compact: true })}
      </div>
    </div>
  `;
  document.getElementById('sp-ref').onclick = () => renderSpoolSql(container);
  document.getElementById('sp-clr').onclick = async () => { await api('/api/spool', { method: 'DELETE' }); renderSpoolSql(container); };
}

async function renderScriptManager(container) {
  const res = await api('/api/scripts');
  const scripts = res.scripts || [];
  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="editor-subbar"><strong>Toad Script Manager — Bundled DBA, Schema & PL/SQL Scripts</strong></div>
      <div class="dock-body">
        <div class="grid-scroll">
          <table class="data-table compact">
            <thead><tr><th>Category</th><th>Script</th><th>Description</th><th>Action</th></tr></thead>
            <tbody>
              ${scripts.map((sc, i) => `<tr>
                <td>${esc(sc.category)}</td>
                <td><strong>${esc(sc.name)}</strong></td>
                <td>${esc(sc.title)}</td>
                <td><button class="mini-btn" data-run-sc="${i}">📝 Load & Run in Editor</button></td>
              </tr>`).join('')}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  `;
  container.querySelectorAll('[data-run-sc]').forEach(b => {
    b.onclick = () => {
      const sc = scripts[Number(b.dataset.runSc)];
      openWindow('editor', { forceNew: true, initialSql: sc.sql });
    };
  });
}

async function renderOptionsWindow(container) {
  const opts = await api('/api/options');
  state.options = opts;
  container.innerHTML = `
    <div style="padding:14px;overflow:auto;height:100%;">
      <h3 style="margin-top:0;">⚙️ Toad Options (TfrmOptions)</h3>
      <div class="form-grid-2" style="max-width:560px;">
        <label>UI Theme:</label>
        <select id="opt-theme">
          ${['classic', 'slate', 'dark', 'high-contrast'].map(t => `<option value="${t}" ${opts.theme === t ? 'selected' : ''}>${t}</option>`).join('')}
        </select>
        <label>Fetch Limit (rows):</label>
        <input id="opt-fetch" type="number" value="${opts.fetch_limit}" />
        <label>NULL Display:</label>
        <input id="opt-null" type="text" value="${esc(opts.null_display)}" />
        <label>Schema Browser Style:</label>
        <select id="opt-sb">
          <option value="dropdown" ${opts.schema_browser_style === 'dropdown' ? 'selected' : ''}>Dropdown</option>
          <option value="tabbed_multi" ${opts.schema_browser_style === 'tabbed_multi' ? 'selected' : ''}>Tabbed (Multi-line)</option>
          <option value="tabbed_single" ${opts.schema_browser_style === 'tabbed_single' ? 'selected' : ''}>Tabbed (Single row)</option>
          <option value="treeview" ${opts.schema_browser_style === 'treeview' ? 'selected' : ''}>Treeview</option>
        </select>
        <label>Default Editor Layout:</label>
        <select id="opt-desk">
          <option value="SQL" ${opts.default_editor_desktop === 'SQL' ? 'selected' : ''}>SQL (Data Grid active)</option>
          <option value="PLSQL" ${opts.default_editor_desktop === 'PLSQL' ? 'selected' : ''}>PL/SQL (Call Stack active)</option>
        </select>
        <label>Auto-Commit:</label>
        <input id="opt-ac" type="checkbox" ${opts.auto_commit ? 'checked' : ''} />
        <label>Uppercase Keywords:</label>
        <input id="opt-uk" type="checkbox" ${opts.uppercase_keywords ? 'checked' : ''} />
        <label>Show Row Numbers:</label>
        <input id="opt-rn" type="checkbox" ${opts.show_row_numbers ? 'checked' : ''} />
        <label>Spool SQL to File:</label>
        <input id="opt-spf" type="checkbox" ${opts.spool_sql_to_file ? 'checked' : ''} />
        <label>Spool File Path:</label>
        <input id="opt-spp" type="text" value="${esc(opts.spool_file_path)}" />
      </div>
      <div style="margin-top:16px;">
        <button class="btn btn-primary" id="opt-save">✔ Apply & Save Options</button>
      </div>
    </div>
  `;
  document.getElementById('opt-save').onclick = async () => {
    const updated = {
      ...opts,
      theme: document.getElementById('opt-theme').value,
      fetch_limit: Number(document.getElementById('opt-fetch').value) || 500,
      null_display: document.getElementById('opt-null').value || '(null)',
      schema_browser_style: document.getElementById('opt-sb').value,
      default_editor_desktop: document.getElementById('opt-desk').value,
      auto_commit: document.getElementById('opt-ac').checked,
      uppercase_keywords: document.getElementById('opt-uk').checked,
      show_row_numbers: document.getElementById('opt-rn').checked,
      spool_sql_to_file: document.getElementById('opt-spf').checked,
      spool_file_path: document.getElementById('opt-spp').value,
    };
    await api('/api/options', { method: 'PUT', body: JSON.stringify(updated) });
    state.options = updated;
    applyTheme(updated.theme);
    toast('Options saved!', 'ok');
  };
}

// -------------------- Generic Modals (SQL Recall F8, Describe F4, Make Code, Help) --------------------
function openGenericModal(title, bodyHtml, buttons = []) {
  document.getElementById('gm-title').textContent = title;
  document.getElementById('gm-body').innerHTML = bodyHtml;
  const foot = document.getElementById('gm-footer');
  foot.innerHTML = '';
  buttons.forEach(b => {
    const btn = document.createElement('button');
    btn.className = `btn ${b.cls || ''}`;
    btn.textContent = b.label;
    btn.onclick = b.onclick;
    foot.appendChild(btn);
  });
  const closeBtn = document.createElement('button');
  closeBtn.className = 'btn';
  closeBtn.textContent = 'Close';
  closeBtn.onclick = closeGenericModal;
  foot.appendChild(closeBtn);
  document.getElementById('generic-modal').classList.remove('hidden');
}

function closeGenericModal() {
  document.getElementById('generic-modal').classList.add('hidden');
}

async function openSqlRecallModal() {
  const res = await api('/api/sql-recall');
  const entries = res.entries || [];
  const rows = entries.map((e, i) => `
    <tr data-rec="${i}" style="cursor:pointer;">
      <td>${e.named ? '★ ' + esc(e.name) : ''}</td>
      <td>${esc(e.executed_at.slice(0, 19).replace('T', ' '))}</td>
      <td>${esc(e.connection_label)}</td>
      <td>${e.elapsed_ms} ms</td>
      <td><code>${esc(e.sql.slice(0, 100))}</code></td>
    </tr>
  `).join('');
  openGenericModal('🕒 SQL Recall (F8) — Double-click to load in Editor', `
    <div class="grid-scroll" style="max-height:420px;">
      <table class="data-table compact">
        <thead><tr><th>Named</th><th>Executed</th><th>Connection</th><th>Elapsed</th><th>SQL</th></tr></thead>
        <tbody>${rows || '<tr><td colspan="5">No SQL history yet. Execute a query with F9 first.</td></tr>'}</tbody>
      </table>
    </div>
  `);
  document.querySelectorAll('#gm-body tr[data-rec]').forEach(tr => {
    tr.ondblclick = () => {
      const e = entries[Number(tr.dataset.rec)];
      closeGenericModal();
      openWindow('editor', { forceNew: true, initialSql: e.sql });
    };
  });
}

async function saveCurrentSqlNamed() {
  const ta = document.getElementById('ed-textarea');
  if (!ta) return toast('Open an Editor first', 'err');
  const name = prompt('Save SQL Recall Name:', 'My Saved Query');
  if (!name) return;
  const s = activeSession();
  await api('/api/sql-recall', { method: 'POST', body: JSON.stringify({ sql: ta.value, name, connection_label: s ? `${s.user}@${s.database}` : '' }) });
  toast(`Saved "${name}" to Named SQL Recall`, 'ok');
}

async function describeAtCursor() {
  const s = requireSession(); if (!s) return;
  const ta = document.getElementById('ed-textarea');
  let word = 'EMPLOYEES';
  if (ta) {
    const sel = ta.value.slice(ta.selectionStart, ta.selectionEnd).trim();
    if (sel) word = sel;
    else {
      const left = ta.value.slice(0, ta.selectionStart).match(/[A-Za-z0-9_$#]+$/)?.[0] || '';
      const right = ta.value.slice(ta.selectionStart).match(/^[A-Za-z0-9_$#]+/)?.[0] || '';
      if (left + right) word = left + right;
    }
  }
  const clean = word.includes('.') ? word.split('.').pop() : word;
  try {
    const det = await api(`/api/sessions/${s.session_id}/objects/detail?schema=${encodeURIComponent(s.current_schema)}&object_type=TABLE&name=${encodeURIComponent(clean)}`);
    const tab = det.tabs[0];
    openGenericModal(`Describe (F4): ${det.owner}.${det.name}`, renderDataGridHtml(tab.columns, tab.rows, { compact: true }));
  } catch (e) {
    toast(`Describe failed for '${clean}': ${e.message}`, 'err');
  }
}

async function openMakeCodeModal() {
  const ta = document.getElementById('ed-textarea');
  if (!ta) return;
  const lang = prompt('Target language (rust, java, python, plsql):', 'rust');
  if (!lang) return;
  const res = await api('/api/sql/make-code', { method: 'POST', body: JSON.stringify({ sql: ta.value, lang }) });
  openGenericModal(`Make Code Statement (${lang})`, `<pre class="code-view">${esc(res.code)}</pre>`, [
    { label: '📋 Copy', cls: 'btn-primary', onclick: () => { navigator.clipboard?.writeText(res.code); toast('Copied!'); } }
  ]);
}

function loadSqlFile() {
  const inp = document.createElement('input');
  inp.type = 'file';
  inp.accept = '.sql,.pls,.pks,.pkb,.txt';
  inp.onchange = async () => {
    const f = inp.files[0]; if (!f) return;
    openWindow('editor', { forceNew: true, initialSql: await f.text() });
  };
  inp.click();
}

function saveEditorFile() {
  const ta = document.getElementById('ed-textarea');
  if (!ta) return toast('No active editor', 'err');
  downloadText('voad_query.sql', ta.value);
}

// =========================================================================
// 9. ENTERPRISE MODULES (CLOSING ALL TOAD 14.0 FEATURE GAPS)
// =========================================================================

// 9.1 Visual Query Builder (TFmQueryBuilder)
async function renderQueryBuilder(container, win) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  const meta = await api(`/api/enterprise/sessions/${s.session_id}/autocomplete?schema=${encodeURIComponent(d.schema)}`);
  const tables = meta.tables || [];

  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="editor-subbar">
        <strong>🧱 Visual Query Builder (${esc(d.schema)})</strong>
        <button class="tb-btn primary" id="qb-gen-run">▶ Build &amp; Execute ANSI SQL</button>
        <button class="mini-btn" id="qb-send-ed">📝 Send SQL to Editor</button>
      </div>
      <div class="split-h">
        <aside class="sb-lhs" style="padding:8px;overflow:auto;">
          <div style="font-weight:600;margin-bottom:6px;">1. Select Tables &amp; Columns</div>
          ${tables.map(t => {
            const checked = d.selectedTables.includes(t);
            const cols = meta.columns_by_table?.[t] || [];
            return `
              <div style="margin-bottom:8px;border:1px solid var(--border);border-radius:4px;padding:6px;background:var(--surface);">
                <label style="font-weight:600;"><input type="checkbox" class="qb-tbl" value="${esc(t)}" ${checked ? 'checked' : ''}/> ${esc(t)}</label>
                ${checked ? `<div style="padding-left:14px;margin-top:4px;display:flex;flex-direction:column;gap:2px;">
                  ${cols.map(c => {
                    const key = `${t}.${c}`;
                    const cChk = !d.selectedCols.length || d.selectedCols.includes(key);
                    return `<label style="font-size:11px;"><input type="checkbox" class="qb-col" data-tbl="${esc(t)}" data-col="${esc(c)}" ${cChk ? 'checked' : ''}/> ${esc(c)}</label>`;
                  }).join('')}
                </div>` : ''}
              </div>
            `;
          }).join('')}
        </aside>
        <section class="sb-rhs" style="padding:10px;gap:8px;overflow:auto;">
          <div class="form-grid-2">
            <label>JOIN Clause:</label>
            <div style="display:flex;gap:4px;">
              <select id="qb-jtype"><option>INNER JOIN</option><option>LEFT JOIN</option><option>RIGHT JOIN</option></select>
              <input id="qb-jleft" type="text" value="${esc(d.joins[0] ? `${d.joins[0].left_table}.${d.joins[0].left_column}` : 'EMPLOYEES.DEPARTMENT_ID')}" placeholder="LEFT_TBL.COL" />
              <span>=</span>
              <input id="qb-jright" type="text" value="${esc(d.joins[0] ? `${d.joins[0].right_table}.${d.joins[0].right_column}` : 'DEPARTMENTS.DEPARTMENT_ID')}" placeholder="RIGHT_TBL.COL" />
            </div>
            <label>WHERE:</label>
            <input id="qb-where" type="text" value="${esc(d.where)}" placeholder="e.g. EMPLOYEES.SALARY > 8000" />
            <label>GROUP BY:</label>
            <input id="qb-group" type="text" value="${esc(d.groupBy)}" placeholder="Optional GROUP BY columns" />
            <label>ORDER BY:</label>
            <input id="qb-order" type="text" value="${esc(d.orderBy)}" placeholder="e.g. EMPLOYEES.SALARY DESC" />
            <label>Row Limit:</label>
            <input id="qb-limit" type="number" value="${d.limit || 50}" style="width:110px;" />
          </div>
          <pre class="code-view" style="max-height:150px;min-height:95px;">${esc(d.generatedSql || '-- Click Build & Execute ANSI SQL to generate query')}</pre>
          <div style="flex:1;min-height:180px;display:flex;flex-direction:column;">
            ${d.result ? renderDataGridHtml(d.result.columns, d.result.rows, { compact: true }) : ''}
          </div>
        </section>
      </div>
    </div>
  `;

  container.querySelectorAll('.qb-tbl').forEach(cb => {
    cb.onchange = () => {
      d.selectedTables = Array.from(container.querySelectorAll('.qb-tbl:checked')).map(x => x.value);
      renderQueryBuilder(container, win);
    };
  });
  document.getElementById('qb-gen-run').onclick = async () => {
    const cols = Array.from(container.querySelectorAll('.qb-col:checked')).map(x => ({
      table: x.dataset.tbl, column: x.dataset.col, alias: '', aggregate: ''
    }));
    d.selectedCols = cols.map(c => `${c.table}.${c.column}`);
    d.where = document.getElementById('qb-where').value;
    d.groupBy = document.getElementById('qb-group').value;
    d.orderBy = document.getElementById('qb-order').value;
    d.limit = Number(document.getElementById('qb-limit').value) || 50;
    const [lt, lc] = document.getElementById('qb-jleft').value.split('.');
    const [rt, rc] = document.getElementById('qb-jright').value.split('.');
    const joins = (d.selectedTables.length > 1 && lt && lc && rt && rc)
      ? [{ join_type: document.getElementById('qb-jtype').value, left_table: lt.trim(), left_column: lc.trim(), right_table: rt.trim(), right_column: rc.trim() }]
      : [];
    d.joins = joins;
    try {
      const res = await api(`/api/enterprise/sessions/${s.session_id}/query-builder`, {
        method: 'POST',
        body: JSON.stringify({
          schema: d.schema, tables: d.selectedTables, columns: cols, joins,
          where_clause: d.where, group_by: d.groupBy, having_clause: '', order_by: d.orderBy,
          limit: d.limit, execute: true
        })
      });
      d.generatedSql = res.sql;
      d.result = res.result;
      renderQueryBuilder(container, win);
    } catch (e) { toast(e.message, 'err'); }
  };
  document.getElementById('qb-send-ed').onclick = () => {
    if (!d.generatedSql) return toast('Build a query first', 'err');
    openWindow('editor', { forceNew: true, initialSql: d.generatedSql });
  };
}

// 9.2 ER Diagram & Master-Detail Browser
async function renderErDiagram(container, win) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  const er = await api(`/api/enterprise/sessions/${s.session_id}/er-diagram?schema=${encodeURIComponent(d.schema)}`);
  const entities = er.entities || [];
  const relations = er.relations || [];
  const byName = Object.fromEntries(entities.map(e => [e.name, e]));

  const maxY = entities.reduce((m, e) => Math.max(m, e.y + 40 + e.columns.length * 18), 520);
  const svgLines = relations.map(rel => {
    const a = byName[rel.from_table];
    const b = byName[rel.to_table];
    if (!a || !b) return '';
    const x1 = a.x + 125, y1 = a.y + 40, x2 = b.x + 125, y2 = b.y + 40;
    return `<g>
      <line x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}" stroke="#2b6cb0" stroke-width="2" stroke-dasharray="5,3" />
      <circle cx="${x2}" cy="${y2}" r="4" fill="#2b6cb0" />
    </g>`;
  }).join('');

  const svgBoxes = entities.map(e => {
    const h = 34 + Math.min(e.columns.length, 9) * 18;
    const colsSvg = e.columns.slice(0, 9).map((c, idx) =>
      `<text x="${e.x + 10}" y="${e.y + 46 + idx * 18}" font-size="11.5" fill="#1e293b" font-family="monospace">${c.is_pk ? '🔑 ' : '• '}${esc(c.name)} : ${esc(c.data_type)}</text>`
    ).join('');
    return `<g>
      <rect x="${e.x}" y="${e.y}" width="265" height="${h}" rx="6" fill="#ffffff" stroke="#1e60a8" stroke-width="1.6"/>
      <rect x="${e.x}" y="${e.y}" width="265" height="26" rx="6" fill="#1e60a8"/>
      <text x="${e.x + 10}" y="${e.y + 17}" font-size="12" font-weight="bold" fill="#ffffff">${esc(e.name)}</text>
      ${colsSvg}
    </g>`;
  }).join('');

  let masterGrid = '', detailGrid = '';
  if (d.tab === 'master_detail') {
    const mr = await api(`/api/sessions/${s.session_id}/execute`, { method: 'POST', body: JSON.stringify({ sql: `SELECT * FROM ${d.schema}.${d.masterTable}` }) }).catch(() => null);
    const dr = await api(`/api/sessions/${s.session_id}/execute`, { method: 'POST', body: JSON.stringify({ sql: `SELECT * FROM ${d.schema}.${d.detailTable} WHERE ${d.joinCol} = ${d.masterVal}` }) }).catch(() => null);
    masterGrid = mr ? renderDataGridHtml(mr.columns, mr.rows, { compact: true }) : '';
    detailGrid = dr ? renderDataGridHtml(dr.columns, dr.rows, { compact: true }) : '';
  }

  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="tab-headers">
        <button class="tab-btn ${d.tab === 'diagram' ? 'active' : ''}" data-er-tab="diagram">🕸️ Entity-Relationship Diagram (${entities.length} tables, ${relations.length} FKs)</button>
        <button class="tab-btn ${d.tab === 'master_detail' ? 'active' : ''}" data-er-tab="master_detail">🔗 Master-Detail Browser</button>
      </div>
      <div class="dock-body">
        ${d.tab === 'diagram'
          ? `<div style="overflow:auto;flex:1;background:#f8fafc;border:1px solid var(--border);"><svg width="980" height="${maxY + 40}" xmlns="http://www.w3.org/2000/svg">${svgLines}${svgBoxes}</svg></div>`
          : `<div style="display:flex;gap:8px;align-items:center;margin-bottom:8px;">
               <span>Master: <strong>${esc(d.masterTable)}</strong></span>
               <span>Detail: <strong>${esc(d.detailTable)}</strong> on <code>${esc(d.joinCol)} =</code></span>
               <input id="md-val" type="text" value="${esc(d.masterVal)}" style="width:80px;" />
               <button class="mini-btn" id="md-go">Filter Detail</button>
             </div>
             <div style="font-weight:600;margin-bottom:4px;">Master Rows (click any row to filter Detail):</div>
             <div id="md-master" style="max-height:190px;overflow:auto;margin-bottom:10px;">${masterGrid}</div>
             <div style="font-weight:600;margin-bottom:4px;">Detail Rows (${esc(d.detailTable)} where ${esc(d.joinCol)} = ${esc(d.masterVal)}):</div>
             <div style="flex:1;overflow:auto;">${detailGrid}</div>`
        }
      </div>
    </div>
  `;
  container.querySelectorAll('[data-er-tab]').forEach(b => b.onclick = () => { d.tab = b.dataset.erTab; renderErDiagram(container, win); });
  const mdGo = document.getElementById('md-go');
  if (mdGo) {
    mdGo.onclick = () => { d.masterVal = document.getElementById('md-val').value; renderErDiagram(container, win); };
    container.querySelectorAll('#md-master tbody tr').forEach(tr => {
      tr.onclick = () => {
        const firstCell = tr.querySelectorAll('td')[1]?.textContent;
        if (firstCell) { d.masterVal = firstCell; renderErDiagram(container, win); }
      };
    });
  }
}

// 9.3 Create Object Wizard (Database -> Create)
async function renderCreateObjectWizard(container, win) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  const kinds = ['TABLE', 'VIEW', 'INDEX', 'SEQUENCE', 'SYNONYM', 'TRIGGER', 'USER', 'ROLE', 'TABLESPACE', 'DB_LINK', 'DIRECTORY', 'SCHEDULER_JOB'];
  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;padding:12px;gap:10px;">
      <h3 style="margin:0;">➕ Create Oracle Object Wizard (Database → Create)</h3>
      <div class="form-grid-2" style="max-width:720px;">
        <label>Object Category:</label>
        <select id="co-kind">${kinds.map(k => `<option value="${k}" ${d.objectKind === k ? 'selected' : ''}>${k}</option>`).join('')}</select>
        <label>Owner / Schema:</label>
        <input id="co-schema" type="text" value="${esc(d.schema)}" />
        <label>Object Name:</label>
        <input id="co-name" type="text" value="${esc(d.name)}" />
      </div>
      <div style="display:flex;gap:8px;">
        <button class="btn" id="co-preview">👁 Preview Oracle DDL</button>
        <button class="btn btn-primary" id="co-exec">⚡ Generate &amp; Execute DDL</button>
        <button class="btn" id="co-ed">📝 Open in Editor</button>
      </div>
      <pre class="code-view" style="flex:1;">${esc(d.ddl || '-- Select object category & name, then click Preview Oracle DDL or Execute.')}</pre>
    </div>
  `;
  const runCo = async (execute) => {
    d.objectKind = document.getElementById('co-kind').value;
    d.schema = document.getElementById('co-schema').value.trim() || 'HR';
    d.name = document.getElementById('co-name').value.trim();
    try {
      const res = await api(`/api/enterprise/sessions/${s.session_id}/create-object`, {
        method: 'POST',
        body: JSON.stringify({ schema: d.schema, object_kind: d.objectKind, name: d.name, params: {}, execute })
      });
      d.ddl = res.ddl;
      if (execute) toast(`Created ${d.objectKind} ${d.schema}.${d.name}`, 'ok');
      renderCreateObjectWizard(container, win);
    } catch (e) { toast(e.message, 'err'); }
  };
  document.getElementById('co-preview').onclick = () => runCo(false);
  document.getElementById('co-exec').onclick = () => runCo(true);
  document.getElementById('co-ed').onclick = () => d.ddl && openWindow('editor', { forceNew: true, initialSql: d.ddl });
}

// 9.4 Import Table Data & Synthetic Data Generator
async function renderImportGenWindow(container, win) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="tab-headers">
        <button class="tab-btn ${d.tab === 'import' ? 'active' : ''}" data-ig-tab="import">📥 Import Table Data (CSV/JSON + SQL*Loader / Data Pump)</button>
        <button class="tab-btn ${d.tab === 'gen' ? 'active' : ''}" data-ig-tab="gen">🎲 Generate Synthetic Test Data (data_gen)</button>
      </div>
      <div class="dock-body" style="gap:8px;">
        <div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap;">
          <label>Schema: <input id="ig-schema" type="text" value="${esc(d.schema)}" style="width:90px;"/></label>
          <label>Table: <input id="ig-table" type="text" value="${esc(d.table)}" style="width:140px;"/></label>
          ${d.tab === 'import' ? `
            <label>Format: <select id="ig-fmt"><option value="csv" ${d.format === 'csv' ? 'selected' : ''}>CSV</option><option value="json" ${d.format === 'json' ? 'selected' : ''}>JSON</option></select></label>
            <button class="btn" id="ig-preview">👁 Preview &amp; Generate .ctl/.par</button>
            <button class="btn btn-primary" id="ig-commit">📥 Import Rows into Table</button>
          ` : `
            <label>Rows: <input id="ig-cnt" type="number" value="${d.genCount}" style="width:80px;"/></label>
            <button class="btn" id="ig-gen-sql">🎲 Generate INSERT Script</button>
            <button class="btn btn-primary" id="ig-gen-ins">⚡ Generate &amp; Insert Rows</button>
          `}
        </div>
        ${d.tab === 'import' ? `<textarea id="ig-payload" class="sql-textarea" style="max-height:140px;border:1px solid var(--border);">${esc(d.payload)}</textarea>` : ''}
        <pre class="code-view" style="flex:1;">${esc(d.output ? JSON.stringify(d.output, null, 2) : '-- Ready.')}</pre>
      </div>
    </div>
  `;
  container.querySelectorAll('[data-ig-tab]').forEach(b => b.onclick = () => { d.tab = b.dataset.igTab; renderImportGenWindow(container, win); });
  if (d.tab === 'import') {
    const runImp = async (commit) => {
      d.schema = document.getElementById('ig-schema').value.trim();
      d.table = document.getElementById('ig-table').value.trim();
      d.format = document.getElementById('ig-fmt').value;
      d.payload = document.getElementById('ig-payload').value;
      d.output = await api(`/api/enterprise/sessions/${s.session_id}/import-data`, {
        method: 'POST',
        body: JSON.stringify({ schema: d.schema, table: d.table, format: d.format, payload: d.payload, commit_import: commit })
      });
      if (commit) toast(`Imported ${d.output.inserted} row(s) into ${d.schema}.${d.table}`, 'ok');
      renderImportGenWindow(container, win);
    };
    document.getElementById('ig-preview').onclick = () => runImp(false);
    document.getElementById('ig-commit').onclick = () => runImp(true);
  } else {
    const runGen = async (ins) => {
      d.schema = document.getElementById('ig-schema').value.trim();
      d.table = document.getElementById('ig-table').value.trim();
      d.genCount = Number(document.getElementById('ig-cnt').value) || 5;
      d.output = await api(`/api/enterprise/sessions/${s.session_id}/generate-data`, {
        method: 'POST',
        body: JSON.stringify({ schema: d.schema, table: d.table, row_count: d.genCount, insert_into_db: ins })
      });
      toast(`Generated ${d.output.generated_count} synthetic rows`, 'ok');
      renderImportGenWindow(container, win);
    };
    document.getElementById('ig-gen-sql').onclick = () => runGen(false);
    document.getElementById('ig-gen-ins').onclick = () => runGen(true);
  }
}

// 9.5 Diagnose, SGA Trace, Alert Log, Log Switch Map, ASM, NLS & PL/SQL Profiler
async function renderDiagnoseSuite(container, win) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  d.payload = await api(`/api/enterprise/sessions/${s.session_id}/diagnose-suite`);
  const p = d.payload;
  const tabs = [
    ['sga', 'SGA Trace / Top SQL'],
    ['alert', 'Alert Log Viewer'],
    ['logmap', 'Log Switch Frequency Map'],
    ['awr', 'ADDM / AWR Summary'],
    ['asm', 'ASM Manager & NLS'],
    ['profiler', 'PL/SQL Profiler']
  ];
  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="tab-headers">
        ${tabs.map(([id, lbl]) => `<button class="tab-btn ${d.tab === id ? 'active' : ''}" data-dg-tab="${id}">${lbl}</button>`).join('')}
      </div>
      <div class="dock-body" id="dg-body"></div>
    </div>
  `;
  container.querySelectorAll('[data-dg-tab]').forEach(b => b.onclick = () => { d.tab = b.dataset.dgTab; renderDiagnoseSuite(container, win); });
  const body = document.getElementById('dg-body');
  if (d.tab === 'sga') {
    body.innerHTML = renderDataGridHtml(
      [{ name: 'SQL_ID' }, { name: 'Schema' }, { name: 'Execs' }, { name: 'Elapsed (ms)' }, { name: 'CPU (ms)' }, { name: 'Buffer Gets' }, { name: 'Disk Reads' }, { name: 'Advisor Recommendation' }, { name: 'SQL Text' }],
      p.sga_top_sql.map(q => [q.sql_id, q.schema, q.executions, q.elapsed_ms, q.cpu_ms, q.buffer_gets, q.disk_reads, q.advice, q.sql_text]),
      { compact: true }
    );
  } else if (d.tab === 'alert') {
    body.innerHTML = renderDataGridHtml(
      [{ name: 'Timestamp' }, { name: 'Severity' }, { name: 'Component' }, { name: 'Alert Message' }],
      p.alert_log.map(a => [a.timestamp, a.severity, a.component, a.message]),
      { compact: true }
    );
  } else if (d.tab === 'logmap') {
    const cols = [{ name: 'Date' }, ...Array.from({ length: 24 }, (_, h) => ({ name: String(h).padStart(2, '0') })), { name: 'Total' }];
    body.innerHTML = renderDataGridHtml(cols, p.log_switch_map.map(r => [r.date, ...r.hours, r.total]), { compact: true });
  } else if (d.tab === 'awr') {
    const a = p.awr_summary;
    body.innerHTML = `
      <div class="kpi-grid">
        <div class="kpi-card"><div class="kpi-label">DB Time / Elapsed</div><div class="kpi-val">${a.db_time_min} / ${a.elapsed_min} min</div></div>
        <div class="kpi-card"><div class="kpi-label">DB CPU %</div><div class="kpi-val">${a.db_cpu_pct}%</div></div>
        <div class="kpi-card"><div class="kpi-label">User I/O %</div><div class="kpi-val">${a.user_io_pct}%</div></div>
        <div class="kpi-card"><div class="kpi-label">Lock Wait %</div><div class="kpi-val">${a.application_lock_pct}%</div></div>
      </div>
      <pre class="code-view">${esc(a.addm_findings.join('\n\n'))}</pre>
    `;
  } else if (d.tab === 'asm') {
    body.innerHTML = `
      <h4 style="margin:4px 0;">ASM Diskgroups (V$ASM_DISKGROUP)</h4>
      ${renderDataGridHtml([{ name: 'Group#' }, { name: 'Name' }, { name: 'State' }, { name: 'Redundancy' }, { name: 'Total MB' }, { name: 'Free MB' }, { name: 'Usable MB' }], p.asm_diskgroups.map(g => [g.group_number, g.name, g.state, g.type, g.total_mb, g.free_mb, g.usable_file_mb]), { compact: true })}
      <h4 style="margin:12px 0 4px;">NLS Parameters</h4>
      ${renderDataGridHtml([{ name: 'Parameter' }, { name: 'Value' }], p.nls_parameters, { compact: true })}
    `;
  } else {
    body.innerHTML = renderDataGridHtml(
      [{ name: 'PL/SQL Unit' }, { name: 'Line' }, { name: 'Hits' }, { name: 'Total Time (ms)' }, { name: 'Source Line' }],
      p.plsql_profiler.map(x => [x.unit, x.line, x.occurrences, x.total_time_ms, x.source]),
      { compact: true }
    );
  }
}

// 9.6 Team Coding & VCS Manager
async function renderTeamCoding(container, win) {
  const d = win.data;
  const [st, revs] = await Promise.all([api('/api/enterprise/team-coding'), api('/api/enterprise/team-coding/revisions')]);
  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="editor-subbar">
        <input id="tc-sc" type="text" value="${esc(d.schema)}" style="width:75px;" placeholder="Schema"/>
        <input id="tc-ot" type="text" value="${esc(d.objectType)}" style="width:110px;" placeholder="Type"/>
        <input id="tc-nm" type="text" value="${esc(d.objectName)}" style="width:170px;" placeholder="Object Name"/>
        <input id="tc-cm" type="text" value="${esc(d.comment)}" style="width:220px;" placeholder="VCS Commit Message"/>
        <button class="tb-btn primary" id="tc-out">🔒 Check-Out</button>
        <button class="tb-btn commit-btn" id="tc-in">✔ Check-In</button>
        <button class="tb-btn rollback-btn" id="tc-undo">↩ Undo Check-Out</button>
      </div>
      <div class="dock-body" style="gap:10px;">
        <div><strong>Checked-Out Objects (${st.locks.length})</strong> — Provider: ${esc(st.vcs_provider)}</div>
        ${renderDataGridHtml([{ name: 'Schema' }, { name: 'Type' }, { name: 'Object' }, { name: 'Locked By' }, { name: 'Checked Out At' }, { name: 'Comment' }], st.locks.map(l => [l.schema, l.object_type, l.object_name, l.checked_out_by, l.checked_out_at.slice(0, 19), l.comment]), { compact: true })}
        <div><strong>Revision History (${revs.revisions.length})</strong></div>
        ${renderDataGridHtml([{ name: 'Rev#' }, { name: 'Object' }, { name: 'Author' }, { name: 'Commit Message' }, { name: 'Timestamp' }], revs.revisions.map(r => [`r${r.revision}`, `${r.schema}.${r.object_name} (${r.object_type})`, r.author, r.commit_msg, r.created_at.slice(0, 19)]), { compact: true })}
      </div>
    </div>
  `;
  const payload = () => {
    d.schema = document.getElementById('tc-sc').value.trim();
    d.objectType = document.getElementById('tc-ot').value.trim();
    d.objectName = document.getElementById('tc-nm').value.trim();
    d.comment = document.getElementById('tc-cm').value.trim();
    return { schema: d.schema, object_type: d.objectType, object_name: d.objectName, author: activeSession()?.user || 'HR', comment: d.comment };
  };
  document.getElementById('tc-out').onclick = async () => { try { await api('/api/enterprise/team-coding/checkout', { method: 'POST', body: JSON.stringify(payload()) }); toast('Checked out object', 'ok'); renderTeamCoding(container, win); } catch (e) { toast(e.message, 'err'); } };
  document.getElementById('tc-in').onclick = async () => { const r = await api('/api/enterprise/team-coding/checkin', { method: 'POST', body: JSON.stringify(payload()) }); toast(`Checked in revision r${r.revision}`, 'ok'); renderTeamCoding(container, win); };
  document.getElementById('tc-undo').onclick = async () => { await api('/api/enterprise/team-coding/undo', { method: 'POST', body: JSON.stringify(payload()) }); toast('Undid check-out', 'ok'); renderTeamCoding(container, win); };
}

// 9.7 utPLSQL Unit Test Manager
async function renderUnitTesting(container, win) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  const listRes = await api('/api/enterprise/unit-tests');
  const tests = listRes.tests || [];
  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="editor-subbar">
        <button class="tb-btn primary" id="ut-run">▶ Run All utPLSQL Tests</button>
        <button class="mini-btn" id="ut-add">+ Add Unit Test</button>
        <button class="mini-btn" id="ut-ddl">📤 Export utPLSQL Package DDL</button>
        ${d.runResult ? `<span style="font-weight:600;color:${d.runResult.failed === 0 ? 'var(--ok)' : 'var(--err)'}">Result: ${d.runResult.passed} Passed, ${d.runResult.failed} Failed</span>` : ''}
      </div>
      <div class="dock-body" style="gap:10px;">
        ${renderDataGridHtml(
          [{ name: 'Suite' }, { name: 'Test Name' }, { name: 'Description' }, { name: 'Assertion' }, { name: 'Expected' }, { name: 'SQL Query' }],
          tests.map(t => [t.suite, t.name, t.description, t.assertion_kind, t.expected_value, t.sql_query]),
          { compact: true }
        )}
        ${d.runResult ? renderDataGridHtml(
          [{ name: 'Status' }, { name: 'Suite' }, { name: 'Test' }, { name: 'Expected' }, { name: 'Actual' }, { name: 'ms' }],
          d.runResult.results.map(r => [r.ok ? '✅ PASS' : '❌ FAIL', r.suite, r.name, r.expected, r.actual, r.elapsed_ms]),
          { compact: true }
        ) : ''}
        ${d.exportedDdl ? `<pre class="code-view" style="max-height:180px;">${esc(d.exportedDdl)}</pre>` : ''}
      </div>
    </div>
  `;
  document.getElementById('ut-run').onclick = async () => {
    d.runResult = await api(`/api/enterprise/sessions/${s.session_id}/unit-tests/run`, { method: 'POST' });
    toast(`utPLSQL: ${d.runResult.passed} passed, ${d.runResult.failed} failed`, d.runResult.failed === 0 ? 'ok' : 'err');
    renderUnitTesting(container, win);
  };
  document.getElementById('ut-ddl').onclick = async () => {
    const r = await api('/api/enterprise/unit-tests/export-ddl');
    d.exportedDdl = r.ddl;
    renderUnitTesting(container, win);
  };
  document.getElementById('ut-add').onclick = async () => {
    const name = prompt('Unit Test Procedure Name:', 'test_dept_count');
    if (!name) return;
    const sql_query = prompt('SQL Query returning scalar value:', 'SELECT COUNT(*) FROM hr.departments');
    const expected_value = prompt('Expected value:', '8');
    if (!sql_query || expected_value === null) return;
    await api('/api/enterprise/unit-tests', {
      method: 'POST',
      body: JSON.stringify({ id: '', suite: 'CUSTOM_SUITE', name, description: name, sql_query, assertion_kind: 'EQUALS', expected_value })
    });
    renderUnitTesting(container, win);
  };
}

// 9.8 Automation Designer
async function renderAutomationDesigner(container, win) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  const res = await api('/api/enterprise/automation');
  const apps = res.apps || [];
  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="editor-subbar">
        <strong>🤖 Toad Automation Designer — Multi-Action DBA &amp; Dev Pipelines</strong>
      </div>
      <div class="dock-body" style="gap:10px;">
        ${apps.map(a => `
          <div class="kpi-card">
            <div style="display:flex;justify-content:space-between;align-items:center;">
              <div>
                <strong>${esc(a.name)}</strong>
                <div style="font-size:11.5px;color:var(--text-muted);">${esc(a.description)}</div>
                <div style="font-size:11px;margin-top:4px;">Steps: ${a.steps.map(st => `<code>${esc(st.action)}(${esc(st.param)})</code>`).join(' → ')}</div>
              </div>
              <button class="btn btn-primary" data-run-app="${esc(a.id)}">▶ Run App</button>
            </div>
          </div>
        `).join('')}
        ${d.runLogs ? renderDataGridHtml(
          [{ name: 'Step#' }, { name: 'Action' }, { name: 'Status' }, { name: 'ms' }, { name: 'Execution Output' }],
          d.runLogs.map(l => [l.step, l.action, l.ok ? '✅ OK' : '❌ ERR', l.elapsed_ms, l.summary]),
          { compact: true }
        ) : ''}
      </div>
    </div>
  `;
  container.querySelectorAll('[data-run-app]').forEach(b => {
    b.onclick = async () => {
      const r = await api(`/api/enterprise/sessions/${s.session_id}/automation/${encodeURIComponent(b.dataset.runApp)}/run`, { method: 'POST' });
      d.runLogs = r.logs;
      toast(`Automation pipeline finished: ${r.status}`, 'ok');
      renderAutomationDesigner(container, win);
    };
  });
}

// 9.9 HTML Schema Doc Generator & Sensitive Data Protection (PII Search)
async function renderGovernanceWindow(container, win) {
  const s = requireSession(); if (!s) return;
  const d = win.data;
  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="tab-headers">
        <button class="tab-btn ${d.tab === 'pii' ? 'active' : ''}" data-gv-tab="pii">🛡️ Sensitive Data Protection (PII Search &amp; DBMS_REDACT)</button>
        <button class="tab-btn ${d.tab === 'doc' ? 'active' : ''}" data-gv-tab="doc">📄 HTML Schema Doc Generator</button>
      </div>
      <div class="editor-subbar">
        <label>Schema: <input id="gv-schema" type="text" value="${esc(d.schema)}" style="width:100px;"/></label>
        ${d.tab === 'pii'
          ? `<button class="tb-btn primary" id="gv-scan">🔍 Scan Schema for Sensitive PII</button>`
          : `<button class="tb-btn primary" id="gv-doc">📄 Generate &amp; Download HTML Schema Doc</button>`}
      </div>
      <div class="dock-body" style="gap:8px;">
        ${d.tab === 'pii'
          ? (d.pii
            ? `${renderDataGridHtml([{ name: 'Risk' }, { name: 'Rule ID' }, { name: 'Category' }, { name: 'Table' }, { name: 'Column' }, { name: 'Type' }], d.pii.findings.map(f => [f.risk, f.rule_id, f.category, f.table, f.column, f.data_type]), { compact: true })}
               <pre class="code-view" style="max-height:170px;">${esc(d.pii.redaction_ddl)}</pre>`
            : '<div style="padding:12px;color:var(--text-muted);">Click Scan Schema for Sensitive PII to audit GDPR/PCI/Salary/Email columns and generate Oracle DBMS_REDACT policies.</div>')
          : `<pre class="code-view">${esc(d.docHtml ? d.docHtml.slice(0, 4000) : '-- Click Generate & Download HTML Schema Doc to export a complete HTML report.')}</pre>`}
      </div>
    </div>
  `;
  container.querySelectorAll('[data-gv-tab]').forEach(b => b.onclick = () => { d.tab = b.dataset.gvTab; renderGovernanceWindow(container, win); });
  const scanBtn = document.getElementById('gv-scan');
  if (scanBtn) {
    scanBtn.onclick = async () => {
      d.schema = document.getElementById('gv-schema').value.trim();
      d.pii = await api(`/api/enterprise/sessions/${s.session_id}/pii-scan`, { method: 'POST', body: JSON.stringify({ schema: d.schema }) });
      toast(`Found ${d.pii.findings.length} sensitive PII column(s)`, 'ok');
      renderGovernanceWindow(container, win);
    };
  }
  const docBtn = document.getElementById('gv-doc');
  if (docBtn) {
    docBtn.onclick = async () => {
      d.schema = document.getElementById('gv-schema').value.trim();
      const r = await api(`/api/enterprise/sessions/${s.session_id}/schema-doc`, { method: 'POST', body: JSON.stringify({ schema: d.schema }) });
      d.docHtml = r.html;
      downloadText(`${d.schema}_Schema_Documentation.html`, r.html);
      toast(`Downloaded ${d.schema}_Schema_Documentation.html`, 'ok');
      renderGovernanceWindow(container, win);
    };
  }
}

// 9.10 Compare Files / Diff & Data Duplicates Finder
async function renderDiffAndDups(container, win) {
  const d = win.data;
  container.innerHTML = `
    <div style="display:flex;flex-direction:column;height:100%;overflow:hidden;">
      <div class="tab-headers">
        <button class="tab-btn ${d.tab === 'diff' ? 'active' : ''}" data-dd-tab="diff">📝 Compare Files / Side-by-Side SQL Diff</button>
        <button class="tab-btn ${d.tab === 'dups' ? 'active' : ''}" data-dd-tab="dups">👯 Data Duplicates Finder</button>
      </div>
      <div class="dock-body" style="gap:8px;">
        ${d.tab === 'diff' ? `
          <div style="display:flex;gap:8px;"><button class="tb-btn primary" id="dd-run-diff">⚖️ Compare Texts</button></div>
          <div style="display:grid;grid-template-columns:1fr 1fr;gap:8px;min-height:140px;">
            <textarea id="dd-left" class="sql-textarea" style="border:1px solid var(--border);">${esc(d.leftText)}</textarea>
            <textarea id="dd-right" class="sql-textarea" style="border:1px solid var(--border);">${esc(d.rightText)}</textarea>
          </div>
          ${d.diffResult ? renderDataGridHtml([{ name: 'Line' }, { name: 'Status' }, { name: 'Left Source' }, { name: 'Right Target' }], d.diffResult.rows.map(r => [r.line, r.status, r.left, r.right]), { compact: true }) : ''}
        ` : `
          <div style="display:flex;gap:8px;align-items:center;">
            <label>Schema: <input id="dup-sc" type="text" value="${esc(d.dupSchema)}" style="width:80px;"/></label>
            <label>Table: <input id="dup-tb" type="text" value="${esc(d.dupTable)}" style="width:140px;"/></label>
            <label>Key Columns: <input id="dup-cols" type="text" value="${esc(d.dupCols)}" style="width:220px;"/></label>
            <button class="tb-btn primary" id="dd-run-dups">🔍 Find Duplicates</button>
          </div>
          ${d.dupResult ? `${renderDataGridHtml(d.dupResult.result.columns, d.dupResult.result.rows, { compact: true })}<pre class="code-view" style="max-height:150px;">${esc(d.dupResult.dedup_script)}</pre>` : ''}
        `}
      </div>
    </div>
  `;
  container.querySelectorAll('[data-dd-tab]').forEach(b => b.onclick = () => { d.tab = b.dataset.ddTab; renderDiffAndDups(container, win); });
  const btnDiff = document.getElementById('dd-run-diff');
  if (btnDiff) {
    btnDiff.onclick = async () => {
      d.leftText = document.getElementById('dd-left').value;
      d.rightText = document.getElementById('dd-right').value;
      d.diffResult = await api('/api/enterprise/diff', { method: 'POST', body: JSON.stringify({ left_text: d.leftText, right_text: d.rightText }) });
      renderDiffAndDups(container, win);
    };
  }
  const btnDups = document.getElementById('dd-run-dups');
  if (btnDups) {
    btnDups.onclick = async () => {
      const s = requireSession(); if (!s) return;
      d.dupSchema = document.getElementById('dup-sc').value.trim();
      d.dupTable = document.getElementById('dup-tb').value.trim();
      d.dupCols = document.getElementById('dup-cols').value;
      const key_columns = d.dupCols.split(',').map(x => x.trim()).filter(Boolean);
      d.dupResult = await api(`/api/enterprise/sessions/${s.session_id}/data-duplicates`, {
        method: 'POST',
        body: JSON.stringify({ schema: d.dupSchema, table: d.dupTable, key_columns })
      });
      renderDiffAndDups(container, win);
    };
  }
}

// -------------------- Editor Helpers: Find/Replace, Goto Line, Autocomplete, Workspaces --------------------
function openFindReplaceModal() {
  const ta = document.getElementById('ed-textarea');
  if (!ta) return toast('Open an Editor window first', 'err');
  openGenericModal('🔎 Find & Replace in Editor (Ctrl+F)', `
    <div class="form-grid-2">
      <label>Find Text:</label><input id="fr-find" type="text" placeholder="Search text..." />
      <label>Replace With:</label><input id="fr-rep" type="text" placeholder="Replacement..." />
    </div>
  `, [
    {
      label: 'Find Next', onclick: () => {
        const q = document.getElementById('fr-find').value;
        if (!q) return;
        const idx = ta.value.toLowerCase().indexOf(q.toLowerCase(), ta.selectionEnd);
        const pos = idx >= 0 ? idx : ta.value.toLowerCase().indexOf(q.toLowerCase(), 0);
        if (pos >= 0) { closeGenericModal(); ta.focus(); ta.setSelectionRange(pos, pos + q.length); }
        else toast(`'${q}' not found`, 'err');
      }
    },
    {
      label: 'Replace All', cls: 'btn-primary', onclick: () => {
        const q = document.getElementById('fr-find').value;
        const r = document.getElementById('fr-rep').value;
        if (!q) return;
        ta.value = ta.value.split(q).join(r);
        ta.dispatchEvent(new Event('input'));
        closeGenericModal();
        toast('Replaced occurrences', 'ok');
      }
    }
  ]);
}

function gotoLinePrompt() {
  const ta = document.getElementById('ed-textarea');
  if (!ta) return toast('Open an Editor window first', 'err');
  const ln = Number(prompt('Goto Line Number:', '1'));
  if (ln > 0) jumpEditorToLine(ln);
}

async function openAutocompleteModal() {
  const s = requireSession(); if (!s) return;
  const ta = document.getElementById('ed-textarea');
  const meta = await api(`/api/enterprise/sessions/${s.session_id}/autocomplete?schema=${encodeURIComponent(s.current_schema)}`);
  const items = [
    ...(meta.tables || []).map(t => ({ kind: 'TABLE', text: t })),
    ...(meta.views || []).map(v => ({ kind: 'VIEW', text: v })),
    ...(meta.procedures || []).map(p => ({ kind: 'PROCEDURE', text: p })),
    ...(meta.packages || []).map(p => ({ kind: 'PACKAGE', text: p })),
    ...Object.entries(meta.columns_by_table || {}).flatMap(([t, cols]) => cols.map(c => ({ kind: `COL (${t})`, text: `${t}.${c}` })))
  ];
  openGenericModal(`⚡ Pick-list Code Completion (${s.current_schema}) — Click to Insert`, `
    <input id="ac-filter" type="text" placeholder="Filter tables, views, columns, packages..." style="width:100%;margin-bottom:8px;" />
    <div id="ac-list" style="max-height:340px;overflow:auto;border:1px solid var(--border);"></div>
  `);
  const renderList = (q = '') => {
    const ql = q.toLowerCase();
    const hits = items.filter(it => !ql || it.text.toLowerCase().includes(ql)).slice(0, 120);
    const box = document.getElementById('ac-list');
    box.innerHTML = hits.map((h, i) => `<div class="obj-row" data-ac="${i}"><strong>${esc(h.text)}</strong><span class="obj-badge">${esc(h.kind)}</span></div>`).join('');
    box.querySelectorAll('[data-ac]').forEach(el => {
      el.onclick = () => {
        const chosen = hits[Number(el.dataset.ac)].text;
        closeGenericModal();
        if (ta) {
          const start = ta.selectionStart;
          ta.value = ta.value.slice(0, start) + chosen + ta.value.slice(ta.selectionEnd);
          ta.dispatchEvent(new Event('input'));
          ta.focus();
        }
      };
    });
  };
  renderList();
  document.getElementById('ac-filter').oninput = (e) => renderList(e.target.value);
  document.getElementById('ac-filter').focus();
}

async function saveWorkspacePrompt() {
  const name = prompt('Workspace Name:', `Workspace ${new Date().toLocaleDateString()}`);
  if (!name) return;
  const windows = state.windows.map(w => ({ kind: w.kind, title: w.title }));
  await api('/api/workspaces', { method: 'POST', body: JSON.stringify({ id: '', name, windows, updated_at: '' }) });
  toast(`Saved workspace "${name}" (${windows.length} windows)`, 'ok');
}

async function openWorkspacesModal() {
  const res = await api('/api/workspaces');
  const list = res.workspaces || [];
  openGenericModal('📂 Saved Workspaces — Click to Restore', list.length
    ? list.map((w, i) => `<div class="obj-row" data-ws="${i}"><strong>${esc(w.name)}</strong><span class="obj-badge">${(w.windows || []).length} windows</span></div>`).join('')
    : '<div style="padding:12px;color:var(--text-muted);">No saved workspaces yet. Click 💾 Save Workspace first.</div>');
  document.querySelectorAll('#gm-body [data-ws]').forEach(el => {
    el.onclick = () => {
      const ws = list[Number(el.dataset.ws)];
      closeGenericModal();
      state.windows = [];
      state.activeWindowId = null;
      (ws.windows || []).forEach(w => openWindow(w.kind, { forceNew: true }));
      toast(`Restored workspace "${ws.name}"`, 'ok');
    };
  });
}

function openShortcutsModal() {
  openGenericModal('Keyboard Shortcuts (Toad for Oracle 14.0 Compatible)', renderDataGridHtml(
    [{ name: 'Shortcut' }, { name: 'Action' }],
    [
      ['F9', 'Execute Statement at Cursor / Selection'],
      ['F5', 'Execute as Script'],
      ['Ctrl+E', 'Generate Explain Plan'],
      ['F4', 'Describe Object at Cursor'],
      ['F8', 'Open SQL Recall (History & Named)'],
      ['Ctrl+Space', 'Pick-list Code Completion (Tables, Views, Columns, PL/SQL)'],
      ['Ctrl+F / Ctrl+G', 'Find & Replace / Goto Line'],
      ['Ctrl+Shift+F', 'Format SQL/PLSQL Code'],
      ['Ctrl+B / Ctrl+Shift+B', 'Comment / Uncomment Block'],
      ['F2', 'Toggle Fullscreen Editor'],
      ['F11 / F12', 'Commit / Rollback Transaction'],
      ['Ctrl+J', 'Jump Search'],
    ],
    { compact: true }
  ));
}

async function openAboutModal() {
  const rt = await api('/api/enterprise/runtime-info').catch(() => ({ version: '1.0.0', runtime_mode: 'Standard', data_dir: '~/.voad' }));
  openGenericModal('About Voad v1.0.0 — Rust Oracle Database IDE', `
    <p><strong>Voad v${esc(rt.version)} (${esc(rt.runtime_mode)} Edition)</strong> — 100% Pure Rust Oracle Database IDE &amp; Administration Client modeled from Toad for Oracle 14.0 (2020 R2).</p>
    <ul>
      <li><strong>Runtime Mode:</strong> <code>${esc(rt.runtime_mode)}</code> &middot; Data Directory: <code>${esc(rt.data_dir)}</code></li>
      <li><strong>Live Oracle Driver:</strong> Pure-Rust async TNS/TTC thin driver (<code>oracle-rs</code>) — Direct TCP/TCPS, Wallet, TNS (<code>tnsnames.ora</code>), LDAP, and privilege roles with zero OCI required.</li>
      <li><strong>Built-in Oracle Sandbox:</strong> Persistent local Oracle-compatible sandbox (<code>HR</code>, <code>SCOTT</code>, <code>SALES</code>, <code>SYS</code>) ready immediately offline.</li>
      <li><strong>Full Enterprise Suite:</strong> 55 Schema Browser categories, Visual Query Builder, SVG ER Diagram, Create Object Wizard, Team Coding VCS, utPLSQL Unit Testing, Automation Designer, SGA Trace, Alert Log, PII Redaction Scanner, HTML Schema Docs, and AES-256-GCM credentials.</li>
    </ul>
  `);
}

function applyTheme(theme) {
  document.documentElement.setAttribute('data-theme', theme || 'classic');
  document.getElementById('theme-select').value = theme || 'classic';
}

// -------------------- Keyboard Shortcuts & Bootstrap --------------------
function wireGlobalShortcuts() {
  document.addEventListener('keydown', (e) => {
    if (e.key === 'F9') { e.preventDefault(); editorExec('statement'); }
    else if (e.key === 'F5') { e.preventDefault(); editorExec('script'); }
    else if (e.key === 'F4') { e.preventDefault(); describeAtCursor(); }
    else if (e.key === 'F8') { e.preventDefault(); openSqlRecallModal(); }
    else if (e.key === 'F2') { e.preventDefault(); editorOp('fullscreen'); }
    else if (e.key === 'F11') { e.preventDefault(); doCommit(); }
    else if (e.ctrlKey && e.code === 'Space') { e.preventDefault(); openAutocompleteModal(); }
    else if (e.ctrlKey && e.key.toLowerCase() === 'g') { e.preventDefault(); gotoLinePrompt(); }
    else if (e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === 'f') { e.preventDefault(); openFindReplaceModal(); }
    else if (e.ctrlKey && e.key.toLowerCase() === 'e') { e.preventDefault(); editorExec('explain'); }
    else if (e.ctrlKey && e.key.toLowerCase() === 'j') { e.preventDefault(); document.getElementById('jump-search').focus(); }
    else if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 'f') { e.preventDefault(); editorOp('format'); }
    else if (e.ctrlKey && e.key.toLowerCase() === 'b') { e.preventDefault(); editorOp(e.shiftKey ? 'uncomment' : 'comment'); }
    else if (e.key === 'Escape') { closeGenericModal(); closeAllMenus(); }
  });
}

async function init() {
  renderMenubar();
  setupJumpSearch();
  wireLoginEvents();
  wireGlobalShortcuts();
  document.getElementById('gm-close').onclick = closeGenericModal;
  const saveWsBtn = document.getElementById('btn-save-workspace');
  if (saveWsBtn) saveWsBtn.onclick = saveWorkspacePrompt;
  const loadWsBtn = document.getElementById('btn-load-workspace');
  if (loadWsBtn) loadWsBtn.onclick = openWorkspacesModal;

  document.querySelectorAll('[data-action="open-login"]').forEach(b => b.onclick = openLoginModal);
  document.querySelectorAll('[data-action="open-window"]').forEach(b => b.onclick = () => openWindow(b.dataset.win));
  document.querySelectorAll('[data-action="commit"]').forEach(b => b.onclick = doCommit);
  document.querySelectorAll('[data-action="rollback"]').forEach(b => b.onclick = doRollback);
  document.getElementById('quick-sandbox-btn').onclick = () => doConnect({
    connection_id: 'conn-sandbox-hr', user: 'HR', password: 'hr', database: 'ORCL_SANDBOX',
    method: 'tns', connect_as: 'Normal', host: 'sandbox.local', port: 1521, target_type: 'service_name',
    service_name: 'ORCL_SANDBOX', sid: 'ORCL', instance_name: 'ORCL1', protocol: 'TCP',
    ldap_descriptor: '', oracle_home: 'Voad Pure-Rust Thin Client (No OCI Required)', wallet_path: '',
    save_password: true, read_only: false, favorite: true, auto_connect: false, color: '#2b6cb0', alias: ''
  });
  document.getElementById('theme-select').onchange = async (e) => {
    applyTheme(e.target.value);
    if (state.options) {
      state.options.theme = e.target.value;
      await api('/api/options', { method: 'PUT', body: JSON.stringify(state.options) });
    }
  };

  try {
    const [opts, rt] = await Promise.all([
      api('/api/options'),
      api('/api/enterprise/runtime-info').catch(() => null),
    ]);
    state.options = opts;
    applyTheme(state.options.theme);
    if (rt) {
      const modeEl = document.getElementById('sb-mode');
      if (modeEl) modeEl.textContent = `Mode: ${rt.runtime_mode}`;
    }
  } catch (_) {}
  await refreshSessions();

  if (!state.sessions.length) {
    openLoginModal();
  }
}

init();

