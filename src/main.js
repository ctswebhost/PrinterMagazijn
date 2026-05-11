// PrinterMagazijn 2.0 — frontend bootstrap.
// Wires the static mockup HTML to live Tauri commands and service events.

const invoke = window.__TAURI__?.core?.invoke;
const listen = window.__TAURI__?.event?.listen;

const TITLES = {
  dashboard: { crumb: 'Werk · Dashboard',          title: 'Dashboard' },
  tasks:     { crumb: 'Werk · Taken',              title: 'Taken' },
  logs:      { crumb: 'Werk · Logboek',            title: 'Logboek' },
  stats:     { crumb: 'Inzicht · Statistieken',    title: 'Statistieken' },
  test:      { crumb: 'Beheer · Test-print',       title: 'Test-print' },
  tools:     { crumb: 'Beheer · Diagnose',         title: 'Diagnose' },
  settings:  { crumb: 'Beheer · Instellingen',     title: 'Instellingen' },
};

const fmt = {
  time: (iso) => iso ? new Date(iso).toLocaleTimeString('nl-NL', { hour: '2-digit', minute: '2-digit' }) : '—',
  full: (iso) => iso ? new Date(iso).toLocaleString('nl-NL') : '—',
};

// ── Navigation ───────────────────────────────────────────────────
document.querySelectorAll('.nav-item').forEach((item) => {
  item.addEventListener('click', () => {
    const name = item.dataset.screen;
    document.querySelectorAll('.nav-item').forEach((n) => n.classList.remove('active'));
    item.classList.add('active');
    document.querySelectorAll('.screen').forEach((s) => s.classList.remove('active'));
    document.getElementById('screen-' + name)?.classList.add('active');
    const t = TITLES[name];
    if (t) {
      document.getElementById('page-title').textContent = t.title;
      document.getElementById('crumb').textContent      = t.crumb;
    }
    if (name === 'tasks')    loadJobs();
    if (name === 'logs')     loadLogs();
    if (name === 'settings') loadSettings();
  });
});

document.querySelectorAll('.sub-tab').forEach((t) => {
  t.addEventListener('click', () => {
    const target = t.dataset.sub;
    t.parentElement.querySelectorAll('.sub-tab').forEach((x) => x.classList.remove('on'));
    t.classList.add('on');
    document.querySelectorAll('.sub-pane').forEach((p) => (p.style.display = 'none'));
    document.querySelector('.sub-pane[data-pane="' + target + '"]').style.display = '';
    if (target === 'failed')  loadFailed();
    if (target === 'archive') loadArchive();
  });
});

document.querySelectorAll('.settings-nav-item').forEach((n) => {
  n.addEventListener('click', () => {
    n.parentElement.querySelectorAll('.settings-nav-item').forEach((x) => x.classList.remove('on'));
    n.classList.add('on');
    document.querySelectorAll('[data-pane]').forEach((p) => (p.style.display = 'none'));
    document.querySelector('[data-pane="' + n.dataset.tab + '"]').style.display = '';
  });
});

document.querySelectorAll('.filter').forEach((f) => {
  f.addEventListener('click', () => {
    f.parentElement.querySelectorAll('.filter').forEach((x) => x.classList.remove('on'));
    f.classList.add('on');
  });
});

document.querySelectorAll('.test-option').forEach((o) => {
  o.addEventListener('click', () => {
    o.parentElement.querySelectorAll('.test-option').forEach((x) => x.classList.remove('on'));
    o.classList.add('on');
  });
});

document.querySelectorAll('.switch').forEach((s) => {
  s.addEventListener('click', () => s.classList.toggle('on'));
});

// ── Live status ──────────────────────────────────────────────────
async function refreshStatus() {
  if (!invoke) return;
  try {
    const st = await invoke('get_status');
    applyStatus(st);
  } catch (e) {
    console.warn('status fetch failed:', e);
    applyStatus(null);
  }
}

function applyStatus(st) {
  const ok = st && st.connected;
  const chips = document.querySelectorAll('.status-chip');
  // chips[0] IMAP, [1] App, [2] Printer
  setChip(chips[0], ok ? 'ok' : 'err');
  setChip(chips[1], st ? 'ok' : 'err');
  setChip(chips[2], st && st.printer_online !== false ? 'ok' : 'warn');

  const heroNum = document.querySelector('#screen-dashboard .stat-num');
  if (heroNum && st) heroNum.textContent = st.printed_today ?? 0;
}

function setChip(el, kind) {
  if (!el) return;
  el.classList.remove('ok', 'warn', 'err', 'idle');
  el.classList.add(kind);
}

// ── Tasks ────────────────────────────────────────────────────────
async function loadJobs() {
  if (!invoke) return;
  try {
    const jobs = await invoke('get_jobs', { limit: 50, offset: 0 });
    renderJobsTable(jobs);
  } catch (e) { console.warn('jobs fetch failed:', e); }
}

function renderJobsTable(jobs) {
  const pane = document.querySelector('.sub-pane[data-pane="active"] tbody');
  if (!pane) return;
  if (!jobs.length) {
    pane.innerHTML = '<tr><td colspan="5" style="padding:40px;text-align:center;color:var(--ink-mute)">Geen werkorders.</td></tr>';
    return;
  }
  pane.innerHTML = jobs.map((j) => `
    <tr>
      <td class="time">${fmt.time(j.received_at)}</td>
      <td>
        <div class="subject">${escapeHtml(j.subject)}</div>
      </td>
      <td class="from">${escapeHtml(j.from)}</td>
      <td>${statusPill(j.status)}</td>
      <td class="actions">
        <button onclick="retryJob('${j.id}')"><svg><use href="#i-refresh"/></svg></button>
      </td>
    </tr>
  `).join('');
}

