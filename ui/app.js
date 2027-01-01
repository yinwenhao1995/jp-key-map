/* global window, document, setTimeout, setInterval, clearTimeout, clearInterval */
(function () {
  'use strict';

  const TARGETS = ['Delete', 'RShift', 'LAlt', 'RAlt', 'RWin'];
  const TARGET_META = {
    Delete: { token: 'del', vk: 0x2E, modifier: false },
    RShift: { token: 'rsft', vk: 0xA1, modifier: true },
    LAlt: { token: 'lalt', vk: 0xA4, modifier: true },
    RAlt: { token: 'ralt', vk: 0xA5, modifier: true },
    RWin: { token: 'rmet', vk: 0x5C, modifier: true },
  };
  const SUPPORTED_CODES = [0x70, 0x73, 0x79, 0x7b, 0x7d];

  const $ = (sel, root) => (root || document).querySelector(sel);
  const $$ = (sel, root) => Array.from((root || document).querySelectorAll(sel));

  function invoke(cmd, args) {
    return window.__TAURI__.core.invoke(cmd, args || {});
  }
  function errText(e) {
    if (!e) return '未知错误';
    if (typeof e === 'string') return e;
    if (e.message) return e.message;
    try { return JSON.stringify(e); } catch (_) { return String(e); }
  }
  function err(e) { return errText(e); }
  function esc(v) {
    return String(v == null ? '' : v).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  }
  function fmtTime(ms) {
    if (!ms) return '';
    const d = new Date(ms);
    const pad = (n, w) => String(n).padStart(w || 2, '0');
    return pad(d.getHours()) + ':' + pad(d.getMinutes()) + ':' + pad(d.getSeconds());
  }
  function fmtDateTime(ms) {
    if (!ms) return '';
    const d = new Date(ms);
    const pad = (n, w) => String(n).padStart(w || 2, '0');
    return d.getFullYear() + '-' + pad(d.getMonth() + 1) + '-' + pad(d.getDate()) + ' ' + fmtTime(ms);
  }
  function fmtSize(n) {
    if (n < 1024) return n + ' B';
    if (n < 1024 * 1024) return (n / 1024).toFixed(1) + ' KB';
    return (n / 1024 / 1024).toFixed(2) + ' MB';
  }
  function checkIcon(ok) {
    return '<span class="check-icon ' + (ok ? 'ok' : 'bad') + '">' + (ok ? '✓' : '✕') + '</span>';
  }
  function pill(cls, text) {
    return '<span class="pill ' + cls + '"><span class="dot"></span>' + esc(text) + '</span>';
  }
  // 与后端 settings::validate_task_name 保持一致的客户端校验。
  function validateTaskName(raw) {
    const name = String(raw == null ? '' : raw).trim();
    if (!name) return { ok: false, name: '', error: '任务名称不能为空' };
    if (Array.from(name).length > MAX_TASK_NAME_CHARS) {
      return { ok: false, name: name, error: '任务名称不能超过 ' + MAX_TASK_NAME_CHARS + ' 个字符' };
    }
    if (name === '.' || name === '..' || name.endsWith('.')) {
      return { ok: false, name: name, error: '任务名称不能为 . 或 ..，也不能以点（.）结尾' };
    }
    const bad = name.match(/[^\p{L}\p{N} ._\-()（）]/u);
    if (bad) {
      return { ok: false, name: name, error: '任务名称包含不支持的字符「' + bad[0] + '」。仅支持中文、英文字母、数字、空格及 - _ . ( )' };
    }
    const lower = name.toLowerCase();
    if (LEGACY_TASKS.some((t) => t.toLowerCase() === lower)) {
      return { ok: false, name: name, error: '任务名称「' + name + '」是旧版保留名称，请换一个名称' };
    }
    return { ok: true, name: name, error: '' };
  }
  function currentTaskName() {
    return (status && ((status.task && status.task.name) || status.taskName)) || '';
  }

  // ------------------------------------------------------------------ state
  let status = null;
  let report = null;
  let currentTab = 'status';
  let banner = null;
  let applyEnableMappingTask = true;
  // 开机自动映射任务名草稿：输入框聚焦期间不被状态轮询覆盖。
  let taskNameDraft = '';
  const LEGACY_TASKS = ['G83JisRemap-Kanata', 'G83键盘映射', 'G83Remap-Kanata'];
  const MAX_TASK_NAME_CHARS = 64;
  const busy = { install: false, apply: false, autostart: false, map: false, rollback: false };
  const detect = { launching: false, token: null, status: null, report: null, timer: null, pollStart: 0, launchError: null, noWindowShown: false };
  let logsList = [];
  let selectedLog = null;
  let logContent = '';
  let logLoading = false;
  let logMissing = false;
  const verify = { active: null, baseline: null, mapping: null, busy: false, startedAt: 0, events: [], livePoll: null, liveClock: null };
  const child = { exiting: false, lastView: null, actionError: null };
  let statusTimer = null;

  // Editable mapping draft (mapping tab). Persisted only when the user applies.
  const SCAN_TO_KANATA = { 112: 'katakana', 115: 'ro', 121: 'henkan', 123: 'muhenkan', 125: '¥' };
  let targetOptions = [];
  // Each slot maps to 1..8 output keys (names from targetOptions), in canonical order.
  let editTargets = null;
  let picker = { slot: 0, keys: [] };
  let editReportSig = null;
  const MOD_RANK = { LCtrl: 10, RCtrl: 11, LAlt: 20, RAlt: 21, LShift: 30, RShift: 31, LWin: 40, RWin: 41 };
  const MAX_TARGET_KEYS = 8;

  function targetDef(name) {
    const key = String(name == null ? '' : name).trim().toLowerCase();
    return targetOptions.find((t) => String(t.name).toLowerCase() === key) || null;
  }
  function canonicalKeyNames(names) {
    const out = [];
    (names || []).forEach((n) => {
      const d = targetDef(n);
      if (d && !out.some((x) => x.name === d.name)) out.push(d);
    });
    out.sort((a, b) => (MOD_RANK[a.name] || 100) - (MOD_RANK[b.name] || 100));
    return out.map((d) => d.name);
  }
  function keysDisplayText(names) {
    return (names || []).map((n) => { const d = targetDef(n); return d ? d.display : n; }).join(' + ');
  }
  function targetNamesFor(config) {
    const names = [];
    const add = (n) => { if (n && names.indexOf(n) < 0) names.push(n); };
    if (config && Array.isArray(config.slots)) {
      config.slots.forEach((s) => {
        if (Array.isArray(s.targetKeys) && s.targetKeys.length) s.targetKeys.forEach((k) => add(k.display || (targetDef(k.name) || {}).display || k.name));
        else add(s.target);
      });
    }
    return names;
  }
  function currentTargetNamesText() {
    const names = targetNamesFor(status && status.mapping);
    return names.length ? names.join('、') : TARGETS.join('、');
  }
  function reportSignature(rep) {
    if (!rep) return '';
    return String(rep.runId || rep.completedAt || '') + '|' + (rep.keys || []).map((k) => k.code).join(',');
  }
  function ensureEditState() {
    if (!report || !Array.isArray(report.keys)) return;
    const sig = reportSignature(report);
    if (editReportSig === sig && editTargets) return;
    editReportSig = sig;
    editTargets = report.keys.map((k, i) => [TARGETS[i] || k.target || '']);
    const saved = status && status.mapping;
    if (saved && Array.isArray(saved.slots) && saved.slots.length === report.keys.length &&
        saved.slots.every((sl, i) => sl.scanCode === report.keys[i].code)) {
      editTargets = saved.slots.map((sl, i) => {
        if (Array.isArray(sl.targetKeys) && sl.targetKeys.length) {
          const keys = sl.targetKeys.map((k) => (targetDef(k.name) || {}).name).filter(Boolean);
          if (keys.length) return keys;
        }
        const d = targetDef(sl.target);
        return [d ? d.name : TARGETS[i]];
      });
    }
    editTargets = editTargets.map((keys, i) => {
      const valid = canonicalKeyNames(keys).filter((n) => targetDef(n));
      return valid.length ? valid.slice(0, MAX_TARGET_KEYS) : [TARGETS[i]];
    });
  }
  function validateEditDraft() {
    if (!editTargets || editTargets.length !== 5) return '映射必须包含 5 个槽位';
    for (let i = 0; i < 5; i++) {
      const keys = editTargets[i] || [];
      if (!keys.length) return '第 ' + (i + 1) + ' 个键至少需要选择 1 个输出按键';
      if (keys.length > MAX_TARGET_KEYS) return '第 ' + (i + 1) + ' 个键最多选择 ' + MAX_TARGET_KEYS + ' 个输出按键';
      const seen = {};
      for (let j = 0; j < keys.length; j++) {
        if (!targetDef(keys[j])) return '第 ' + (i + 1) + ' 个键的输出按键「' + keys[j] + '」无效';
        if (seen[keys[j]]) return '第 ' + (i + 1) + ' 个键的输出按键重复';
        seen[keys[j]] = true;
      }
    }
    return null;
  }
  function buildMappingPayload() {
    const saved = status && status.mapping;
    const td = report.targetDevice || {};
    const slots = report.keys.map((k, i) => {
      const keys = canonicalKeyNames(editTargets[i]).map((n) => targetDef(n)).filter(Boolean);
      const defs = keys.length ? keys : [targetDef(TARGETS[i])];
      const savedSlot = saved && Array.isArray(saved.slots) ? saved.slots.find((s) => s.scanCode === k.code) : null;
      const scanHex = k.codeHex || ('0x' + Number(k.code).toString(16).toUpperCase().padStart(2, '0'));
      return {
        order: k.order,
        scanCode: k.code,
        scanHex: scanHex,
        kanataKey: savedSlot ? savedSlot.kanataKey : (SCAN_TO_KANATA[k.code] || ''),
        display: k.display || scanHex,
        target: defs.map((d) => d.display).join(' + '),
        targetKeys: defs.map((d) => ({ name: d.name, label: d.label, display: d.display, token: d.token, vk: d.vk, modifier: !!d.modifier })),
      };
    });
    return {
      version: 2,
      deviceName: (saved && saved.deviceName) || 'Built-in PS/2 Keyboard (ACPI\\MSFT0001)',
      deviceHwid: td.hardwareIds || [],
      hardwareIdHex: String(td.hardwareIdHex || '').toLowerCase(),
      slots: slots,
      updatedAt: (saved && saved.updatedAt) || '',
    };
  }

  // On-screen ANSI 104 picker layout (names must match backend target catalog).
  // Extended keys F13..F24 are intentionally not shown in the picker.
  const PICKER_ROWS = [
    ['Esc', 'F1', 'F2', 'F3', 'F4', 'F5', 'F6', 'F7', 'F8', 'F9', 'F10', 'F11', 'F12', 'PrtSc', 'ScrLk', 'Pause'],
    ['Grv', '1', '2', '3', '4', '5', '6', '7', '8', '9', '0', 'Minus', 'Equal', 'Backspace', '', 'Insert', 'Home', 'PageUp', '', 'NumLock', 'NumpadDivide', 'NumpadMultiply', 'NumpadSubtract'],
    ['Tab', 'Q', 'W', 'E', 'R', 'T', 'Y', 'U', 'I', 'O', 'P', 'LBracket', 'RBracket', 'Backslash', '', 'Delete', 'End', 'PageDown', '', 'Numpad7', 'Numpad8', 'Numpad9', 'NumpadAdd'],
    ['CapsLock', 'A', 'S', 'D', 'F', 'G', 'H', 'J', 'K', 'L', 'Semicolon', 'Quote', 'Enter', '', '', '', '', '', 'Numpad4', 'Numpad5', 'Numpad6'],
    ['LShift', 'Z', 'X', 'C', 'V', 'B', 'N', 'M', 'Comma', 'Period', 'Slash', 'RShift', '', 'Up', '', '', '', '', 'Numpad1', 'Numpad2', 'Numpad3', 'NumpadEnter'],
    ['LCtrl', 'LWin', 'LAlt', 'Space', 'RAlt', 'RWin', 'Menu', 'RCtrl', '', 'Left', 'Down', 'Right', '', '', '', '', '', 'Numpad0', 'NumpadDecimal'],
  ];
  const PICKER_WIDE = { Backspace: 1, Tab: 1, CapsLock: 1, Enter: 1, LShift: 1, RShift: 1, LCtrl: 1, LWin: 1, LAlt: 1, Space: 2.4, RAlt: 1, RWin: 1, Menu: 1, RCtrl: 1, NumpadAdd: 1, NumpadEnter: 1 };

  function openPicker(index) {
    ensureEditState();
    const keys = (editTargets[index] || []).slice();
    picker = { slot: index, keys: canonicalKeyNames(keys).slice(0, MAX_TARGET_KEYS) };
    renderPickerModal();
  }
  function renderPickerModal() {
    const idx = picker.slot;
    const k = report.keys[idx] || {};
    const keys = picker.keys || [];
    const overLimit = keys.length >= MAX_TARGET_KEYS;
    const board = PICKER_ROWS.map((row) => '<div class="kb-row">' + row.map((name) => {
      if (!name) return '<div class="kb-gap"></div>';
      const d = targetDef(name);
      if (!d) return '';
      const sel = keys.indexOf(d.name) >= 0;
      const wide = PICKER_WIDE[d.name] ? ' kb-wide' : '';
      const selCls = sel ? ' kb-sel' : '';
      const style = PICKER_WIDE[d.name] ? ' style="flex-grow:' + PICKER_WIDE[d.name] + ';flex-basis:' + Math.round(40 * PICKER_WIDE[d.name]) + 'px"' : '';
      return '<button type="button" class="kb-key' + wide + selCls + '"' + style + ' data-action="picker-key" data-name="' + esc(d.name) + '"' + (!sel && overLimit ? ' disabled' : '') + ' title="' + esc(d.display) + '">' + esc(d.label) + '</button>';
    }).join('') + '</div>').join('');
    const chips = keys.length
      ? keys.map((n) => '<span class="target-chip"><b>' + esc(keysDisplayText([n])) + '</b></span>').join('<span class="chip-plus">+</span>')
      : '<span class="small text-err">尚未选择任何输出按键</span>';
    const html =
      '<div class="picker-head"><div><h2>为第 ' + (idx + 1) + ' 个特殊键选择输出</h2>' +
      '<div class="small muted">来源：检测扫描码 <code>' + esc(k.display || '') + '</code>（' + esc(k.codeHex || '') + '）。点击下方按键可多选：只选 1 个即单键映射；选多个则同时输出组合，例如 <code>Ctrl + Shift + Esc</code>。修饰键按固定顺序先按下、最后释放，普通键按选择顺序；最多 ' + MAX_TARGET_KEYS + ' 个。</div></div>' +
      '<button type="button" class="btn btn-ghost btn-sm" data-action="modal-close">关闭</button></div>' +
      '<div class="picker-current"><div class="small muted mb-8">当前输出（' + keys.length + '/' + MAX_TARGET_KEYS + '）</div><div class="target-chips">' + chips + '</div></div>' +
      '<div class="keyboard-board">' + board + '</div>' +
      '<div class="modal-actions picker-actions">' +
      '<button type="button" class="btn btn-ghost" data-action="picker-default">恢复默认（' + esc(TARGETS[idx] || '') + '）</button>' +
      '<button type="button" class="btn btn-ghost" data-action="picker-clear" ' + (keys.length ? '' : 'disabled') + '>清空</button>' +
      '<span style="flex:1"></span>' +
      '<button type="button" class="btn btn-ghost" data-action="modal-close">取消</button>' +
      '<button type="button" class="btn btn-primary" data-action="picker-apply" ' + (keys.length ? '' : 'disabled') + '>确定</button>' +
      '</div>';
    showModal(html);
    const m = document.querySelector('#modal-root .modal');
    if (m) m.classList.add('picker-modal');
  }
  function togglePickerKey(name) {
    const d = targetDef(name);
    if (!d) return;
    const keys = (picker.keys || []).slice();
    const pos = keys.indexOf(d.name);
    if (pos >= 0) keys.splice(pos, 1);
    else if (keys.length < MAX_TARGET_KEYS) keys.push(d.name);
    else { toast('一次最多选择 ' + MAX_TARGET_KEYS + ' 个输出按键', 'err'); return; }
    picker.keys = canonicalKeyNames(keys);
    renderPickerModal();
  }
  function applyPicker() {
    const keys = canonicalKeyNames(picker.keys);
    if (!keys.length) { toast('至少选择 1 个输出按键', 'err'); return; }
    editTargets[picker.slot] = keys.slice(0, MAX_TARGET_KEYS);
    closeModal();
    renderAll();
  }

  // ------------------------------------------------------------------ toast
  function toast(text, type) {
    const root = $('#toast-root');
    if (!root) return;
    const el = document.createElement('div');
    el.className = 'toast ' + (type === 'ok' ? 'ok' : type === 'err' || !type ? 'err' : '');
    el.textContent = text;
    root.appendChild(el);
    setTimeout(() => {
      el.style.transition = 'opacity .4s';
      el.style.opacity = '0';
      setTimeout(() => el.remove(), 450);
    }, 4600);
  }

  // ------------------------------------------------------------------ banner
  function setBanner(type, text, opts) {
    opts = opts || {};
    const titles = { ok: '操作成功', err: '操作未完成', info: '正在处理', warn: '请注意' };
    banner = {
      type: type,
      text: text,
      title: opts.title || titles[type] || '提示',
      needsReboot: !!opts.needsReboot,
    };
    renderBanner();
  }
  function clearBanner() { banner = null; renderBanner(); }
  function renderBanner() {
    const root = $('#banner-root');
    if (!root) return;
    if (!banner) { root.innerHTML = ''; return; }
    root.innerHTML =
      '<div class="banner ' + banner.type + '">' +
      '<div class="banner-body">' +
      '<div class="banner-title">' + esc(banner.title) + '</div>' +
      '<div>' + esc(banner.text).replace(/\n/g, '<br>') + '</div>' +
      (banner.needsReboot
        ? '<div class="banner-actions"><button class="btn btn-accent btn-sm" data-action="reboot-ask">立即重启电脑</button><span class="small">重启后驱动生效 / 清理完成</span></div>'
        : '') +
      '</div>' +
      '<button type="button" class="banner-close" data-action="banner-dismiss" title="关闭">×</button>' +
      '</div>';
  }

  // ------------------------------------------------------------------ status
  async function refreshStatus(silent) {
    try {
      const s = await invoke('get_status');
      status = s;
      const ae = document.activeElement;
      const editingTaskName = !!(ae && ae.id === 'task-name-input');
      if (!editingTaskName) {
        taskNameDraft = currentTaskName();
      }
      renderHeader();
      if (editingTaskName) {
        // 用户正在输入任务名：只更新顶部状态条，避免重绘输入框导致失焦/打断中文输入法。
        renderBanner();
        return;
      }
      renderAll();
    } catch (e) {
      if (!silent) toast('读取状态失败：' + err(e), 'err');
    }
  }

  function renderHeader() {
    const root = $('#status-pills');
    if (!root) return;
    if (!status) { root.innerHTML = ''; return; }
    const s = status;
    const pills = [];
    if (s.driverInstalled && s.driverRunning) pills.push(pill('ok', '驱动运行中'));
    else if (s.driverInstalled) pills.push(pill('warn', '驱动已安装 · 待重启'));
    else pills.push(pill('bad', '驱动未安装'));
    if (s.kanataRunning) pills.push(pill('ok', '映射运行中 · PID ' + s.kanataPid));
    else if (s.configExists) pills.push(pill('warn', '映射已停止'));
    else pills.push(pill('', '未配置映射'));
    if (s.autostartEnabled) pills.push(pill('ok', '开机映射任务已设置'));
    else if (!s.admin) pills.push(pill('warn', '开机映射任务待管理员确认'));
    else pills.push(pill('', '开机映射任务未设置'));
    if (s.legacyTaskPresent) pills.push(pill('warn', '发现旧版计划任务'));
    root.innerHTML = pills.join('');
  }

  function renderAll() {
    renderHeader();
    renderBanner();
    $$('.tab-btn').forEach((b) => b.classList.toggle('active', b.dataset.tab === currentTab));
    ['status', 'detect', 'mapping', 'verify', 'logs'].forEach((t) => {
      const el = $('#tab-' + t);
      if (el) el.classList.toggle('hidden', t !== currentTab);
    });
    renderCurrentTab();
  }
  function renderCurrentTab() {
    if (currentTab === 'status') renderStatusTab();
    else if (currentTab === 'detect') renderDetectTab();
    else if (currentTab === 'mapping') renderMappingTab();
    else if (currentTab === 'verify') renderVerifyTab();
    else if (currentTab === 'logs') renderLogsTab();
  }
  function setTab(tab) {
    currentTab = tab;
    if (tab === 'verify') startLiveViewer();
    else stopLiveViewer();
    if (tab === 'logs') loadLogs();
    renderAll();
  }

  // ------------------------------------------------------------------ status tab
  function flowItem(n, done, title, desc) {
    return (
      '<div class="step-item"><span class="step-badge ' + (done ? 'done' : '') + '">' + (done ? '✓' : n) + '</span>' +
      '<div class="step-body"><div class="step-title">' + esc(title) + '</div><div class="step-desc">' + esc(desc) + '</div></div>' +
      (done ? '<span class="badge green">已完成 / 已具备</span>' : '') + '</div>'
    );
  }

  function mappingMiniTable(cfg) {
    if (!cfg || !cfg.slots) return '';
    const rows = cfg.slots.map((sl) =>
      '<tr><td class="num">' + sl.order + '</td><td><code>' + esc(sl.scanHex) + '</code></td><td><span class="badge navy">' + esc(sl.target) + '</span></td></tr>'
    ).join('');
    let combos = '';
    if (Array.isArray(cfg.combos) && cfg.combos.length) {
      combos = '<div class="small muted mt-8">组合键：' + cfg.combos.map((c) => esc((c.keys || []).join(' + ')) + ' → ' + esc(c.target)).join('；') + '</div>';
    }
    return (
      '<div class="table-wrap"><table><thead><tr><th class="num">顺序</th><th>实测扫描码</th><th>输出按键</th></tr></thead><tbody>' + rows + '</tbody></table></div>' + combos
    );
  }

  function renderStatusTab() {
    const root = $('#tab-status');
    if (!root) return;
    const s = status;
    if (!s) { root.innerHTML = '<div class="card">正在读取系统状态…</div>'; return; }
    const driverOk = s.driverInstalled && s.driverRunning;
    let html = '';

    if (!driverOk || !s.configExists) {
      html +=
        '<div class="card onboard"><div class="card-head"><span class="step-badge">i</span><div class="card-title"><h2>首次使用流程</h2>' +
        '<div class="card-sub">请按顺序完成；每个步骤的操作按钮都位于下方对应卡片内。</div></div></div><div class="stack" style="gap:0">' +
        flowItem(1, driverOk, '安装 Interception 驱动', driverOk ? '驱动已安装并正在运行' : (s.driverInstalled ? '驱动已安装，等待重启电脑生效' : '需要管理员权限；安装后必须重启一次电脑'), driverOk ? 'done' : 'todo') +
        flowItem(2, !!report, '检测内置键盘上的 5 个特殊键', '打开检测窗口（管理员），按提示依次按下 5 个特殊键，每个键连续按 3 次；原始扫描码与次数会自动记录', report ? 'done' : 'todo') +
        flowItem(3, s.configExists, '保存映射并设置开机自动映射任务', '默认依次映射为 Delete / 右 Shift / 左 Alt / 右 Alt / 右 Win，可在【检测映射】中自定义目标键与组合键；保存时同时设置开机自动映射任务，也可在本页自定义任务名称', s.configExists ? 'done' : 'todo') +
        flowItem(4, false, '验证并重启确认', '在【验证测试】页验证映射与普通键/外接键盘；重启后再回到本页确认“驱动运行中 + 映射运行中”', 'todo') +
        '</div></div>';
    }

    html += '<div class="grid-2">';
    // driver card
    html +=
      '<div class="card"><div class="card-head"><div class="card-title"><h2>Interception 驱动</h2>' +
      '<div class="card-sub">原始扫描码捕获依赖此内核过滤驱动；卸载前请使用回滚功能</div></div>' +
      (s.driverInstalled && s.driverRunning ? '<span class="badge green">运行中</span>' : (s.driverInstalled ? '<span class="badge amber">待重启</span>' : '<span class="badge red">未安装</span>')) +
      '</div>' +
      '<div class="stack" style="gap:8px">' +
      '<div class="check-line">' + checkIcon(s.driverInstalled) + '键盘类 UpperFilters 已包含 <code>keyboard</code></div>' +
      '<div class="check-line">' + checkIcon(s.driverInstalled) + '鼠标类 UpperFilters 已包含 <code>mouse</code></div>' +
      '<div class="check-line">' + checkIcon(s.driverInstalled && s.driverRunning) + '驱动服务（keyboard / mouse）正在运行</div>' +
      '</div>';
    if (s.needsReboot) {
      html += '<div class="banner warn mt-12"><div class="banner-body">驱动已安装但尚未生效，请立即重启电脑。<div class="banner-actions"><button class="btn btn-accent btn-sm" data-action="reboot-ask">立即重启电脑</button></div></div></div>';
    }
    html += '<div class="row mt-16">';
    if (!s.driverInstalled) {
      html += '<button class="btn btn-primary" data-action="install-driver" ' + (busy.install ? 'disabled' : '') + '>' + (busy.install ? '<span class="spinner"></span> 正在安装…' : '安装 Interception 驱动') + '</button><span class="small muted">会弹出 UAC，请点“是”</span>';
    } else if (!s.driverRunning) {
      html += '<button class="btn btn-accent" data-action="reboot-ask">立即重启电脑</button>';
    } else {
      html += '<button class="btn btn-ghost" data-action="refresh">重新检查</button>';
    }
    html += '</div>';
    if (!s.driverInstallerPresent) {
      html += '<div class="small text-err mt-8">未找到安装器：<code>' + esc(s.baseDir) + '\\Interception\\command line installer\\install-interception.exe</code></div>';
    }
    html += '</div>';

    // mapping card
    html +=
      '<div class="card"><div class="card-head"><div class="card-title"><h2>按键映射</h2>' +
      '<div class="card-sub">Kanata v1.13.0 + wintercept 后端，仅拦截内置键盘 ACPI\\MSFT0001</div></div>' +
      (s.kanataRunning ? '<span class="badge green">运行中</span>' : (s.configExists ? '<span class="badge amber">已停止</span>' : '<span class="badge gray">未配置</span>')) +
      '</div>';
    if (s.configExists && s.mapping) {
      html += mappingMiniTable(s.mapping);
    } else {
      html += '<p class="muted">尚未保存映射配置。请先完成按键检测，然后在【检测映射】页保存并启用。</p>';
    }
    html += '<div class="row mt-12">';
    if (s.kanataRunning) {
      html += '<button class="btn btn-ghost" data-action="stop-mapping" ' + (busy.map ? 'disabled' : '') + '>' + (busy.map ? '<span class="spinner"></span> 处理中…' : '停止映射') + '</button>';
    } else if (s.configExists) {
      html += '<button class="btn btn-primary" data-action="start-mapping" ' + (busy.map ? 'disabled' : '') + '>' + (busy.map ? '<span class="spinner"></span> 处理中…' : '启动映射') + '</button>';
    }
    if (!s.configExists) {
      html += '<button class="btn btn-soft" data-action="goto" data-tab="detect">去检测按键</button>';
    }
    html += '<button class="btn btn-ghost push-right" data-action="goto" data-tab="mapping">检测映射页</button></div>';
    if (s.configExists && !driverOk) html += '<div class="small text-warn mt-8">驱动未安装或未生效，映射暂时无法启动。</div>';
    if (s.kanataRunning && s.autostartEnabled) html += '<div class="small muted mt-8">当前映射由开机自动映射任务「' + esc(currentTaskName()) + '」的 SYSTEM 后台守护托管，关闭设置界面后仍自动保持运行。</div>';
    html += '</div>';
    html += '</div>'; // end grid-2

    html += '<div class="grid-2 mt-16">';
    // 开机自动映射任务卡片（可自定义任务名称）
    const task = s.task || { name: currentTaskName(), found: false, enabled: false, running: false, actionOk: false, ok: false, state: '', error: null };
    const savedTaskName = task.name || s.taskName || '';
    const draft = taskNameDraft;
    const draftCheck = validateTaskName(draft);
    const draftDirty = draftCheck.name !== savedTaskName;
    let taskBadge = '';
    let taskStateText = '';
    if (task.ok) {
      taskBadge = '<span class="badge green">已设置成功</span>';
      taskStateText = '计划任务「' + esc(savedTaskName) + '」已创建并启用，开机时由 SYSTEM 后台运行守护进程并拉起 Kanata（当前状态：' + esc(task.state || '未知') + '）。';
      if (!s.kanataRunning) {
        taskStateText += ' 当前未检测到映射进程（Kanata），可点击下方按钮重新设置/启动。';
      }
    } else if (!s.admin) {
      taskBadge = '<span class="badge amber">待管理员确认</span>';
      taskStateText = '当前不是管理员权限，无法查询计划任务状态。' + (task.error ? '（' + esc(task.error) + '）' : '');
    } else if (task.found && !task.enabled) {
      taskBadge = '<span class="badge red">已禁用</span>';
      taskStateText = '计划任务「' + esc(savedTaskName) + '」存在但已被禁用；请点击下方【重新设置/启动映射】恢复。';
    } else if (task.found && !task.actionOk) {
      taskBadge = '<span class="badge red">动作异常</span>';
      taskStateText = '计划任务「' + esc(savedTaskName) + '」已存在，但启动命令不是当前程序（' + esc(s.baseDir) + '\\JpKeyMap.exe --op run-kanata），请重新设置。';
    } else if (task.error) {
      taskBadge = '<span class="badge red">查询失败</span>';
      taskStateText = '查询计划任务失败：' + esc(task.error);
    } else {
      taskBadge = '<span class="badge gray">未设置</span>';
      taskStateText = '未设置：计划任务「' + esc(savedTaskName) + '」不存在，重启后不会自动运行映射。';
    }
    let taskHint = '';
    if (draftCheck.ok) {
      if (draftDirty) {
        taskHint = '<span class="text-warn">保存后会注册新任务「' + esc(draftCheck.name) + '」' +
          (task.found ? '，并删除旧任务「' + esc(savedTaskName) + '」' : '') +
          '；同时停止当前映射并通过新任务重新启动。</span>';
      } else if (task.ok) {
        taskHint = '当前任务名已保存到 <code>' + esc(s.baseDir) + '\\config\\settings.json</code>。修改名称后可重命名任务；点击按钮可按当前名称重新设置并启动映射。';
      } else {
        taskHint = '仅支持中文、英文字母、数字、空格及 - _ . ( )，最长 ' + MAX_TASK_NAME_CHARS + ' 个字符；设置后会写入 <code>' + esc(s.baseDir) + '\\config\\settings.json</code> 并立即启动映射。';
      }
    } else {
      taskHint = '<span class="text-err">' + esc(draftCheck.error) + '</span>';
    }
    const setBtnDisabled = busy.autostart || !s.admin || !draftCheck.ok;
    const setBtnLabel = busy.autostart ? '<span class="spinner"></span> 正在设置…' : (task.ok && !draftDirty ? '重新设置 / 启动映射' : '设置开机映射任务');
    const removeDisabled = busy.autostart || !s.admin || (!task.found && !s.kanataRunning && !s.legacyTaskPresent);
    html +=
      '<div class="card"><div class="card-head"><div class="card-title"><h2>设置开机自动映射任务</h2>' +
      '<div class="card-sub">开机时以 SYSTEM 身份后台运行守护进程并拉起 Kanata；计划任务名称可自定义</div></div>' +
      taskBadge + '</div>' +
      '<div class="small" style="word-break:break-word">' + taskStateText + '</div>' +
      '<div class="task-name-row mt-12">' +
      '<label class="small muted" for="task-name-input">计划任务名称</label>' +
      '<div class="task-name-controls">' +
      '<input id="task-name-input" class="text-input" type="text" maxlength="' + MAX_TASK_NAME_CHARS + '" spellcheck="false" autocomplete="off" value="' + esc(draft) + '" placeholder="例如：日文键盘映射-开机任务" ' + (busy.autostart ? 'disabled' : '') + '>' +
      '<button id="set-mapping-task-btn" type="button" class="btn btn-primary" data-action="set-mapping-task" ' + (setBtnDisabled ? 'disabled' : '') + '>' + setBtnLabel + '</button>' +
      '<button id="remove-mapping-task-btn" type="button" class="btn btn-ghost" data-action="remove-mapping-task" ' + (removeDisabled ? 'disabled' : '') + '>移除开机映射任务</button>' +
      '</div>' +
      '<div id="task-name-hint" class="small muted mt-8">' + taskHint + '</div>' +
      '</div>' +
      (s.legacyTaskPresent ? '<div class="small text-warn mt-8">检测到旧版计划任务，设置或移除开机自动映射任务时会自动清理。</div>' : '') +
      '<div class="small muted mt-8">设置/移除直接在本程序内以管理员权限执行。关闭设置窗口前会检查该任务是否设置成功。</div>' +
      '</div>';
    // info card
    html +=
      '<div class="card"><div class="card-head"><div class="card-title"><h2>安装信息</h2>' +
      '<div class="card-sub">固定目录：' + esc(s.baseDir) + '</div></div>' +
      (s.admin ? '<span class="badge navy">当前为管理员</span>' : '<span class="badge gray">当前为普通权限</span>') + '</div>' +
      '<div class="kv">' +
      '<div class="k">映射配置</div><div class="v"><code>' + esc(s.configPath) + '</code></div>' +
      '<div class="k">Kanata 配置</div><div class="v"><code>' + esc(s.kanataPath) + '</code></div>' +
      '<div class="k">映射守护</div><div class="v">' + (s.kanataRunning ? '运行中（PID ' + s.kanataPid + '）' : '未运行') + '</div>' +
      '<div class="k">备份目录</div><div class="v"><code>' + esc(s.baseDir) + '\\backup</code></div>' +
      '</div>' +
      '<div class="row mt-12"><button class="btn btn-ghost btn-sm" data-action="open-folder" data-folder="config">打开配置目录</button>' +
      '<button class="btn btn-ghost btn-sm" data-action="open-folder" data-folder="logs">打开日志目录</button>' +
      '<button class="btn btn-ghost btn-sm" data-action="open-folder" data-folder="backup">打开备份目录</button></div></div>';
    html += '</div>';

    if (s.lastOp) {
      html +=
        '<div class="card mt-16"><div class="card-head"><div class="card-title"><h2>上次操作结果</h2>' +
        '<div class="card-sub">' + esc(s.lastOp.timestamp) + ' · 操作 ' + esc(s.lastOp.op) + '</div></div>' +
        (s.lastOp.ok ? '<span class="badge green">成功</span>' : '<span class="badge red">未完成</span>') + '</div>' +
        '<div class="small" style="word-break:break-word">' + esc(s.lastOp.message) + '</div></div>';
    }

    html +=
      '<div class="card danger mt-16"><div class="card-head"><div class="card-title"><h2>回滚与卸载</h2>' +
      '<div class="card-sub">恢复内置键盘原始行为，移除驱动、开机自动映射任务与守护进程</div></div><span class="badge red">不可逆</span></div>' +
      '<p class="small muted">将停止 Kanata 与后台守护、删除开机自动映射任务、卸载 Interception 驱动，并从备份恢复安装前的键盘/鼠标类注册表快照；完成后需要重启电脑。备份、日志与本程序会保留；本次操作不创建/修改系统还原点。</p>' +
      '<div class="row"><button class="btn btn-danger-ghost" data-action="rollback-ask">一键回滚 / 卸载驱动…</button>' +
      '<button class="btn btn-ghost push-right" data-action="quit-ask">关闭设置界面</button>' +
      '<button class="btn btn-ghost" data-action="refresh">刷新状态</button></div></div>';

    root.innerHTML = html;
  }

  // ------------------------------------------------------------------ detect tab (parent)
  function validateReport(rep) {
    const errors = [];
    if (!rep) return { ok: false, errors: ['没有检测报告'] };
    const ids = (rep.targetDevice && rep.targetDevice.hardwareIds) || [];
    if (!ids.some((x) => String(x).toUpperCase().indexOf('ACPI\\MSFT0001') >= 0)) {
      errors.push('检测目标不是内置键盘 ACPI\\MSFT0001');
    }
    if (!Array.isArray(rep.keys) || rep.keys.length !== 5) {
      errors.push('唯一按键数量为 ' + (rep.keys ? rep.keys.length : 0) + '，不是 5 个');
      return { ok: false, errors: errors };
    }
    const seen = [];
    rep.keys.forEach((k, i) => {
      if (k.order !== i + 1) errors.push('第 ' + (i + 1) + ' 项顺序异常（order=' + k.order + '）');
      if (k.pressCount !== 3 || k.releaseCount !== 3) errors.push('第 ' + (i + 1) + ' 个键按下/释放次数为 ' + k.pressCount + '/' + k.releaseCount + '，必须均为 3');
      if (k.e0 || k.e1 || k.extFlags || k.ext_flags) errors.push('第 ' + (i + 1) + ' 个键带有 E0/E1 扩展前缀，当前版本不支持');
      if (SUPPORTED_CODES.indexOf(k.code) < 0) errors.push('第 ' + (i + 1) + ' 个键扫描码 ' + k.codeHex + ' 不在支持的日文键盘特殊键范围内');
      if (seen.indexOf(k.code) >= 0) errors.push('检测到重复扫描码 ' + k.codeHex);
      seen.push(k.code);
    });
    return { ok: errors.length === 0, errors: errors };
  }

  function devicesInline(devices, target) {
    if (!devices || !devices.length) return '<span class="muted">（尚未读取到设备列表）</span>';
    return devices.map((d) => {
      const first = (d.hardwareIds && d.hardwareIds[0]) || '?';
      const isTarget = d.device === target;
      return '<div>Device #' + d.device + '：<code>' + esc(first) + '</code> ' + (isTarget ? '<span class="badge green">内置键盘（检测目标）</span>' : '<span class="badge gray">已排除（非内置/虚拟键盘）</span>') + '</div>';
    }).join('');
  }

  function detectProgressList(st) {
    let lines = '';
    (st.completed || []).forEach((k) => {
      lines += '<div class="dp-item done"><span class="dp-mark">✓</span><div>第 ' + k.order + ' 个键：扫描码 <code>' + esc(k.display) + '</code>（code=' + esc(k.codeHex) + '）→ <b>' + esc(k.target) + '</b> · 已按下 ' + k.pressCount + ' 次 / 已松开 ' + k.releaseCount + ' 次</div></div>';
    });
    const doneCount = (st.completed || []).length;
    for (let i = doneCount + 1; i <= 5; i++) {
      const target = TARGETS[i - 1];
      if (i === doneCount + 1 && st.current) {
        lines += '<div class="dp-item current"><span class="dp-mark">▶</span><div>正在采集第 ' + i + ' 个键：扫描码 <code>' + esc(st.current.display) + '</code> · 已按下 ' + st.current.presses + '/3 次 · 已松开 ' + st.current.releases + '/3 次 → ' + target + '</div></div>';
      } else if (i === doneCount + 1 && st.phase === 'running') {
        lines += '<div class="dp-item current"><span class="dp-mark">…</span><div>第 ' + i + ' 个键：等待按下（→ ' + target + '）</div></div>';
      } else {
        lines += '<div class="dp-item todo"><span class="dp-mark">○</span><div>第 ' + i + ' 个键：待检测 → ' + target + '</div></div>';
      }
    }
    return '<div class="detect-progress-list">' + lines + '</div>';
  }

  function renderReportCard(rep) {
    const v = validateReport(rep);
    const td = rep.targetDevice || {};
    const rows = (rep.keys || []).map((k) =>
      '<tr><td class="num">' + k.order + '</td><td><b>' + esc(TARGETS[k.order - 1] || k.target || '') + '</b></td><td><code>' + esc(k.display) + '</code></td>' +
      '<td class="num">' + k.pressCount + '</td><td class="num">' + k.releaseCount + '</td><td>' + (k.e0 || k.e1 ? 'E0/E1' : '无') + '</td></tr>'
    ).join('');
    const excluded = (rep.excludedDevices || []).map((d) => '#' + d.device + ' ' + esc((d.hardwareIds && d.hardwareIds[0]) || '')).join('；') || '（无）';
    let html = '<div class="card"><div class="card-head"><div class="card-title"><h2>检测结果' + (rep.completedAt ? ' · ' + esc(rep.completedAt) : '') + '</h2>' +
      '<div class="card-sub">运行 ID ' + esc(rep.runId || '') + ' · Interception 设备 #' + esc(td.interceptionDevice) + '</div></div>' +
      (v.ok ? '<span class="badge green">校验通过</span>' : '<span class="badge red">校验未通过</span>') + '</div>';
    if (!v.ok) {
      html += '<div class="banner err"><div class="banner-body"><div class="banner-title">报告校验未通过，不会生成映射</div>' + v.errors.map(esc).join('<br>') + '</div></div>';
    }
    html += '<div class="table-wrap"><table><thead><tr><th class="num">顺序</th><th>映射目标</th><th>实测扫描码</th><th class="num">按下次数</th><th class="num">释放次数</th><th>扩展前缀</th></tr></thead><tbody>' + rows + '</tbody></table></div>';
    html += '<div class="kv mt-12">' +
      '<div class="k">目标设备</div><div class="v">Interception #' + esc(td.interceptionDevice) + ' · ' + esc((td.hardwareIds || []).join(' | ')) + '</div>' +
      '<div class="k">Windows 实例</div><div class="v"><code>' + esc(td.windowsPnpInstanceId || td.pnpInstanceId || 'ACPI\\MSFT0001\\4&6D717&0') + '</code></div>' +
      '<div class="k">已排除设备</div><div class="v">' + excluded + '</div>' +
      '<div class="k">检测报告</div><div class="v"><code>C:\\ProgramData\\JpKeyMap\\logs\\detect-report.txt</code> / <code>detect-report.json</code> / <code>detect-events.jsonl</code></div>' +
      '</div>';
    if (v.ok) {
      html += '<div class="row mt-16"><button class="btn btn-primary" data-action="goto" data-tab="mapping">前往【检测映射】保存并启用 →</button>' +
        '<button class="btn btn-ghost" data-action="detect-launch">重新检测…</button></div>';
    } else {
      html += '<div class="row mt-16"><button class="btn btn-primary" data-action="detect-launch">重新检测…</button></div>';
    }
    html += '</div>';
    return html;
  }

  function renderDetectTab() {
    const root = $('#tab-detect');
    if (!root) return;
    const st = detect.status;
    const phase = st ? st.phase : (detect.launching ? 'launching' : 'idle');
    const rep = (phase === 'idle' || phase === 'done') ? (detect.report || report) : null;
    let html = '<div class="card"><div class="card-head"><span class="step-badge">2</span><div class="card-title"><h2>内置键盘特殊按键检测</h2>' +
      '<div class="card-sub">使用 Interception 读取原始扫描码；不预设键名，也不使用 Scancode Map 猜测组合键</div></div></div>' +
      '<div class="kv">' +
      '<div class="k">检测目标</div><div class="v">内置键盘 <code>ACPI\\MSFT0001</code>（Interception Device #1）；外接键盘与 FakerInput 虚拟键盘自动排除</div>' +
      '<div class="k">默认映射</div><div class="v">按检测到的顺序默认映射为：第 1 个键 → Delete（删除），第 2 个 → 右 Shift，第 3 个 → 左 Alt，第 4 个 → 右 Alt，第 5 个 → 右 Win；全部可在【检测映射】页自定义</div>' +
      '<div class="k">采集规则</div><div class="v">每个键连续按 3 次并松开 3 次；5 个键必须互不相同；顺序由你按下的先后决定</div>' +
      '<div class="k">检测期间</div><div class="v">所有按键都会原样透传给 Windows；检测窗口需要管理员权限（UAC 请点“是”）</div>' +
      '</div>';

    if (phase === 'idle') {
      html += '<div class="row mt-16"><button class="btn btn-primary btn-lg" data-action="detect-launch">打开检测窗口并开始检测</button>' +
        '<span class="small muted">会弹出 UAC（请点“是”），随后出现置顶的检测窗口</span></div>';
      if (detect.launchError) {
        html += '<div class="banner err mt-12"><div class="banner-body"><div class="banner-title">检测窗口未能启动</div>' + esc(detect.launchError) + '</div></div>';
      }
    } else if (phase === 'launching') {
      html += '<div class="row mt-16"><button class="btn btn-primary btn-lg" disabled><span class="spinner"></span> 正在等待管理员授权…请在 UAC 窗口点“是”</button></div>';
      if (detect.pollStart && detect.noWindowShown) {
        html += '<div class="banner warn mt-12"><div class="banner-body">还没有收到检测窗口的就绪状态。请查看任务栏是否有“日文键盘映射 · 按键检测”窗口，或等待几秒。</div></div>';
      }
    } else if (phase === 'ready') {
      html += '<div class="detect-status-box ready"><div class="big">驱动已就绪：请在检测窗口中点击【开始检测】</div><div>检测窗口已置顶打开。点击【开始检测】后，请按窗口提示依次按下内置键盘上的 5 个特殊键。</div></div>';
      html += '<div class="small muted mb-8">Interception 键盘设备：</div><div class="small">' + devicesInline(st.devices, st.targetDevice) + '</div>';
      html += '<div class="row mt-12"><button class="btn btn-ghost btn-sm" data-action="detect-launch">关闭并重新打开检测窗口</button></div>';
    } else if (phase === 'running') {
      const doneCount = (st.completed || []).length;
      const n = Math.min(5, doneCount + 1);
      const target = TARGETS[n - 1];
      html += '<div class="detect-status-box"><div class="big">步骤 ' + n + '/5：请按第 ' + n + ' 个特殊键 3 次（将映射为 ' + target + '）</div>' +
        '<div>' + (st.current
          ? '当前扫描码 <code>' + esc(st.current.display) + '</code> · 已按下 ' + st.current.presses + '/3 次 · 已松开 ' + st.current.releases + '/3 次。'
          : '等待按下当前键…每次按下后请松开，请连续按同一个键 3 次。') + '</div></div>';
      html += detectProgressList(st);
      html += '<div class="row mt-12"><button class="btn btn-ghost btn-sm" data-action="detect-launch">关闭并重新打开检测窗口</button><span class="small muted">请在内置键盘上操作；按错可在检测窗口点击【重新开始】</span></div>';
    } else if (phase === 'error') {
      const initFailed = !!(st.initError);
      html += '<div class="detect-status-box err"><div class="big">检测异常' + (initFailed ? '：无法初始化捕获' : '，已停止计数') + '</div><div style="word-break:break-word">' + esc(st.error || st.initError || '未知错误') + '</div></div>';
      if (st.devices && st.devices.length) html += '<div class="small muted mb-8">Interception 键盘设备：</div><div class="small">' + devicesInline(st.devices, st.targetDevice) + '</div>';
      html += '<div class="row mt-12">' + (!initFailed ? '<button class="btn btn-ghost btn-sm" data-action="detect-launch">关闭并重新打开检测窗口</button><span class="small muted">如果是按错键，请直接在检测窗口点击【重新开始】</span>' : '<span class="small text-err">请先确认驱动已安装、驱动正在运行，并已授权管理员权限。</span>') + '</div>';
    } else if (phase === 'done') {
      html += '<div class="detect-status-box done"><div class="big">检测完成：已找到 5 个唯一按键并完成归类</div><div>检测报告已保存；检测窗口会自动关闭，关闭后键盘恢复原样，映射尚未启用。</div></div>';
      if (!rep) html += '<div class="row mt-12"><span class="small muted"><span class="spinner"></span> 正在读取检测报告…</span></div>';
    }
    html += '</div>';
    if (rep) html += renderReportCard(rep);
    root.innerHTML = html;
  }

  async function launchDetect() {
    if (detect.launching) return;
    detect.launching = true;
    detect.launchError = null;
    detect.status = null;
    detect.report = null;
    detect.noWindowShown = false;
    stopDetectPolling();
    renderAll();
    try {
      const token = await invoke('launch_detection');
      detect.token = token;
      detect.pollStart = Date.now();
      startDetectPolling();
    } catch (e) {
      detect.launching = false;
      detect.launchError = err(e);
      setBanner('err', detect.launchError, { title: '检测窗口启动失败' });
      renderAll();
      return;
    }
    detect.launching = false;
    renderAll();
  }

  function stopDetectPolling() {
    if (detect.timer) { clearTimeout(detect.timer); detect.timer = null; }
  }

  function startDetectPolling() {
    stopDetectPolling();
    const token = detect.token;
    if (!token) return;
    const tick = async () => {
      if (detect.token !== token) return;
      let res = null;
      try {
        res = await invoke('poll_detection', { token: token });
      } catch (e) { /* ignore transient */ }
      if (detect.token !== token) return;
      if (res && res.found && res.status) {
        detect.status = res.status;
        if (res.status.phase === 'done' && res.report) {
          detect.report = res.report;
          report = res.report;
          detect.timer = null;
          setBanner('ok', '检测完成：已记录 5 个唯一按键（每键按下 3 次 / 释放 3 次）。请前往【检测映射】页保存并启用映射。', { title: '检测完成' });
          renderAll();
          return;
        }
      } else if (detect.pollStart && Date.now() - detect.pollStart > 9000) {
        if (!detect.noWindowShown && !detect.status) {
          detect.noWindowShown = true;
          renderAll();
        }
      }
      detect.timer = setTimeout(tick, 450);
    };
    tick();
  }

  // ------------------------------------------------------------------ mapping tab
  function renderMappingTab() {
    const root = $('#tab-mapping');
    if (!root) return;
    const s = status;
    if (!s) { root.innerHTML = '<div class="card">正在读取系统状态…</div>'; return; }
    if (!report) {
      root.innerHTML =
        '<div class="card"><div class="card-head"><span class="step-badge">3</span><div class="card-title"><h2>检测映射</h2>' +
        '<div class="card-sub">尚未检测按键，无法生成映射</div></div><span class="badge gray">未检测</span></div>' +
        '<p class="muted">请先到【按键检测】页打开检测窗口，依次按下 5 个要映射的特殊键（每键 3 次）。检测报告校验通过后，这里可以为每个特殊键选择单个输出键或组合输出（例如 Ctrl + Shift + Esc）。</p>' +
        '<div class="row"><button class="btn btn-primary" data-action="goto" data-tab="detect">前往【按键检测】</button></div></div>';
      return;
    }
    ensureEditState();
    const rep = report;
    const v = validateReport(rep);
    const td = rep.targetDevice || {};
    let html = '<div class="card"><div class="card-head"><span class="step-badge">3</span><div class="card-title"><h2>特殊键逐键映射（每个键可映射为单键或组合输出）</h2>' +
      '<div class="card-sub">检测时间 ' + esc(rep.completedAt || '') + ' · 唯一按键 ' + rep.keys.length + ' 个 · 目标设备 ' + esc((td.hardwareIds || []).join(' | ')) + '</div></div>' +
      (v.ok ? '<span class="badge green">校验通过</span>' : '<span class="badge red">校验未通过</span>') + '</div>';
    if (!v.ok) {
      html += '<div class="banner err"><div class="banner-body"><div class="banner-title">报告校验未通过，不能生成映射</div>' + v.errors.map(esc).join('<br>') + '</div></div>';
    }
    const rows = rep.keys.map((k, i) => {
      const keys = canonicalKeyNames(editTargets[i] || []);
      const chips = keys.length
        ? keys.map((n) => '<span class="target-chip"><b>' + esc(keysDisplayText([n])) + '</b></span>').join('<span class="chip-plus">+</span>')
        : '<span class="small text-err">未选择输出</span>';
      const rule = keys.length <= 1 ? '单键一对一；按下与释放同步' : '组合输出（' + keys.length + ' 个键）；按下按顺序、松开逆序';
      return '<tr><td class="num">' + k.order + '</td><td><code>' + esc(k.display) + '</code> <span class="muted small">(' + esc(k.codeHex) + ')</span></td>' +
        '<td class="num">' + k.pressCount + ' / ' + k.releaseCount + '</td>' +
        '<td><div class="target-chips">' + chips + '</div></td>' +
        '<td class="small muted">' + rule + '</td>' +
        '<td><button type="button" class="btn btn-ghost btn-sm" data-action="open-picker" data-index="' + i + '" ' + (busy.apply ? 'disabled' : '') + '>修改输出…</button></td></tr>';
    }).join('');
    html += '<div class="table-wrap"><table><thead><tr><th class="num">顺序</th><th>检测到的原始扫描码</th><th class="num">按下 / 释放</th><th>输出按键（可自定义）</th><th>规则</th><th>操作</th></tr></thead><tbody>' + rows + '</tbody></table></div>';
    html += '<div class="small muted mt-8">点击“修改输出…”：只选 1 个键就是单键映射；多选则为该特殊键的组合输出，按一次该特殊键即可同时输出所选按键。组合由这个特殊键单独触发，不需要同时按多个特殊键。仅内置键盘被拦截，外接/虚拟键盘不受影响。</div>';
    html += '</div>';

    const mappingTaskName = currentTaskName() || 'JpKeyMap-Kanata';
    html += '<div class="card">';
    html += '<div class="row"><label class="switch"><input type="checkbox" data-change="apply-mapping-task" ' + (applyEnableMappingTask ? 'checked' : '') + ' ' + (busy.apply ? 'disabled' : '') + '><span class="slider"></span></label>' +
      '<div class="step-body"><div class="step-title">同时设置开机自动映射任务（后台静默守护）</div>' +
      '<div class="small muted">勾选后会按当前任务名「' + esc(mappingTaskName) + '」注册 SYSTEM 计划任务；任务名称可在保存后到【状态与安装】页自定义。重启后自动拉起 Kanata，仅内置键盘生效。</div></div></div>';

    if (!(s.driverInstalled && s.driverRunning)) {
      html += '<div class="banner warn mt-12"><div class="banner-body">Interception 驱动' + (s.driverInstalled ? '已安装但尚未生效（需要重启电脑）' : '尚未安装') + '。现在保存会写入配置' + (applyEnableMappingTask ? '并按当前任务名注册开机映射任务' : '') + '，但映射要等驱动安装并重启后才能运行。</div></div>';
    }
    html += '<div class="row mt-16"><button class="btn btn-primary btn-lg" data-action="apply-mapping" ' + ((busy.apply || !v.ok) ? 'disabled' : '') + '>' +
      (busy.apply ? '<span class="spinner"></span> 正在应用…（UAC 请点“是”）' : '保存配置并启用映射') + '</button>' +
      '<span class="small muted">按当前自定义映射写入 Kanata 配置并重启/启动映射；需要管理员权限（UAC 请点“是”）</span></div>';
    html += '<div class="kv mt-12"><div class="k">配置输出</div><div class="v"><code>' + esc(s.kanataPath) + '</code></div>' +
      '<div class="k">过滤设备</div><div class="v">仅 <code>' + esc(s.mapping ? (s.mapping.deviceHwid || []).join(' | ') : (td.hardwareIds || []).join(' | ')) + '</code>；其他键盘不拦截</div></div>';
    html += '</div>';

    if (s.mapping && s.mapping.slots) {
      const savedCodes = s.mapping.slots.map((x) => x.scanCode);
      const repCodes = rep.keys.map((k) => k.code);
      const mismatch = savedCodes.slice().sort((a, b) => a - b).join(',') !== repCodes.slice().sort((a, b) => a - b).join(',');
      html += '<div class="card"><div class="card-head"><div class="card-title"><h2>当前已保存的映射配置</h2>' +
        '<div class="card-sub">保存时间 ' + esc(s.mapping.updatedAt || '') + ' · 配置文件 <code>' + esc(s.configPath) + '</code></div></div>' +
        (s.kanataRunning ? '<span class="badge green">映射运行中</span>' : '<span class="badge amber">映射未运行</span>') + '</div>';
      if (mismatch) {
        html += '<div class="banner warn"><div class="banner-body"><div class="banner-title">当前保存的映射与最近检测报告不一致</div>请重新点击上方【保存配置并启用映射】以更新配置（旧配置可能缺少某个检测到的扫描码）。</div></div>';
      }
      const srows = s.mapping.slots.map((sl) => {
        const tk = Array.isArray(sl.targetKeys) ? sl.targetKeys : [];
        const outText = tk.length ? tk.map((k) => k.display || k.name).join(' + ') : (sl.target || '');
        const kind = tk.length > 1 ? '组合输出（' + tk.length + ' 个键）' : '单键输出';
        const tokens = tk.length ? tk.map((k) => k.token).join(' ') : '';
        return '<tr><td class="num">' + sl.order + '</td><td><code>' + esc(sl.scanHex) + '</code></td><td><span class="badge navy">' + esc(outText) + '</span></td><td class="small muted">' + kind + ' · Kanata 源键 ' + esc(sl.kanataKey) + (tokens ? ' · 输出 <code>' + esc(tokens) + '</code>' : '') + '</td></tr>';
      }).join('');
      html += '<div class="table-wrap"><table><thead><tr><th class="num">顺序</th><th>已映射扫描码</th><th>输出按键</th><th>说明</th></tr></thead><tbody>' + srows + '</tbody></table></div>';
      html += '<div class="row mt-12"><button class="btn btn-ghost btn-sm" data-action="open-folder" data-folder="config">打开配置目录</button>' +
        '<button class="btn btn-ghost btn-sm" data-action="goto" data-tab="verify">去验证测试 →</button></div></div>';
    }
    root.innerHTML = html;
  }

  // ------------------------------------------------------------------ actions: status
  async function installDriver() {
    if (busy.install) return;
    busy.install = true;
    setBanner('info', '正在请求管理员权限并安装 Interception 驱动…请在弹出的 UAC 窗口点击“是”。', { title: '安装驱动' });
    renderAll();
    try {
      const res = await invoke('install_driver');
      setBanner(res.ok ? (res.needsReboot ? 'warn' : 'ok') : 'err', res.message, { title: '安装 Interception 驱动', needsReboot: res.needsReboot });
    } catch (e) {
      setBanner('err', err(e), { title: '安装 Interception 驱动失败' });
    }
    busy.install = false;
    await refreshStatus(true);
  }

  async function applyMapping() {
    if (busy.apply) return;
    if (!report) return;
    ensureEditState();
    const invalid = validateEditDraft();
    if (invalid) {
      setBanner('err', invalid, { title: '映射设置无效' });
      return;
    }
    busy.apply = true;
    setBanner('info', '正在请求管理员权限并应用配置…请在弹出的 UAC 窗口点击“是”。', { title: '保存并启用映射' });
    renderAll();
    try {
      const mapping = buildMappingPayload();
      const res = await invoke('apply_mapping', { enableMappingTask: applyEnableMappingTask, mapping: mapping });
      setBanner(res.ok ? 'ok' : 'err', res.message, { title: '保存并启用映射', needsReboot: res.needsReboot });
    } catch (e) {
      setBanner('err', err(e), { title: '保存并启用映射失败' });
    }
    busy.apply = false;
    await refreshStatus(true);
  }

  async function startMapping() {
    if (busy.map) return;
    busy.map = true;
    setBanner('info', '正在请求管理员权限并启动映射…请在弹出的 UAC 窗口点击“是”。', { title: '启动映射' });
    renderAll();
    try {
      const res = await invoke('start_mapping');
      setBanner(res.ok ? 'ok' : 'err', res.message, { title: '启动映射' });
    } catch (e) {
      setBanner('err', err(e), { title: '启动映射失败' });
    }
    busy.map = false;
    await refreshStatus(true);
  }

  async function stopMapping() {
    if (busy.map) return;
    busy.map = true;
    setBanner('info', '正在请求管理员权限并停止映射…请在弹出的 UAC 窗口点击“是”。', { title: '停止映射' });
    renderAll();
    try {
      const res = await invoke('stop_mapping');
      setBanner(res.ok ? 'warn' : 'err', res.message, { title: '停止映射' });
    } catch (e) {
      setBanner('err', err(e), { title: '停止映射失败' });
    }
    busy.map = false;
    await refreshStatus(true);
  }

  // 输入任务名时只更新提示与按钮状态，不重绘整个页面（避免失焦和打断中文输入法）。
  function onTaskNameInput(raw) {
    taskNameDraft = String(raw == null ? '' : raw);
    const s = status || {};
    const task = s.task || {};
    const draftCheck = validateTaskName(taskNameDraft);
    const savedTaskName = (task && task.name) || s.taskName || '';
    const draftDirty = draftCheck.name !== savedTaskName;
    const hint = $('#task-name-hint');
    if (hint) {
      let html = '';
      if (draftCheck.ok) {
        if (draftDirty) {
          html = '<span class="text-warn">保存后会注册新任务「' + esc(draftCheck.name) + '」' +
            (task.found ? '，并删除旧任务「' + esc(savedTaskName) + '」' : '') +
            '；同时停止当前映射并通过新任务重新启动。</span>';
        } else if (task.ok) {
          html = '当前任务名已保存到 <code>' + esc(s.baseDir || '') + '\\config\\settings.json</code>。修改名称后可重命名任务；点击按钮可按当前名称重新设置并启动映射。';
        } else {
          html = '仅支持中文、英文字母、数字、空格及 - _ . ( )，最长 ' + MAX_TASK_NAME_CHARS + ' 个字符；设置后会写入 <code>' + esc(s.baseDir || '') + '\\config\\settings.json</code> 并立即启动映射。';
        }
      } else {
        html = '<span class="text-err">' + esc(draftCheck.error) + '</span>';
      }
      hint.innerHTML = html;
    }
    const setBtn = $('#set-mapping-task-btn');
    if (setBtn) {
      setBtn.disabled = busy.autostart || !s.admin || !draftCheck.ok;
      setBtn.textContent = task.ok && !draftDirty ? '重新设置 / 启动映射' : '设置开机映射任务';
    }
  }

  async function setMappingTask() {
    if (busy.autostart) return;
    const check = validateTaskName(taskNameDraft);
    if (!check.ok) {
      setBanner('err', check.error, { title: '任务名称无效' });
      return;
    }
    const name = check.name;
    const ae = document.activeElement;
    if (ae && ae.id === 'task-name-input') ae.blur();
    taskNameDraft = name;
    busy.autostart = true;
    setBanner('info', '正在设置开机自动映射任务「' + name + '」…（注册/更新计划任务并启动映射，可能需要数十秒）', { title: '设置开机自动映射任务' });
    renderAll();
    try {
      const res = await invoke('set_mapping_task', { taskName: name });
      setBanner(res.ok ? 'ok' : 'err', res.message, { title: '设置开机自动映射任务' });
    } catch (e) {
      setBanner('err', err(e), { title: '设置开机自动映射任务失败' });
    }
    busy.autostart = false;
    await refreshStatus(true);
  }

  async function removeMappingTask() {
    if (busy.autostart) return;
    const name = currentTaskName();
    busy.autostart = true;
    setBanner('info', '正在移除开机自动映射任务「' + name + '」并恢复手动映射…', { title: '移除开机自动映射任务' });
    renderAll();
    try {
      const res = await invoke('remove_mapping_task');
      setBanner(res.ok ? 'ok' : 'err', res.message, { title: '移除开机自动映射任务' });
    } catch (e) {
      setBanner('err', err(e), { title: '移除开机自动映射任务失败' });
    }
    busy.autostart = false;
    await refreshStatus(true);
  }

  // ------------------------------------------------------------------ modal & rollback/reboot/quit
  function showModal(html) {
    const root = $('#modal-root');
    if (!root) return;
    root.innerHTML = '<div class="modal-overlay" data-action="modal-backdrop"><div class="modal">' + html + '</div></div>';
  }
  let closeSeq = 0;
  function closeModal() {
    closeSeq++;
    const root = $('#modal-root');
    if (root) root.innerHTML = '';
  }
  function showRollbackModal() {
    const baseDir = (status && status.baseDir) || '程序目录';
    const taskName = currentTaskName() || 'JpKeyMap-Kanata';
    showModal(
      '<h2>确认回滚并卸载 Interception 驱动？</h2>' +
      '<p class="small muted">此操作会恢复内置键盘的原始按键行为，并需要重启电脑完成清理。</p>' +
      '<ul>' +
      '<li>停止 Kanata 映射进程与后台守护进程</li>' +
      '<li>删除开机自动映射计划任务 <code>' + esc(taskName) + '</code>（含旧版任务）</li>' +
      '<li>导出回滚前快照到 <code>' + esc(baseDir) + '\\backup\\rollback-时间戳\\</code></li>' +
      '<li>执行 <code>install-interception.exe /uninstall</code> 卸载驱动</li>' +
      '<li>从安装前备份恢复键盘/鼠标类 UpperFilters（失败时重置为 Windows 默认值）</li>' +
      '<li>清理残留的 keyboard / mouse 驱动服务键（如存在）</li>' +
      '<li>完成后提示重启电脑；重启后驱动不再加载、按键恢复原样</li>' +
      '</ul>' +
      '<p class="small muted">不会删除备份、日志与安装目录；不会创建/修改系统还原点。如之后要重新启用，需要重新安装驱动并重启。</p>' +
      '<div class="modal-actions"><button class="btn btn-ghost" data-action="modal-close">取消</button>' +
      '<button class="btn btn-danger" data-action="rollback-confirm">确认回滚并卸载</button></div>'
    );
  }
  async function doRollback() {
    if (busy.rollback) return;
    closeModal();
    busy.rollback = true;
    setBanner('info', '正在请求管理员权限并执行回滚（停止映射、卸载驱动、恢复注册表）…请在弹出的 UAC 窗口点击“是”。', { title: '一键回滚' });
    renderAll();
    let res = null;
    try {
      res = await invoke('rollback_all');
      setBanner(res.ok ? (res.needsReboot ? 'warn' : 'ok') : 'err', res.message, { title: '一键回滚', needsReboot: res.needsReboot });
    } catch (e) {
      setBanner('err', err(e), { title: '一键回滚未完成' });
    }
    busy.rollback = false;
    await refreshStatus(true);
  }
  function showRebootModal() {
    showModal(
      '<h2>确定立即重启电脑？</h2><p>请先保存其他程序中的工作。重启后系统会完成驱动安装或清理。</p>' +
      '<div class="modal-actions"><button class="btn btn-ghost" data-action="modal-close">取消</button>' +
      '<button class="btn btn-accent" data-action="reboot-confirm">立即重启</button></div>'
    );
  }
  async function doReboot() {
    setBanner('warn', '正在请求管理员权限并立即重启电脑…', { title: '重启电脑' });
    try {
      await invoke('reboot');
    } catch (e) {
      toast('重启请求未执行：' + err(e), 'err');
      setBanner('err', err(e), { title: '重启请求未执行' });
    }
  }
  async function showCloseConfirm() {
    const seq = ++closeSeq;
    const taskName = currentTaskName() || 'JpKeyMap-Kanata';
    showModal(
      '<h2>正在检查计划任务…</h2>' +
      '<p class="small muted">正在确认开机自动映射计划任务 <code>' + esc(taskName) + '</code> 是否设置成功，请稍候…</p>'
    );
    let c = null;
    try {
      c = await invoke('get_close_check');
    } catch (e) {
      c = { admin: false, taskName: taskName, taskFound: false, taskEnabled: false, taskRunning: false, taskActionOk: false, taskOk: false, taskState: '', taskError: err(e), kanataRunning: false, kanataPid: null };
    }
    if (seq !== closeSeq) return;
    renderCloseCheckModal(c || {});
  }
  function renderCloseCheckModal(c) {
    const taskOk = !!c.taskOk;
    const running = !!c.taskRunning;
    const kanata = !!c.kanataRunning;
    const allOk = taskOk && running && kanata;
    const taskName = c.taskName || currentTaskName() || 'JpKeyMap-Kanata';
    let taskBadge = '';
    let taskText = '';
    if (!c.admin) {
      taskBadge = '<span class="badge gray">无法查询</span>';
      taskText = '需要以管理员身份运行本程序才能查询计划任务状态' + (c.taskError ? '（' + esc(c.taskError) + '）' : '');
    } else if (!c.taskFound) {
      taskBadge = '<span class="badge red">未设置</span>';
      taskText = '未找到计划任务「' + esc(taskName) + '」' + (c.taskError ? '：' + esc(c.taskError) : '');
    } else if (!c.taskEnabled) {
      taskBadge = '<span class="badge red">已禁用</span>';
      taskText = '计划任务「' + esc(taskName) + '」存在但已被禁用';
    } else if (!c.taskActionOk) {
      taskBadge = '<span class="badge red">动作异常</span>';
      taskText = '计划任务「' + esc(taskName) + '」存在，但启动命令不是预期的 JpKeyMap.exe --op run-kanata';
    } else if (!running) {
      taskBadge = '<span class="badge amber">已配置 · 未运行</span>';
      taskText = '计划任务「' + esc(taskName) + '」已启用，但当前状态为 ' + esc(c.taskState || '未知') + '（未在后台运行）';
    } else {
      taskBadge = '<span class="badge green">已启用 · 运行中</span>';
      taskText = '计划任务「' + esc(taskName) + '」已设置成功（SYSTEM 后台守护运行中）';
    }
    let overallCls = 'err';
    let overallHtml = '';
    if (allOk) {
      overallCls = 'ok';
      overallHtml = '<b>计划任务设置成功：</b>关闭窗口后映射继续由后台守护进程与 Kanata 运行，重启电脑后也会自动生效。';
    } else if (taskOk && !running) {
      overallCls = 'warn';
      overallHtml = '<b>提醒：</b>计划任务已配置但没有在运行。关闭窗口后当前已运行的映射不受影响，但开机映射任务状态异常，建议返回设置点击【重新设置 / 启动映射】。';
    } else if (taskOk && running && !kanata) {
      overallCls = 'warn';
      overallHtml = '<b>提醒：</b>计划任务正在运行，但当前没有检测到 Kanata 映射进程。关闭窗口不会修复映射，请先到【状态与安装】页检查驱动和映射。';
    } else if (!c.admin) {
      overallCls = 'warn';
      overallHtml = '<b>无法确认：</b>当前不是管理员权限，无法查询计划任务。关闭窗口只会结束设置界面，不会停止后台映射；如需确认开机映射任务，请以管理员身份重新运行本程序。';
    } else {
      overallCls = 'err';
      overallHtml = '<b>计划任务未设置成功：</b>关闭窗口后重启电脑时映射不会自动生效。建议先取消，到【状态与安装】页设置开机自动映射任务，或【检测映射】页保存并启用映射。' + (kanata ? '（当前映射进程仍在运行，关闭本次不会停止它，但重启后不会恢复。）' : '');
    }
    const confirmLabel = allOk ? '关闭窗口' : '仍要关闭';
    showModal(
      '<h2>关闭设置界面？</h2>' +
      '<div class="kv mt-12">' +
      '<div class="k">计划任务</div><div class="v">' + taskBadge + ' ' + taskText + '</div>' +
      '<div class="k">后台映射</div><div class="v">' + (kanata ? '<span class="badge green">运行中</span> Kanata PID ' + Number(c.kanataPid || 0) : '<span class="badge amber">未运行</span>') + '</div>' +
      '</div>' +
      '<div class="banner ' + overallCls + ' mt-12" style="margin-bottom:0"><div class="banner-body">' + overallHtml + '</div></div>' +
      '<p class="small muted mt-12">关闭窗口会结束设置界面进程并释放 WebView 内存；后台映射由 SYSTEM 计划任务守护，不会停止。如需停止映射，请先点击【停止映射】或【一键回滚】。</p>' +
      '<div class="modal-actions"><button class="btn btn-ghost" data-action="modal-close">返回设置</button>' +
      '<button class="btn ' + (allOk ? 'btn-primary' : 'btn-danger') + '" data-action="quit-confirm">' + confirmLabel + '</button></div>'
    );
  }

  // ------------------------------------------------------------------ verify tab
  function renderCountsGrid(summary, markPass) {
    const keys = summary.keys || [];
    return '<div class="counts-grid">' + keys.map((k) => {
      const ok = markPass ? (k.down >= 1 && k.up >= 1 && k.down === k.up) : (k.down === 0 && k.up === 0);
      return '<div class="count-cell ' + (ok ? 'ok' : 'bad') + '"><div class="target">' + esc(k.target) + '</div><div class="cnt">按下 ' + k.down + ' / 松开 ' + k.up + '</div></div>';
    }).join('') + '</div>';
  }

  function renderTestCard(kind) {
    const isActive = verify.active === kind;
    const res = verify[kind] || null;
    const hookOk = !!(status && status.hookReady);
    const mapOk = !!(status && status.kanataRunning);
    const canStart = hookOk && mapOk && !verify.busy && !verify.active;
    const targetsText = currentTargetNamesText();
    const title = kind === 'baseline' ? '测试 A · 普通键与外接键盘不受影响' : '测试 B · 5 个特殊键 → 配置的输出按键';
    const desc = kind === 'baseline'
      ? '点击【开始采集】后约 10 秒内：在内置键盘上按一些普通按键（如 a、s、d、空格、回车、方向键）；如果连接了外接键盘，也请在外接键盘上按键（字母、方向键、功能键等）。期望：钩子捕获 0 个目标按键事件（当前输出目标：' + targetsText + '）。若某个输出目标本身就是普通按键或修饰键，请避免按它。'
      : '点击【开始采集】后约 15 秒内：依次按下之前检测到的 5 个特殊键各一次（每个按一下后松开）。若某个特殊键配置为组合输出（例如 Ctrl + Shift + Esc），按一次该特殊键会同时输出组合里的全部按键，每个目标键都会各自记录到按下与释放。期望：输出目标（' + targetsText + '）每个至少捕获到 1 次按下 + 1 次释放，且按下/释放次数成对相等。';
    let cls = 'test-card';
    if (isActive) cls += ' active';
    else if (res && res.pass === true) cls += ' pass';
    else if (res && res.pass === false) cls += ' fail';
    let html = '<div class="' + cls + '"><h3>' + esc(title) +
      (isActive ? '<span class="badge navy" style="margin-left:auto">采集中</span>' : (res && res.pass === true ? '<span class="badge green" style="margin-left:auto">通过</span>' : (res && res.pass === false ? '<span class="badge red" style="margin-left:auto">未通过</span>' : ''))) + '</h3>' +
      '<p class="small muted">' + esc(desc) + '</p>';
    if (isActive) {
      html += '<div class="mt-8"><span class="live-dot"></span><b>正在采集…</b> <span id="verify-elapsed-' + kind + '">0.0 秒</span></div>' +
        '<div id="verify-live-' + kind + '" class="event-feed"></div>' +
        '<div class="row mt-12"><button class="btn btn-primary" data-action="verify-end" ' + (verify.busy ? 'disabled' : '') + '>' + (verify.busy ? '<span class="spinner"></span> 正在判定…' : '结束采集并判定') + '</button><span class="small muted">完成后点击此按钮查看结果</span></div>';
    } else {
      html += '<div class="row mt-8"><button class="btn ' + (res ? 'btn-ghost' : 'btn-primary') + '" data-action="verify-begin" data-kind="' + kind + '" ' + (canStart ? '' : 'disabled') + '>' + (res ? '重新测试' : '开始采集') + '</button>' +
        (!mapOk ? '<span class="small text-warn">需先让映射处于运行中</span>' : (!hookOk ? '<span class="small text-err">键盘钩子未就绪</span>' : (verify.active && !isActive ? '<span class="small muted">另一项测试正在采集</span>' : ''))) + '</div>';
      if (res && res.summary) {
        if (kind === 'baseline') {
          if (res.pass) {
            html += '<div class="banner ok mt-12" style="margin-bottom:0"><div class="banner-body"><b>通过：</b>采集窗口内未捕获到任何目标按键事件（共 0 个）。请自行确认采集时普通键/外接键盘输入正常。</div></div>';
          } else {
            html += '<div class="banner err mt-12" style="margin-bottom:0"><div class="banner-body"><b>未通过：</b>采集窗口内捕获到 ' + res.summary.totalEvents + ' 个目标按键事件。可能普通键/外接键盘触发了映射；若你按到了 5 个特殊键或目标键本身，请改用测试 B 或重新采集。</div></div>' + renderCountsGrid(res.summary, false);
          }
        } else {
          if (res.pass) {
            html += '<div class="banner ok mt-12" style="margin-bottom:0"><div class="banner-body"><b>通过：</b>配置的输出按键（' + esc(targetsText) + '）均捕获到按下与释放（共 ' + res.summary.totalEvents + ' 个事件）。</div></div>' + renderCountsGrid(res.summary, true);
          } else {
            const bad = (res.summary.keys || []).filter((k) => !(k.down >= 1 && k.up >= 1 && k.down === k.up));
            html += '<div class="banner err mt-12" style="margin-bottom:0"><div class="banner-body"><b>未通过：</b>' + (bad.length ? '以下目标键未正常捕获：' + bad.map((k) => esc(k.target) + '（按下 ' + k.down + ' / 松开 ' + k.up + '）').join('、') : '事件数量异常') + '。请确认映射正在运行，并在采集期间把 5 个特殊键各按一次。</div></div>' + renderCountsGrid(res.summary, true);
          }
        }
      }
    }
    html += '</div>';
    return html;
  }

  function renderVerifyTab() {
    const root = $('#tab-verify');
    if (!root) return;
    const s = status;
    if (!s) { root.innerHTML = '<div class="card">正在读取系统状态…</div>'; return; }
    const hookOk = !!s.hookReady;
    const mappingOk = !!s.kanataRunning;
    let html = '<div class="card"><div class="card-head"><span class="step-badge">4</span><div class="card-title"><h2>验证测试</h2>' +
      '<div class="card-sub">通过系统级键盘钩子（WH_KEYBOARD_LL）观察到达 Windows 的按键（只记录、不拦截、不注入）；当前配置目标：' + esc(currentTargetNamesText()) + '</div></div></div>' +
      '<div class="check-line">' + checkIcon(s.driverInstalled && s.driverRunning) + ' Interception 驱动运行中</div>' +
      '<div class="check-line">' + checkIcon(!!s.configExists) + ' 映射配置已保存</div>' +
      '<div class="check-line">' + checkIcon(mappingOk) + ' Kanata 映射运行中' + (mappingOk ? '（PID ' + s.kanataPid + '）' : '') + '</div>' +
      '<div class="check-line">' + checkIcon(hookOk) + ' 验证键盘钩子就绪</div>';
    if (!mappingOk) {
      html += '<div class="banner warn mt-12"><div class="banner-body">映射当前未运行。验证前请先在【状态与安装】页点击【启动映射】，或在【检测映射】页保存并启用。' +
        '<div class="banner-actions"><button class="btn btn-soft btn-sm" data-action="goto" data-tab="status">去状态页</button></div></div></div>';
    }
    if (!hookOk) {
      html += '<div class="banner err mt-12"><div class="banner-body">键盘钩子未就绪：可能被安全软件拦截，验证测试暂不可用。</div></div>';
    }
    html += '</div>';
    html += '<div class="grid-2">' + renderTestCard('baseline') + renderTestCard('mapping') + '</div>';
    html += '<div class="card"><div class="card-head"><div class="card-title"><h2>验证清单</h2>' +
      '<div class="card-sub">仅代表本次开机会话的验证结果；重启后请回到状态页确认并在需要时重新验证</div></div></div>';
    const items = [
      ['Interception 驱动运行中', s.driverInstalled && s.driverRunning],
      ['开机自动映射任务已设置' + (currentTaskName() ? '（' + currentTaskName() + '）' : ''), !!s.autostartEnabled],
      ['Kanata 映射运行中', mappingOk],
      ['测试 A：普通键 / 外接键盘未触发目标按键映射', !!(verify.baseline && verify.baseline.pass === true)],
      ['测试 B：5 个特殊键输出到配置的目标按键', !!(verify.mapping && verify.mapping.pass === true)],
    ];
    html += items.map(([label, ok]) => '<div class="check-line">' + checkIcon(ok) + ' ' + esc(label) + '</div>').join('');
    html += '</div>';
    root.innerHTML = html;
    if (verify.active) updateVerifyLive();
  }

  function feedHtml() {
    if (!verify.events.length) return '<div class="ev" style="color:#94a3b8">（尚未捕获到键盘事件）</div>';
    return verify.events.slice(-30).map((e) =>
      '<div class="ev"><span>' + esc(String(e.ts || '').slice(11)) + '</span><span class="' + (e.down ? 'down' : 'up') + '">' + (e.down ? '按下' : '松开') + '</span><span><b>' + esc(e.target) + '</b></span><span>VK 0x' + Number(e.vk).toString(16).toUpperCase().padStart(2, '0') + ' · scan 0x' + Number(e.scan).toString(16).toUpperCase().padStart(2, '0') + '</span></div>'
    ).join('');
  }
  function updateVerifyLive() {
    if (!verify.active) return;
    const feed = document.getElementById('verify-live-' + verify.active);
    if (feed) feed.innerHTML = feedHtml();
    const el = document.getElementById('verify-elapsed-' + verify.active);
    if (el) el.textContent = ((Date.now() - verify.startedAt) / 1000).toFixed(1) + ' 秒';
  }
  function stopLiveViewer() {
    if (verify.livePoll) { clearInterval(verify.livePoll); verify.livePoll = null; }
    if (verify.liveClock) { clearInterval(verify.liveClock); verify.liveClock = null; }
  }
  function startLiveViewer() {
    stopLiveViewer();
    if (!verify.active) return;
    verify.liveClock = setInterval(() => {
      const el = document.getElementById('verify-elapsed-' + verify.active);
      if (el) el.textContent = ((Date.now() - verify.startedAt) / 1000).toFixed(1) + ' 秒';
    }, 100);
    verify.livePoll = setInterval(async () => {
      if (!verify.active) return;
      try {
        const evs = await invoke('hook_snapshot');
        verify.events = (evs || []).filter((e) => e.phase === 'window').slice(-30);
        updateVerifyLive();
      } catch (_) { /* ignore */ }
    }, 350);
    updateVerifyLive();
  }

  async function beginTest(kind) {
    if (verify.busy) return;
    if (!status || !status.hookReady) { toast('键盘钩子未就绪，无法开始验证。', 'err'); return; }
    if (!status.kanataRunning) { toast('映射未运行：请先启动映射再验证。', 'err'); return; }
    if (verify.active) return;
    verify.busy = true;
    verify.active = kind;
    verify[kind] = null;
    verify.startedAt = Date.now();
    verify.events = [];
    renderVerifyTab();
    try {
      await invoke('verify_begin');
    } catch (e) {
      verify.active = null;
      toast('开始采集失败：' + err(e), 'err');
    }
    verify.busy = false;
    renderVerifyTab();
    startLiveViewer();
  }

  function evaluateTest(kind, summary) {
    const keys = summary.keys || [];
    if (kind === 'baseline') {
      return { summary: summary, pass: summary.totalEvents === 0 };
    }
    const pass = keys.length >= 1 && keys.every((k) => k.down >= 1 && k.up >= 1 && k.down === k.up);
    return { summary: summary, pass: pass };
  }

  async function endTest() {
    if (verify.busy || !verify.active) return;
    verify.busy = true;
    const kind = verify.active;
    const started = verify.startedAt;
    renderVerifyTab();
    try {
      const summary = await invoke('verify_end');
      verify[kind] = evaluateTest(kind, summary);
      if (verify.active === kind) verify.active = null;
      const dur = ((Date.now() - started) / 1000).toFixed(1);
      if (verify[kind].pass) toast('测试通过（采集 ' + dur + ' 秒）', 'ok');
      else toast('测试未通过（采集 ' + dur + ' 秒），请查看卡片中的计数', 'err');
    } catch (e) {
      toast('结束采集失败：' + err(e), 'err');
    }
    stopLiveViewer();
    verify.busy = false;
    renderVerifyTab();
  }

  // ------------------------------------------------------------------ logs tab
  async function loadLogs() {
    try {
      const list = await invoke('get_logs');
      logsList = list || [];
    } catch (e) {
      toast('读取日志列表失败：' + err(e), 'err');
      logsList = [];
    }
    if (selectedLog && !logsList.some((l) => l.name === selectedLog)) {
      selectedLog = null;
      logContent = '';
    }
    if (!selectedLog && logsList.length) {
      const preferred = logsList.find((l) => l.name === 'ops.log') || logsList[0];
      await selectLog(preferred.name);
      return;
    }
    renderLogsTab();
    if (selectedLog && !logContent && !logLoading) loadLogContent(selectedLog);
  }
  async function selectLog(name) {
    selectedLog = name;
    logMissing = false;
    renderLogsTab();
    await loadLogContent(name);
  }
  async function loadLogContent(name) {
    if (!name) return;
    logLoading = true;
    renderLogsTab();
    try {
      const txt = await invoke('read_log', { name: name });
      if (selectedLog === name) logContent = txt;
    } catch (e) {
      if (selectedLog === name) logContent = '读取失败：' + err(e);
    }
    logLoading = false;
    renderLogsTab();
    const pre = document.getElementById('log-pre');
    if (pre) pre.scrollTop = pre.scrollHeight;
  }
  function renderLogsTab() {
    const root = $('#tab-logs');
    if (!root) return;
    const items = logsList.map((l) =>
      '<button type="button" class="log-item ' + (l.name === selectedLog ? 'active' : '') + '" data-action="log-select" data-name="' + esc(l.name) + '">' +
      '<span class="name">' + esc(l.name) + '</span><span class="meta">' + fmtSize(l.size) + ' · ' + fmtDateTime(l.modifiedMs) + '</span></button>'
    ).join('');
    let viewer = '';
    if (!selectedLog) {
      viewer = '<div class="card"><p class="muted">选择左侧日志文件查看内容。</p></div>';
    } else {
      viewer =
        '<div class="card"><div class="log-head"><div class="log-name">' + esc(selectedLog) + '</div>' +
        '<button class="btn btn-ghost btn-sm push-right" data-action="logs-refresh">刷新日志</button>' +
        '<button class="btn btn-ghost btn-sm" data-action="open-folder" data-folder="logs">打开日志目录</button></div>' +
        '<pre id="log-pre" class="log-view">' + (logLoading ? '正在读取…' : esc(logContent || '（空文件）')) + '</pre></div>';
    }
    root.innerHTML =
      '<div class="card"><div class="card-head"><div class="card-title"><h2>日志与报告</h2>' +
      '<div class="card-sub">目录 <code>C:\\ProgramData\\JpKeyMap\\logs</code> · 安装/操作/驱动/检测/回滚日志都保存在这里</div></div>' +
      '<button class="btn btn-ghost btn-sm" data-action="logs-refresh">刷新列表</button></div>' +
      '<div class="logs-layout"><div class="log-list">' + (items || '<div class="muted small">暂无日志文件</div>') + '</div><div>' + viewer + '</div></div></div>';
  }

  // ------------------------------------------------------------------ modal actions etc
  async function handleAction(action, el) {
    switch (action) {
      case 'tab': setTab(el.dataset.tab); break;
      case 'goto': setTab(el.dataset.tab); break;
      case 'banner-dismiss': clearBanner(); break;
      case 'refresh': await refreshStatus(); toast('状态已刷新', 'ok'); break;
      case 'install-driver': installDriver(); break;
      case 'detect-launch': launchDetect(); break;
      case 'apply-mapping': applyMapping(); break;
      case 'open-picker': openPicker(Number(el.dataset.index)); break;
      case 'picker-key': togglePickerKey(el.dataset.name); break;
      case 'picker-clear': picker.keys = []; renderPickerModal(); break;
      case 'picker-default': picker.keys = [TARGETS[picker.slot] || 'Delete']; renderPickerModal(); break;
      case 'picker-apply': applyPicker(); break;
      case 'set-mapping-task': setMappingTask(); break;
      case 'remove-mapping-task': removeMappingTask(); break;
      case 'start-mapping': startMapping(); break;
      case 'stop-mapping': stopMapping(); break;
      case 'open-folder':
        try { await invoke('open_folder', { which: el.dataset.folder }); } catch (e) { toast('打开目录失败：' + err(e), 'err'); }
        break;
      case 'rollback-ask': showRollbackModal(); break;
      case 'rollback-confirm': doRollback(); break;
      case 'reboot-ask': showRebootModal(); break;
      case 'reboot-confirm': closeModal(); doReboot(); break;
      case 'quit-ask': showCloseConfirm(); break;
      case 'quit-confirm': closeModal(); try { await invoke('exit_app'); } catch (e) { toast(err(e), 'err'); } break;
      case 'modal-close': closeModal(); break;
      case 'verify-begin': beginTest(el.dataset.kind); break;
      case 'verify-end': endTest(); break;
      case 'log-select': selectLog(el.dataset.name); break;
      case 'logs-refresh': await loadLogs(); toast('日志列表已刷新', 'ok'); break;
      default: break;
    }
  }

  document.addEventListener('click', (e) => {
    const el = e.target.closest('[data-action]');
    if (!el) return;
    const action = el.dataset.action;
    if (action === 'modal-backdrop') {
      if (e.target === el) closeModal();
      return;
    }
    if (el.disabled) return;
    handleAction(action, el);
  });
  document.addEventListener('input', (e) => {
    const el = e.target;
    if (el && el.id === 'task-name-input') onTaskNameInput(el.value);
  });
  document.addEventListener('change', (e) => {
    const el = e.target.closest('[data-change]');
    if (!el) return;
    if (el.dataset.change === 'apply-mapping-task') applyEnableMappingTask = el.checked;
  });
  document.addEventListener('keydown', (e) => {
    const el = e.target;
    if (el && el.id === 'task-name-input') {
      if (e.key === 'Enter') {
        e.preventDefault();
        const btn = $('#set-mapping-task-btn');
        if (btn && !btn.disabled) setMappingTask();
      }
      return;
    }
    if (e.key === 'Escape') closeModal();
  });

  // ------------------------------------------------------------------ detection child window
  function friendlyDetectView(v) { return v || {}; }

  function renderDetectChild(rawView, actionError) {
    const v = friendlyDetectView(rawView);
    const devices = v.devices || [];
    const devText = devices.length
      ? 'Interception 键盘设备：\n' + devices.map((d) => {
          const name = (d.hardwareIds && d.hardwareIds[0]) || '?';
          return '  Device #' + d.device + '：' + name + (d.device === v.targetDevice ? '  [内置键盘（检测目标）]' : '  [已排除（非内置/虚拟键盘）]');
        }).join('\n')
      : '正在读取 Interception 键盘设备列表…';
    const devEl = $('#dc-devices'); if (devEl) devEl.textContent = devText;

    const stEl = $('#dc-status');
    const detEl = $('#dc-detail');
    const footEl = $('#dc-footer');
    const startBtn = $('#dc-start');
    const restartBtn = $('#dc-restart');
    const listEl = $('#dc-list');
    const phase = v.phase || 'starting';
    const completed = v.completed || [];
    let stText = '', detText = '', cls = '', footText = '本工具只读取内置键盘（ACPI\\MSFT0001）；所有按键都会原样透传给 Windows；外接/虚拟键盘不会计入。', footCls = '';
    let startDisabled = true, restartDisabled = true;
    if (phase === 'starting') {
      stText = '正在初始化 Interception 捕获…'; detText = '需要驱动已加载，并以管理员身份运行。'; cls = '';
    } else if (phase === 'ready') {
      stText = '驱动已就绪，请点击下方【开始检测】'; detText = ''; cls = 'ready'; startDisabled = false;
    } else if (phase === 'running') {
      const n = Math.min(5, completed.length + 1);
      const tgt = TARGETS[n - 1];
      stText = '步骤 ' + n + '/5：请按【第 ' + n + ' 个特殊键】3 次（→ ' + tgt + '）';
      if (v.current) {
        detText = '当前扫描码 ' + v.current.display + '：已按下 ' + v.current.presses + '/3 次，已松开 ' + v.current.releases + '/3 次。每次按下后请松开，请连续按同一个键 3 次。';
      } else {
        detText = '等待按下第 ' + n + ' 个键…每次按下后请松开，请连续按同一个键 3 次。';
      }
      cls = 'running'; restartDisabled = false;
    } else if (phase === 'error') {
      const initFailed = !!v.initError;
      stText = initFailed ? 'Interception 捕获初始化失败，无法继续' : '检测异常，已停止计数';
      detText = v.error || v.initError || '未知错误';
      cls = 'err';
      footText = initFailed ? '请检查驱动是否已安装并在运行，然后重新打开检测窗口。' : '如果按错键或按了别的键：请点击【重新开始】清空本轮计数。';
      footCls = 'err';
      restartDisabled = initFailed;
    } else if (phase === 'done') {
      stText = '检测完成：已找到 5 个唯一按键并完成归类！';
      detText = '检测报告已保存。窗口约 1.5 秒后自动关闭；关闭后键盘恢复原样，映射尚未启用。';
      cls = 'done';
      footText = '也可以点击【关闭/取消】立即关闭窗口。';
    } else {
      stText = '正在等待检测引擎初始化…';
    }
    if (actionError) {
      footText = actionError;
      footCls = 'err';
      if (!detText || phase !== 'error') detText = '';
    }
    if (stEl) { stEl.textContent = stText; stEl.className = 'detect-status ' + cls; }
    if (detEl) { detEl.textContent = detText; detEl.className = 'detect-detail' + (cls === 'err' ? ' err' : ''); }
    if (footEl) { footEl.textContent = footText; footEl.className = 'detect-footer' + (footCls ? ' ' + footCls : ''); }
    if (startBtn) startBtn.disabled = startDisabled;
    if (restartBtn) restartBtn.disabled = restartDisabled;

    let lines = '';
    completed.forEach((k) => {
      lines += '<div class="dl-done">✔ 第 ' + k.order + ' 个键：扫描码 ' + esc(k.display) + '（code=' + esc(k.codeHex) + '） → ' + esc(k.target) + '  按下 ' + k.pressCount + ' 次 / 松开 ' + k.releaseCount + ' 次</div>';
    });
    for (let i = completed.length + 1; i <= 5; i++) {
      const tgt = TARGETS[i - 1];
      if (phase === 'running' && i === completed.length + 1 && v.current) {
        lines += '<div class="dl-current">▶ 正在采集第 ' + i + ' 个键：扫描码 ' + esc(v.current.display) + '，已按下 ' + v.current.presses + '/3 次，已松开 ' + v.current.releases + '/3 次</div>';
      } else {
        lines += '<div class="dl-todo">○ 第 ' + i + ' 个键：待检测 → ' + tgt + '</div>';
      }
    }
    if (listEl) listEl.innerHTML = lines;
  }

  async function childStart() {
    if (child.exiting) return;
    child.actionError = null;
    try {
      await invoke('detect_start');
    } catch (e) {
      child.actionError = err(e);
      renderDetectChild(child.lastView, child.actionError);
      return;
    }
    renderDetectChild(child.lastView, null);
  }

  async function childLoop() {
    if (child.exiting) return;
    try {
      const v = await invoke('detect_view');
      child.lastView = v;
      renderDetectChild(v, child.actionError);
      if (v && v.phase === 'done' && !child.exiting) {
        child.exiting = true;
        setTimeout(() => { invoke('exit_app').catch(() => {}); }, 1500);
        return;
      }
    } catch (e) {
      /* keep polling */
    }
    if (!child.exiting) setTimeout(childLoop, 90);
  }

  function bootDetectChild() {
    const page = $('#detect-page'); if (page) page.classList.remove('hidden');
    const shell = $('#app-shell'); if (shell) shell.classList.add('hidden');
    document.title = '日文键盘映射 · 按键检测';
    const startBtn = $('#dc-start'); if (startBtn) startBtn.addEventListener('click', childStart);
    const restartBtn = $('#dc-restart'); if (restartBtn) restartBtn.addEventListener('click', childStart);
    const closeBtn = $('#dc-close'); if (closeBtn) closeBtn.addEventListener('click', () => { invoke('exit_app').catch(() => {}); });
    childLoop();
  }

  // ------------------------------------------------------------------ boot
  async function boot() {
    // Decide whether this process is the detection child window.
    try {
      const view = await invoke('detect_view');
      if (view && view.token) {
        bootDetectChild();
        return;
      }
    } catch (_) { /* normal mode continues */ }

    const shell = $('#app-shell'); if (shell) shell.classList.remove('hidden');
    targetOptions = TARGETS.map((n) => ({ name: n, label: n, display: n, token: TARGET_META[n].token, vk: TARGET_META[n].vk, modifier: TARGET_META[n].modifier }));
    try {
      const opts = await invoke('get_target_options');
      if (Array.isArray(opts) && opts.length) targetOptions = opts;
    } catch (_) { /* fallback to the built-in default targets */ }
    await refreshStatus(true);
    try {
      const rep = await invoke('get_report');
      if (rep) report = rep;
    } catch (_) { /* no report yet */ }
    if (report) {
      const v = validateReport(report);
      if (!v.ok) report = report; // still show report card (validated in UI)
    }
    // restore apply checkbox default true
    applyEnableMappingTask = true;
    setTab('status');
    try { await window.__TAURI__.event.listen('ui-close-requested', () => { showCloseConfirm(); }); } catch (_) { /* ignore */ }
    if (statusTimer) clearInterval(statusTimer);
    statusTimer = setInterval(() => {
      if (document.hidden) return;
      refreshStatus(true);
    }, 5000);
  }

  window.addEventListener('DOMContentLoaded', boot);
  window.addEventListener('beforeunload', () => { stopLiveViewer(); stopDetectPolling(); });
})();
