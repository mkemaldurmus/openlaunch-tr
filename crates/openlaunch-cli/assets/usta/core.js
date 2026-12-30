/* OpenLaunch Usta — core.js: hata yakalama, DOM yardımcıları, API, modal, toast, uzman günlüğü. */
(function () {
  'use strict';

  var CFG = window.USTA_CONFIG || { token: '', mode: '', modeLabel: '', version: '' };
  var ERR_EL_ID = '__usta_js_errors';
  var MODE_LABELS = {
    sim: 'Simülasyon', simulation: 'Simülasyon', demo: 'Simülasyon',
    read: 'Salt Okunur', readonly: 'Salt Okunur', read_only: 'Salt Okunur',
    clear: 'Arıza Silme', dtc_clear: 'Arıza Silme',
    service: 'Servis Yazma', write: 'Servis Yazma', real_write: 'Servis Yazma', service_write: 'Servis Yazma'
  };

  function recordError(msg) {
    var text = String(msg == null ? '' : msg);
    try {
      var el = document.getElementById(ERR_EL_ID);
      if (el) { el.textContent += text + '\n'; }
      else if (window.__ustaRecordError) { window.__ustaRecordError(text); }
    } catch (_) { /* yoksay */ }
  }
  if (Array.isArray(window.__USTA_ERR_QUEUE) && window.__USTA_ERR_QUEUE.length) {
    window.__USTA_ERR_QUEUE.splice(0).forEach(recordError);
  }
  window.__ustaRecordError = recordError;

  function modeClass(mode, label) {
    var s = String(mode || '').toLowerCase();
    var l = String(label || '').toLocaleLowerCase('tr');
    if (s.indexOf('sim') >= 0 || s.indexOf('demo') >= 0 || l.indexOf('simülasyon') >= 0) return 'mode-sim';
    if (s.indexOf('clear') >= 0 || l.indexOf('silme') >= 0) return 'mode-clear';
    if (s.indexOf('write') >= 0 || s.indexOf('service') >= 0 || l.indexOf('yazma') >= 0) return 'mode-write';
    return 'mode-read';
  }

  // ---------- DOM yardımcıları (tüm sunucu verisi textContent ile yazılır) ----------
  function appendChildren(node, children) {
    if (children === null || children === undefined || children === false) return;
    if (Array.isArray(children)) { children.forEach(function (c) { appendChildren(node, c); }); return; }
    if (children instanceof Node) { node.appendChild(children); return; }
    node.appendChild(document.createTextNode(String(children)));
  }
  function el(tag, attrs, children) {
    var node = document.createElement(tag);
    if (attrs) {
      Object.keys(attrs).forEach(function (k) {
        var v = attrs[k];
        if (v === null || v === undefined || v === false) return;
        if (k === 'text') { node.textContent = String(v); }
        else if (k === 'class') { node.className = v; }
        else if (k === 'dataset') { Object.keys(v).forEach(function (d) { node.dataset[d] = String(v[d]); }); }
        else if (k === 'style' && typeof v === 'object') { Object.keys(v).forEach(function (p) { try { node.style[p] = v[p]; } catch (_) {} }); }
        else if (k.indexOf('on') === 0 && typeof v === 'function') { node.addEventListener(k.slice(2).toLowerCase(), v); }
        else if (v === true) { node.setAttribute(k, ''); }
        else { node.setAttribute(k, String(v)); }
      });
    }
    appendChildren(node, children);
    return node;
  }
  function clear(node) { if (!node) return node; while (node.firstChild) node.removeChild(node.firstChild); return node; }
  function $(id) { return document.getElementById(id); }
  function txt(id, value) { var n = $(id); if (n) n.textContent = value == null ? '' : String(value); }

  function qs(params) {
    var parts = [];
    if (params) Object.keys(params).forEach(function (k) {
      var v = params[k];
      if (v === undefined || v === null || v === '') return;
      parts.push(encodeURIComponent(k) + '=' + encodeURIComponent(String(v)));
    });
    return parts.join('&');
  }

  function fmtInt(n) { var v = Number(n); return isFinite(v) ? String(Math.round(v)) : '—'; }
  function fmtNum(n, digits) {
    var v = Number(n);
    if (n === null || n === undefined || n === '' || !isFinite(v)) return '—';
    var d = digits === undefined ? 1 : digits;
    return v.toFixed(d);
  }
  function numOrNull(v) {
    if (v === null || v === undefined || v === '') return null;
    var n = Number(v);
    return isFinite(n) ? n : null;
  }
  function pretty(data) {
    try { return typeof data === 'string' ? data : JSON.stringify(data, null, 2); }
    catch (_) { return String(data); }
  }
  function formatMaybeJson(v) {
    if (v === null || v === undefined) return '';
    if (typeof v === 'object') return pretty(v);
    var s = String(v);
    try { var p = JSON.parse(s); if (p && typeof p === 'object') return pretty(p); } catch (_) { /* düz metin */ }
    return s;
  }
  function safeColor(hex, fallback) {
    return (typeof hex === 'string' && /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/.test(hex)) ? hex : (fallback || '#8a94a6');
  }
  function errText(e) { return (e && e.message) ? String(e.message) : String(e || 'Bilinmeyen hata'); }
  function isAbort(e) { return !!(e && e.name === 'AbortError'); }
  function downloadFile(filename, mime, content) {
    try {
      var blob = new Blob([content], { type: mime || 'text/plain;charset=utf-8' });
      var url = URL.createObjectURL(blob);
      var a = document.createElement('a');
      a.href = url; a.download = filename; a.style.display = 'none';
      document.body.appendChild(a); a.click();
      setTimeout(function () { try { if (a.parentNode) a.parentNode.removeChild(a); URL.revokeObjectURL(url); } catch (_) {} }, 3000);
      return true;
    } catch (_) { return false; }
  }

  // ---------- API günlüğü (Uzman / Ham Veri) ----------
  var apiLog = [];
  var rawLog = [];
  var logListeners = [];
  var expertRenderers = [];
  function emitLog() { logListeners.forEach(function (fn) { try { fn(); } catch (_) {} }); }
  function logApi(method, path, status, body) {
    apiLog.push({ time: new Date().toLocaleTimeString('tr-TR'), method: method, path: path, status: status, body: body });
    if (apiLog.length > 25) apiLog.shift();
    emitLog();
  }
  function logRaw(label, data) {
    rawLog.push({ time: new Date().toLocaleTimeString('tr-TR'), label: label, data: data });
    if (rawLog.length > 30) rawLog.shift();
    emitLog();
  }
  function clearLogs() { apiLog.length = 0; rawLog.length = 0; emitLog(); }
  function onLogChange(fn) { if (typeof fn === 'function') logListeners.push(fn); }
  function onExpertRender(fn) { if (typeof fn === 'function') expertRenderers.push(fn); }

  // ---------- Tek API kapısı: her istek X-OpenLaunch-Token başlığı taşır ----------
  async function api(path, opts) {
    opts = opts || {};
    var method = opts.method || 'GET';
    var headers = { 'X-OpenLaunch-Token': CFG.token, 'Accept': 'application/json' };
    var init = { method: method, headers: headers, cache: 'no-store' };
    if (opts.signal) init.signal = opts.signal;
    if (opts.body !== undefined) { headers['Content-Type'] = 'application/json'; init.body = JSON.stringify(opts.body); }
    var res;
    try {
      res = await fetch(path, init);
    } catch (e) {
      if (isAbort(e)) throw e;
      var ne = new Error('Sunucuya ulaşılamadı. Bağlantıyı kontrol edin.'); ne.isApi = true; ne.network = true; throw ne;
    }
    var text = '';
    try { text = await res.text(); } catch (_) { text = ''; }
    var data = null;
    try { data = text ? JSON.parse(text) : null; } catch (_) { data = null; }
    logApi(method, path, res.status, data !== null ? data : text.slice(0, 1500));
    if (!res.ok) {
      var msg = (data && (data.error || data.message)) || ('İstek reddedildi (HTTP ' + res.status + ')');
      var err = new Error(String(msg)); err.status = res.status; err.data = data; err.isApi = true;
      throw err;
    }
    if (data === null || typeof data !== 'object') {
      var pe = new Error('Sunucudan geçersiz yanıt alındı.'); pe.isApi = true; throw pe;
    }
    return data;
  }
  function apiGet(path, opts) { opts = Object.assign({}, opts || {}, { method: 'GET' }); return api(path, opts); }
  function apiPost(path, body, opts) { opts = Object.assign({}, opts || {}, { method: 'POST', body: body === undefined ? {} : body }); return api(path, opts); }

  // Rapor dosyası blob indirme — tek istisna fetch; token başlığı burada da zorunlu.
  async function fetchReportBlob(name) {
    var url = '/api/usta/report/file?name=' + encodeURIComponent(name || '');
    var res;
    try {
      res = await fetch(url, { method: 'GET', headers: { 'X-OpenLaunch-Token': CFG.token } });
    } catch (e) {
      var ne = new Error('Rapor dosyasına ulaşılamadı.'); ne.isApi = true; throw ne;
    }
    if (!res.ok) {
      var err = new Error('Rapor açılamadı (HTTP ' + res.status + ').'); err.isApi = true; err.status = res.status; throw err;
    }
    var blob = await res.blob();
    logApi('GET', url, res.status, { blob_type: blob.type || 'text/html', size_bytes: blob.size });
    return URL.createObjectURL(blob);
  }

  // ---------- Toast ----------
  function toast(message, kind) {
    var host = $('toast');
    if (!host) return;
    var item = el('div', { class: 'toast-item toast-' + (kind || 'info'), role: 'status' }, String(message == null ? '' : message));
    host.appendChild(item);
    while (host.children.length > 4) host.removeChild(host.firstChild);
    setTimeout(function () { if (item.parentNode) item.parentNode.removeChild(item); }, 5200);
  }

  // ---------- Modal ----------
  var modalState = null;
  function closeModal() {
    if (!modalState) return;
    var st = modalState; modalState = null;
    try { if (st.overlay && st.overlay.parentNode) st.overlay.parentNode.removeChild(st.overlay); } catch (_) {}
    var root = $('modalRoot');
    if (root && !root.querySelector('.modal-overlay')) document.body.classList.remove('modal-open');
    if (typeof st.onClose === 'function') { try { st.onClose(); } catch (_) {} }
    try { if (st.prevFocus && st.prevFocus.focus && document.contains(st.prevFocus)) st.prevFocus.focus(); } catch (_) {}
  }
  function openModal(opts) {
    opts = opts || {};
    closeModal();
    var root = $('modalRoot');
    if (!root) return null;
    var titleId = 'ustaModalTitle_' + Date.now();
    var overlay = el('div', { class: 'modal-overlay', dataset: { modalOverlay: '1' } });
    var dialog = el('div', { class: 'modal' + (opts.wide ? ' modal-wide' : ''), role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': titleId, tabindex: '-1' });
    var titleEl = el('h2', { id: titleId, class: 'modal-title', text: opts.title || 'Pencere' });
    var head = el('div', { class: 'modal-head' }, [
      titleEl,
      el('button', { type: 'button', class: 'icon-btn', 'aria-label': 'Pencereyi kapat', text: '✕', onclick: function () { closeModal(); } })
    ]);
    var body = el('div', { class: 'modal-body' });
    if (opts.content) appendChildren(body, opts.content);
    dialog.appendChild(head); dialog.appendChild(body); overlay.appendChild(dialog);
    overlay.addEventListener('mousedown', function (e) { if (e.target === overlay) closeModal(); });
    root.appendChild(overlay);
    document.body.classList.add('modal-open');
    modalState = { overlay: overlay, dialog: dialog, body: body, titleEl: titleEl, prevFocus: document.activeElement, onClose: opts.onClose || null };
    setTimeout(function () {
      if (!modalState || modalState.dialog !== dialog) return;
      try {
        var f = dialog.querySelector('[data-autofocus]') || dialog.querySelector('button, input, select, textarea, [tabindex]');
        if (f && f.focus) f.focus();
      } catch (_) {}
    }, 0);
    return {
      body: body,
      dialog: dialog,
      titleEl: titleEl,
      setTitle: function (t) { titleEl.textContent = String(t == null ? '' : t); },
      close: closeModal
    };
  }
  function getModalBody() { return modalState ? modalState.body : null; }
  function modalIsOpen() { return !!modalState; }

  // ---------- Uzman / Ham Veri çekmecesi ----------
  var expertPrevFocus = null;
  function isExpertOpen() { var d = $('expertDrawer'); return !!(d && d.classList.contains('open')); }
  function fireExpertRender() { expertRenderers.forEach(function (fn) { try { fn(); } catch (_) {} }); }
  function openExpert() {
    var drawer = $('expertDrawer'), backdrop = $('expertBackdrop'), btn = $('btnExpert');
    if (!drawer) return;
    expertPrevFocus = document.activeElement;
    drawer.classList.add('open'); drawer.setAttribute('aria-hidden', 'false');
    if (backdrop) backdrop.hidden = false;
    if (btn) btn.setAttribute('aria-expanded', 'true');
    fireExpertRender();
    setTimeout(function () { try { var f = $('expertSearchInput'); if (f) f.focus(); } catch (_) {} }, 30);
  }
  function closeExpert() {
    var drawer = $('expertDrawer'), backdrop = $('expertBackdrop'), btn = $('btnExpert');
    if (!drawer) return;
    drawer.classList.remove('open'); drawer.setAttribute('aria-hidden', 'true');
    if (backdrop) backdrop.hidden = true;
    if (btn) btn.setAttribute('aria-expanded', 'false');
    try { if (expertPrevFocus && expertPrevFocus.focus && document.contains(expertPrevFocus)) expertPrevFocus.focus(); } catch (_) {}
  }

  // Escape + modal odak tuzağı
  document.addEventListener('keydown', function (e) {
    if (e.key === 'Escape') {
      if (modalState) { e.preventDefault(); closeModal(); return; }
      if (isExpertOpen()) { e.preventDefault(); closeExpert(); return; }
    }
    if (e.key === 'Tab' && modalState) {
      var dialog = modalState.dialog;
      var nodes = dialog.querySelectorAll('button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])');
      var list = Array.prototype.slice.call(nodes).filter(function (n) { return n.offsetParent !== null || n === document.activeElement; });
      if (!list.length) { e.preventDefault(); try { dialog.focus(); } catch (_) {} return; }
      var first = list[0], last = list[list.length - 1];
      if (e.shiftKey && (document.activeElement === first || document.activeElement === dialog)) { e.preventDefault(); try { last.focus(); } catch (_) {} }
      else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); try { first.focus(); } catch (_) {} }
    }
  });
  (function () {
    var backdrop = $('expertBackdrop');
    if (backdrop) backdrop.addEventListener('click', closeExpert);
  })();

  window.Usta = {
    CFG: CFG, MODE_LABELS: MODE_LABELS, modeClass: modeClass, recordError: recordError,
    el: el, clear: clear, $: $, txt: txt, qs: qs,
    api: api, apiGet: apiGet, apiPost: apiPost, fetchReportBlob: fetchReportBlob,
    logApi: logApi, logRaw: logRaw, clearLogs: clearLogs, onLogChange: onLogChange, onExpertRender: onExpertRender,
    apiLog: apiLog, rawLog: rawLog,
    openExpert: openExpert, closeExpert: closeExpert, isExpertOpen: isExpertOpen,
    openModal: openModal, closeModal: closeModal, getModalBody: getModalBody, modalIsOpen: modalIsOpen,
    toast: toast,
    fmtInt: fmtInt, fmtNum: fmtNum, numOrNull: numOrNull, pretty: pretty, formatMaybeJson: formatMaybeJson,
    safeColor: safeColor, errText: errText, isAbort: isAbort, downloadFile: downloadFile
  };
})();