async function loadFailed() {
  if (!invoke) return;
  try {
    const failed = await invoke('get_failed_jobs');
    const pane = document.querySelector('.sub-pane[data-pane="failed"]');
    if (!pane) return;
    if (!failed.length) {
      // keep the existing markup; just clear the cards under the alert bar
      return;
    }
    // Real render — see TODO in main.js, for now leave the mockup cards.
  } catch (e) { console.warn('failed jobs fetch failed:', e); }
}

async function loadArchive() {
  if (!invoke) return;
  try {
    const jobs = await invoke('get_jobs', { limit: 100, offset: 0 });
    const tbody = document.querySelector('.sub-pane[data-pane="archive"] tbody');
    if (!tbody) return;
    if (!jobs.length) return;
    tbody.innerHTML = jobs.map((j) => `
      <tr>
        <td class="time">${fmt.full(j.received_at)}</td>
        <td><div class="subject">${escapeHtml(j.subject)}</div></td>
        <td class="from">${escapeHtml(j.from)}</td>
        <td class="time">${j.printed_at ? '2' : '0'}</td>
        <td>${statusPill(j.status)}</td>
        <td class="actions"><button><svg><use href="#i-eye"/></svg></button><button onclick="retryJob('${j.id}')"><svg><use href="#i-refresh"/></svg></button></td>
      </tr>
    `).join('');
  } catch (e) { console.warn('archive fetch failed:', e); }
}

window.retryJob = async function(id) {
  if (!invoke) return;
  await invoke('retry_job', { id });
  loadJobs();
};

function statusPill(s) {
  const labels = { queued: 'Wachtrij', printing: 'Bezig', printed: 'Geprint', recovered: 'Hersteld', failed: 'Mislukt' };
  const cls    = { queued: 'pill-info', printing: 'pill-info', printed: 'pill-ok', recovered: 'pill-warn', failed: 'pill-err' };
  return `<span class="pill ${cls[s] || 'pill-mute'}">${labels[s] || s}</span>`;
}

function escapeHtml(s) {
  return String(s ?? '').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;');
}

// ── Logs ─────────────────────────────────────────────────────────
async function loadLogs() {
  if (!invoke) return;
  try {
    const text = await invoke('get_logs', { tail: 500 });
    const body = document.querySelector('#screen-logs .log-body');
    if (!body) return;
    body.innerHTML = text.split('\n').map((line) => {
      if (!line.trim()) return '';
      const m = line.match(/^(\S+)\s+(\S+)\s+(\S+)\s+(.*)$/);
      const time  = m ? m[1] : '';
      const level = (m ? m[2] : 'INFO').replace(/[^A-Z]/g, '').slice(0, 4) || 'INFO';
      const msg   = m ? `${m[3]} ${m[4]}` : line;
      const lvlCls = level.startsWith('ERR') ? 'err' : level.startsWith('WARN') ? 'warn' : 'info';
      return `<div class="log-line"><span class="log-time">${escapeHtml(time)}</span><span class="log-level ${lvlCls}">${escapeHtml(level)}</span><span class="log-msg">${escapeHtml(msg)}</span></div>`;
    }).join('');
  } catch (e) { console.warn('logs fetch failed:', e); }
}

// ── Settings ─────────────────────────────────────────────────────
async function loadSettings() {
  if (!invoke) return;
  try {
    const cfg = await invoke('get_config');
    bindConfigToForm(cfg);
    const printers = await invoke('list_printers');
    populatePrinterDropdown(printers, cfg.printer.name);
  } catch (e) { console.warn('settings fetch failed:', e); }
}

function bindConfigToForm(cfg) {
  // very direct binding; expand as new fields are added
  setVal('[data-pane="mailbox"] [name="user"]',     cfg.imap.user);
  setVal('[data-pane="mailbox"] [name="password"]', cfg.imap.password);
  setVal('[data-pane="mailbox"] [name="host"]',     cfg.imap.host);
  setVal('[data-pane="mailbox"] [name="port"]',     cfg.imap.port);
}

function setVal(sel, v) {
  const el = document.querySelector(sel);
  if (el && v != null) el.value = v;
}

function populatePrinterDropdown(printers, current) {
  const select = document.querySelector('[data-pane="printer"] select');
  if (!select) return;
  select.innerHTML = '';
  for (const name of printers) {
    const opt = document.createElement('option');
    opt.value = name;
    opt.textContent = name;
    if (name === current) opt.selected = true;
    select.appendChild(opt);
  }
}

// ── Service event subscription ───────────────────────────────────
if (listen) {
  listen('service-event', (ev) => {
    const payload = ev.payload;
    if (!payload) return;
    switch (payload.type) {
      case 'status_changed': applyStatus(payload); break;
      case 'job_added':
      case 'job_updated':
        // Refresh the visible task list lazily
        if (document.getElementById('screen-tasks').classList.contains('active')) loadJobs();
        break;
      case 'log_line':
        // Append to log view if visible
        break;
    }
  });
}

// Initial load
refreshStatus();
setInterval(refreshStatus, 5000);
