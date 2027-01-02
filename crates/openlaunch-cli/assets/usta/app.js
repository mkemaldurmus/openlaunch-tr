/* OpenLaunch Usta — app.js: ekranlar, tarama, DTC, servis sihirbazı, canlı veri, marka, kodlama, araçlar. */
(function () {
  'use strict';

  var U = window.Usta;
  var CFG = U.CFG, el = U.el, clear = U.clear, $ = U.$, txt = U.txt, qs = U.qs;
  var fmtInt = U.fmtInt, fmtNum = U.fmtNum, numOrNull = U.numOrNull, safeColor = U.safeColor;
  var pretty = U.pretty, errText = U.errText, isAbort = U.isAbort, modeClass = modeClassOf();
  function modeClassOf() { return U.modeClass; }

  // ---------- Sabitler & yedekler ----------
  var MODE_LABELS = U.MODE_LABELS;
  var FALLBACK_SERVICE_CARDS = [
    { id: 'oil_reset', title_tr: 'Yağ / Servis Sıfırlama', subtitle_tr: 'Yağ ömrü ve servis aralığı sıfırlama', icon: '🛢️', routine_id: '', requires_security: false, note_tr: 'Bakım sonrası servis göstergesini sıfırlar.' },
    { id: 'dpf_regen', title_tr: 'DPF Rejenerasyon', subtitle_tr: 'Dizel partikül filtresi zorlamalı rejenerasyon', icon: '💨', routine_id: '', requires_security: true, note_tr: 'Motor kapalıyken başlatılmaz; güvenlik doğrulaması gerekebilir.' },
    { id: 'epb_service', title_tr: 'EPB Balata Modu', subtitle_tr: 'Elektronik el freni servis/bakım konumu', icon: '🅿️', routine_id: '', requires_security: true, note_tr: 'Balata değişimi öncesi kaliperleri servis konumuna alır.' },
    { id: 'battery_reg', title_tr: 'Akü Tanıtma / BMS', subtitle_tr: 'Yeni akü kaydı ve BMS eşleştirme', icon: '🔋', routine_id: '', requires_security: false, note_tr: 'Akü değişiminden sonra şarj yönetimini günceller.' },
    { id: 'injector_ima', title_tr: 'Enjektör Kodlama IMA/IQA', subtitle_tr: 'Enjektör düzeltme kodlarını ECU’ya yazma', icon: '⛽', routine_id: '', requires_security: true, note_tr: 'Enjektör değişiminden sonra kodların girilmesi gerekir.' },
    { id: 'throttle', title_tr: 'Boğaz Kelebeği', subtitle_tr: 'Boğaz kelebeği öğrenme / adaptasyon', icon: '🌀', routine_id: '', requires_security: false, note_tr: 'Rölanti ve gaz tepkisi için adaptasyon yapar.' },
    { id: 'sas_cal', title_tr: 'Direksiyon Açı SAS', subtitle_tr: 'Direksiyon açı sensörü kalibrasyonu', icon: '🎯', routine_id: '', requires_security: false, note_tr: 'Rot ayarı sonrası sıfır noktası kalibrasyonu.' },
    { id: 'abs_bleed', title_tr: 'ABS Hava Alma', subtitle_tr: 'ABS hidrolik ünitesi hava alma prosedürü', icon: '🛑', routine_id: '', requires_security: true, note_tr: 'Hidrolik devrede hava alma için pompa testi.' },
    { id: 'transmission', title_tr: 'Şanzıman / Debriyaj', subtitle_tr: 'Şanzıman yağ ömrü, kavrama ve adaptasyon', icon: '⚙️', routine_id: '', requires_security: true, note_tr: 'Şanzıman yağı değişimi ve kavrama adaptasyonu.' },
    { id: 'proxi', title_tr: 'Fiat/Alfa/Jeep PROXI', subtitle_tr: 'PROXI / variant yapılandırma ve kodlama', icon: '🧩', routine_id: '', requires_security: true, note_tr: 'Önce SHA-256 yedeği alın; MES A1-A6 kablo rengini kontrol edin.' }
  ];
  var GAUGE_DEFS = [
    { key: 'rpm', label: 'Motor Devri', unit: 'dev/dk', min: 0, max: 7000, color: '#22d3a6', digits: 0 },
    { key: 'speed', label: 'Hız', unit: 'km/sa', min: 0, max: 220, color: '#58b7ff', digits: 0 },
    { key: 'coolant', label: 'Soğutma Suyu', unit: '°C', min: -20, max: 130, color: '#ffb020', digits: 0 },
    { key: 'voltage', label: 'Akü Voltajı', unit: 'V', min: 10, max: 16, color: '#b388ff', digits: 1 },
    { key: 'throttle', label: 'Gaz Kelebeği', unit: '%', min: 0, max: 100, color: '#ff8fab', digits: 0 },
    { key: 'load', label: 'Motor Yükü', unit: '%', min: 0, max: 100, color: '#ff5d5d', digits: 0 }
  ];
  var CHANNELS = [
    { key: 'rpm', label: 'Motor Devri', unit: 'dev/dk', color: '#22d3a6', range: [0, 7000], digits: 0 },
    { key: 'speed', label: 'Hız', unit: 'km/sa', color: '#58b7ff', range: [0, 220], digits: 0 },
    { key: 'coolant', label: 'Soğutma Suyu', unit: '°C', color: '#ffb020', range: [-20, 130], digits: 0 },
    { key: 'voltage', label: 'Akü Voltajı', unit: 'V', color: '#b388ff', range: [10, 16], digits: 1 },
    { key: 'throttle', label: 'Gaz Kelebeği', unit: '%', color: '#ff8fab', range: [0, 100], digits: 0 },
    { key: 'load', label: 'Motor Yükü', unit: '%', color: '#ff5d5d', range: [0, 100], digits: 0 },
    { key: 'intake', label: 'Emme Sıcaklığı', unit: '°C', color: '#7ee787', range: [-40, 100], digits: 0, visible: false },
    { key: 'maf', label: 'MAF', unit: 'g/s', color: '#4dd0e1', range: null, digits: 1, visible: false }
  ];
  var LIVE_PIDS = '0C,05,0D,11,04,42,0F,0A,0B,10,2F';
  var PID_TO_KEY = { '0C': 'rpm', '05': 'coolant', '0D': 'speed', '11': 'throttle', '04': 'load', '42': 'voltage', '0F': 'intake', '0A': 'fuel_pressure', '0B': 'map', '10': 'maf', '2F': 'fuel_level' };
  var KEY_ALIASES = { rpm: 'rpm', coolant: 'coolant', coolant_c: 'coolant', speed: 'speed', throttle: 'throttle', load: 'load', voltage: 'voltage', voltage_v: 'voltage', intake: 'intake', intake_temp: 'intake', fuel_pressure: 'fuel_pressure', map: 'map', maf: 'maf', fuel_level: 'fuel_level' };
  var POPULAR_TR_ORDER = ['fiat', 'renault', 'volkswagen', 'ford', 'opel', 'hyundai', 'toyota', 'dacia', 'peugeot', 'citroen', 'honda', 'nissan', 'kia', 'bmw', 'mercedes-benz'];

  // ---------- Durum ----------
  var state = {
    booted: false, boot: null, version: '', mode: '', modeLabel: '',
    brands: [], presets: [], serviceCards: [], extraCards: [], mes: null,
    adapter: null, discovery: null, brand: '', preset: '',
    vehicle: { title_tr: '', vin: '', brand: '', model: '', year: '', fuel_tr: '' },
    telemetry: { voltage_v: null, rpm: null, coolant_c: null, koeo: null, status_tr: '' },
    scan: null, scanning: false, scanQueued: false, screen: 'scan',
    dtcs: null, dtcBackup: null, report: null,
    brandDetail: null, brandDetailId: '', brandFilter: '',
    support: null, supportLoading: false, supportError: '', supportQuery: '',
    supportCategory: 'all', supportSelected: '',
    proxi: null, proxiQuery: '', proxiBackup: null, proxiLoadedFor: '', proxiSeq: 0,
    live: { chart: null, gauges: {}, values: {}, readings: {}, legendVals: {}, recording: false, recBusy: false, recSamples: [], timer: null, active: false, inFlight: false, abort: null, seq: 0 },
    expertOpen: false
  };

  // ---------- Genel yardımcılar ----------
  function arr(v) { return Array.isArray(v) ? v : []; }
  function handleError(e) {
    if (isAbort(e)) return;
    var msg = errText(e);
    if (e && e.isApi) { U.toast(msg, 'err'); return; }
    U.toast('Beklenmeyen hata: ' + msg, 'err');
    U.recordError('app: ' + msg);
  }
  function run(fn) {
    return function (ev) {
      try { var r = fn(ev); if (r && typeof r.catch === 'function') r.catch(handleError); }
      catch (e) { handleError(e); }
    };
  }
  function bindClick(id, fn) { var n = $(id); if (n) n.addEventListener('click', run(fn)); }
  function bindEnter(id, fn) {
    var n = $(id); if (!n) return;
    n.addEventListener('keydown', function (ev) { if (ev.key === 'Enter') { ev.preventDefault(); run(fn)(); } });
  }
  function selectionBody(extra) {
    var body = Object.assign({}, extra || {});
    if (state.preset) body.preset = state.preset;
    else if (state.brand) body.brand = state.brand;
    return body;
  }
  function selectionKey() { return state.preset ? 'preset:' + state.preset : 'brand:' + state.brand; }
  function currentPreset() { return state.presets.find(function (p) { return p.id === state.preset; }) || null; }
  function brandName(id) { var b = state.brands.find(function (x) { return x.id === id; }); return b ? (b.name_tr || b.id) : (id || '—'); }
  function selectionText() {
    var p = currentPreset();
    if (p) return (p.title_tr || ((p.brand_display || '') + ' ' + (p.model || '')).trim()) + ' (Demo)';
    return state.brand ? brandName(state.brand) : 'Seçilmedi';
  }
  function presetVehicle(p) {
    return {
      title_tr: p.title_tr || ((p.brand_display || p.brand || '') + ' ' + (p.model || '')).trim(),
      vin: p.vin || '', brand: p.brand || '', model: p.model || '', year: p.year || '', fuel_tr: p.fuel_tr || ''
    };
  }
  function isFiatGroup() {
    var s = ((state.brand || '') + ' ' + (state.vehicle.brand || '') + ' ' + (state.vehicle.title_tr || '')).toLocaleLowerCase('tr');
    return /fiat|alfa|jeep|lancia|abarth/.test(s);
  }
  function mesCables() { return state.mes && Array.isArray(state.mes.cables) ? state.mes.cables : []; }
  function listText(v) {
    var a = arr(v);
    if (!a.length) return '—';
    return a.map(function (x) {
      if (x === null || x === undefined) return '';
      if (typeof x === 'string' || typeof x === 'number') return String(x);
      return String(x.path || x.name || x.device || x.id || pretty(x));
    }).filter(Boolean).join(', ');
  }

  // ---------- Üst durum çubuğu ----------
  function applySafetyMode(mode, label) {
    state.mode = mode || state.mode || CFG.mode || '';
    state.modeLabel = label || CFG.modeLabel || MODE_LABELS[state.mode] || 'Salt Okunur';
    var badge = $('safetyBadge');
    if (badge) {
      badge.className = 'mode-badge ' + modeClass(state.mode, state.modeLabel);
      badge.textContent = state.modeLabel;
      badge.title = 'Güvenlik Modu salt okunurdur ve yalnızca sunucu tarafından belirlenir (Simülasyon / Salt Okunur / Arıza Silme / Servis Yazma): ' + state.modeLabel;
    }
  }
  function discoveryCounts(d) {
    d = d || {};
    var c = { byId: arr(d.serial_by_id).length, usb: arr(d.tty_usb).length, acm: arr(d.tty_acm).length, can: arr(d.can).length, vcan: arr(d.vcan).length };
    c.total = typeof d.total === 'number' ? d.total : (c.byId + c.usb + c.acm + c.can + c.vcan);
    return c;
  }
  function discoverySummary(d) {
    var c = discoveryCounts(d);
    if (!c.total) return 'Algılanan port yok — Simülatör hazır';
    return 'BY-ID ' + c.byId + ' • ttyUSB ' + c.usb + ' • ttyACM ' + c.acm + ' • CAN ' + c.can + ' • vcan ' + c.vcan;
  }
  function renderAdapterDetail(d) {
    var host = $('adapterDetail'); if (!host) return;
    var disc = d || {};
    var ad = state.adapter || {};
    clear(host);
    host.appendChild(el('h4', { text: 'Linux Port Keşfi' }));
    var listRows = [
      ['Platform', disc.platform || '—'], ['serial_by_id', listText(disc.serial_by_id)], ['ttyUSB', listText(disc.tty_usb)],
      ['ttyACM', listText(disc.tty_acm)], ['CAN', listText(disc.can)], ['vcan', listText(disc.vcan)],
      ['Keşif notu', disc.note_tr || '—'], ['Adaptör', ad.detail_tr || '—']
    ];
    listRows.forEach(function (r) {
      host.appendChild(el('div', { class: 'detail-row' }, [el('span', { class: 'detail-key', text: r[0] }), el('span', { class: 'detail-val', text: r[1] })]));
    });
  }
  function updateAdapterHeader() {
    var ad = state.adapter || {};
    var disc = ad.discovery || state.discovery || {};
    var c = discoveryCounts(disc);
    var label = ad.label_tr || 'Adaptör';
    if (c.total === 0) {
      txt('sbAdapter', 'Algılanan port yok — Simülatör hazır');
      txt('sbAdapterSub', 'Adaptör: ' + label);
    } else {
      txt('sbAdapter', label + (ad.connected ? ' • Bağlı' : ''));
      txt('sbAdapterSub', discoverySummary(disc));
    }
    var vEl = $('sbAdapter');
    if (vEl) vEl.title = (ad.detail_tr || '') + (ad.detail_tr ? ' • ' : '') + discoverySummary(disc);
    renderAdapterDetail(disc);
  }
  function updateAdapterFromScan(conn) {
    if (!conn) return;
    var disc = (state.adapter && state.adapter.discovery) || state.discovery || {};
    var c = discoveryCounts(disc);
    if (conn.adapter_label_tr) txt('sbAdapter', conn.adapter_label_tr);
    var parts = [];
    if (conn.port) parts.push(String(conn.port));
    if (conn.protocol_tr) parts.push(String(conn.protocol_tr));
    parts.push(c.total ? discoverySummary(disc) : 'Algılanan port yok — Simülatör hazır');
    txt('sbAdapterSub', parts.join(' • '));
  }
  function renderTelemetryHeader() {
    var t = state.telemetry;
    var v = t.voltage_v;
    var vEl = $('sbVoltage');
    if (vEl) {
      vEl.textContent = (v === null || v === undefined) ? '--.- V' : fmtNum(v, 1) + ' V';
      vEl.classList.toggle('val-bad', v !== null && v !== undefined && v < 11.8);
      vEl.classList.toggle('val-warn', v !== null && v !== undefined && v >= 11.8 && v < 12.4);
      vEl.classList.toggle('val-good', v !== null && v !== undefined && v >= 12.4);
    }
    txt('sbVoltageSub', (v === null || v === undefined) ? 'Ölçüm bekleniyor' : (v < 11.8 ? 'Düşük — 11.8 V altı!' : (v < 12.4 ? 'Sınırda — şarj önerilir' : 'Akü voltajı yeterli')));
    var rpm = t.rpm, koeo = t.koeo, rpmTxt, koeoTxt;
    if (rpm === null || rpm === undefined) {
      rpmTxt = '0 dev/dk • KOEO';
      koeoTxt = t.status_tr || 'Kontak durumu okunuyor';
    } else if (rpm > 0) {
      rpmTxt = fmtInt(rpm) + ' dev/dk • Motor Çalışıyor';
      koeoTxt = t.status_tr || 'Motor çalışıyor';
    } else if (koeo === true) {
      rpmTxt = '0 dev/dk • KOEO';
      koeoTxt = t.status_tr || 'Kontak açık, motor kapalı';
    } else if (koeo === false) {
      rpmTxt = '0 dev/dk • Motor Kapalı';
      koeoTxt = t.status_tr || 'Kontak kapalı olabilir';
    } else {
      rpmTxt = '0 dev/dk • KOEO';
      koeoTxt = t.status_tr || 'Kontak durumu okunuyor';
    }
    txt('sbRpm', rpmTxt);
    txt('sbKoeo', koeoTxt);
  }
  function updateTelemetry(t) {
    if (!t) return;
    var v = numOrNull(t.voltage_v); if (v !== null) state.telemetry.voltage_v = v;
    var r = numOrNull(t.rpm); if (r !== null) state.telemetry.rpm = r;
    var c = numOrNull(t.coolant_c); if (c !== null) state.telemetry.coolant_c = c;
    if (t.koeo !== undefined && t.koeo !== null) state.telemetry.koeo = !!t.koeo;
    if (t.status_tr) state.telemetry.status_tr = String(t.status_tr);
    renderTelemetryHeader();
  }
  function currentVoltage() {
    var v = numOrNull(state.telemetry.voltage_v);
    return v === null ? 12.6 : v;
  }
  function updateVehicleHeader() {
    var v = state.vehicle || {};
    var title = v.title_tr || [brandName(state.brand), v.model].filter(Boolean).join(' ').trim() || 'Araç seçilmedi';
    if (state.preset) title = 'Demo • ' + title;
    txt('sbVehicle', title);
    var sub = v.vin ? ('VIN: ' + v.vin) : 'VIN okunmadı — Auto-VIN taramada okunur';
    if (v.vin && v.year) sub += ' • ' + v.year;
    if (v.vin && v.fuel_tr) sub += ' • ' + v.fuel_tr;
    txt('sbVin', sub);
    var vEl = $('sbVehicle'); if (vEl) vEl.title = title + ' — ' + sub;
    txt('scanSelection', selectionText());
  }
  function updateMesHeader() {
    var mes = state.mes || {};
    var warn = mes.warning_tr || mes.summary_tr || 'Fiat / Alfa / Jeep / Lancia için MES kablo rengini kontrol edin';
    txt('sbMesWarn', warn);
  }
  function cableCard(c, opts) {
    c = c || {}; opts = opts || {};
    var hex = safeColor(c.color_hex, '#8a94a6');
    var mods = c.modules_tr || (Array.isArray(c.modules) ? c.modules.join(', ') : c.modules);
    return el('div', { class: 'cable-card' }, [
      el('span', { class: 'cable-swatch', style: { background: hex }, 'aria-hidden': 'true' }),
      el('div', { class: 'cable-info' }, [
        el('div', { class: 'cable-line' }, [el('span', { class: 'cable-code', text: c.code || '—' }), el('span', { class: 'cable-color', text: c.color || '' })]),
        mods ? el('div', { class: 'small', text: String(mods) }) : null,
        (c.note_tr || c.note) ? el('div', { class: 'small muted', text: String(c.note_tr || c.note) }) : null
      ])
    ]);
  }
  function openMesModal() {
    var mes = state.mes || {};
    var cables = mesCables();
    var content = [];
    if (mes.summary_tr) content.push(el('p', { class: 'muted', text: mes.summary_tr }));
    if (mes.warning_tr) content.push(el('div', { class: 'banner banner-warn' }, [el('strong', { text: '⚠️ ' + mes.warning_tr })]));
    if (cables.length) content.push(el('div', { class: 'cable-grid' }, cables.map(function (c) { return cableCard(c); })));
    else content.push(el('div', { class: 'empty-state', text: 'MES kablo bilgisi sunucudan yüklenemedi.' }));
    content.push(el('p', { class: 'small muted', text: 'Kablo kodu ve rengi aracın MES hattına göre seçilmelidir. Yanlış kablo bağlantısı modüllere zarar verebilir; Servis & Bakım sihirbazında kablo rengini mutlaka seçin.' }));
    U.openModal({ title: '⚠️ ' + (mes.title_tr || 'MES A1-A6 Kablo Rengi Uyarısı'), wide: true, content: content });
  }

  // ---------- Demo araç şeridi & seçim ----------
  function renderDemoStrips() {
    ['demoStrip', 'scanDemoStrip'].forEach(function (id) {
      var host = $(id); if (!host) return;
      clear(host);
      if (!state.presets.length) {
        host.appendChild(el('span', { class: 'muted small', text: 'Demo araç listesi yüklenemedi.' }));
        return;
      }
      state.presets.forEach(function (p) {
        var label = p.title_tr || ((p.brand_display || p.brand || '') + ' ' + (p.model || '')).trim();
        host.appendChild(el('button', {
          type: 'button', class: 'demo-btn' + (p.id === state.preset ? ' active' : ''), dataset: { preset: p.id },
          'aria-pressed': p.id === state.preset ? 'true' : 'false', title: label + (p.subtitle_tr ? ' — ' + p.subtitle_tr : ''),
          onclick: run(function () { return selectPreset(p.id, true); })
        }, [el('span', { class: 'demo-ico', 'aria-hidden': 'true', text: '🚗' }), el('span', { text: label })]));
      });
    });
  }
  function syncDemoActive() {
    document.querySelectorAll('.demo-btn[data-preset]').forEach(function (b) {
      var on = b.dataset.preset === state.preset;
      b.classList.toggle('active', on);
      b.setAttribute('aria-pressed', on ? 'true' : 'false');
    });
  }
  function resetSelectionViews() {
    state.dtcs = null; state.dtcBackup = null;
    state.proxi = null; state.proxiBackup = null; state.proxiLoadedFor = '';
    state.proxiSeq++;
    var dtcRes = $('dtcResults'); if (dtcRes) clear(dtcRes);
    var dtcSt = $('dtcStatus'); if (dtcSt) { dtcSt.textContent = ''; dtcSt.className = 'inline-note'; }
    var pRes = $('proxiResults'); if (pRes) { clear(pRes); pRes.appendChild(el('div', { class: 'empty-state', text: 'Marka/demo araç değişti — PROXI satırlarını yenilemek için Ara’ya dokunun.' })); }
    var pApply = $('proxiApplyResult'); if (pApply) clear(pApply);
    renderProxiBackup(); updateProxiApplyButton();
    syncBrandSelection();
  }
  async function selectPreset(id, autoScan) {
    var p = state.presets.find(function (x) { return x.id === id; });
    if (!p) { U.toast('Demo araç bulunamadı.', 'err'); return; }
    state.preset = p.id;
    state.brand = p.brand || state.brand;
    state.vehicle = presetVehicle(p);
    resetSelectionViews();
    syncDemoActive(); updateVehicleHeader();
    if (autoScan) {
      showScreen('scan');
      if (state.scanning) state.scanQueued = true; else await runScan();
    }
  }

  // ---------- Bootstrap ----------
  function applyFallbackBootstrap() {
    state.serviceCards = FALLBACK_SERVICE_CARDS.slice();
    state.extraCards = [];
    state.mode = CFG.mode || '';
    state.modeLabel = CFG.modeLabel || MODE_LABELS[state.mode] || 'Salt Okunur';
    applySafetyMode(state.mode, state.modeLabel);
    state.version = CFG.version || '';
    txt('ustaVersion', state.version ? 'v' + state.version : '');
    renderServiceGrid();
    renderDemoStrips();
    renderBrandTiles();
    updateAdapterHeader();
    updateVehicleHeader();
    renderTelemetryHeader();
  }
  function applyBootstrap(data) {
    state.boot = data;
    state.version = data.version || CFG.version || '';
    txt('ustaVersion', state.version ? 'v' + state.version : '');
    state.brands = arr(data.brands);
    state.presets = arr(data.presets);
    state.serviceCards = arr(data.service_cards).length ? data.service_cards : FALLBACK_SERVICE_CARDS.slice();
    state.extraCards = arr(data.extra_service_cards);
    state.mes = data.mes || null;
    state.adapter = data.adapter || null;
    state.discovery = (data.adapter && data.adapter.discovery) || null;
    state.mode = data.mode || CFG.mode || '';
    state.modeLabel = data.mode_label_tr || CFG.modeLabel || MODE_LABELS[state.mode] || 'Salt Okunur';
    applySafetyMode(state.mode, state.modeLabel);
    var def = data.default_preset;
    var preset = state.presets.find(function (p) { return p.id === def; }) || state.presets[0] || null;
    if (preset) { state.preset = preset.id; state.brand = preset.brand || ''; state.vehicle = presetVehicle(preset); }
    else { state.preset = ''; state.brand = (state.brands[0] && state.brands[0].id) || ''; state.vehicle = { title_tr: '', vin: '', brand: state.brand, model: '', year: '', fuel_tr: '' }; }
    updateMesHeader();
    updateAdapterHeader();
    renderDemoStrips();
    renderServiceGrid();
    renderBrandTiles();
    populateDoctorBrands();
    updateVehicleHeader();
    renderTelemetryHeader();
    renderProxiBackup(); updateProxiApplyButton();
  }
  async function loadBootstrap() {
    var ctrl = typeof AbortController !== 'undefined' ? new AbortController() : null;
    var timer = ctrl ? setTimeout(function () { try { ctrl.abort(); } catch (_) {} }, 12000) : null;
    var data = null;
    try {
      data = await U.apiGet('/api/usta/bootstrap', ctrl ? { signal: ctrl.signal } : {});
    } catch (e) {
      if (timer) clearTimeout(timer);
      if (!isAbort(e) && e && e.isApi) { U.toast('Bootstrap alınamadı: ' + errText(e), 'err'); }
      else if (!isAbort(e)) handleError(e);
      applyFallbackBootstrap();
      return;
    }
    if (timer) clearTimeout(timer);
    if (!data || !data.ok) {
      U.toast((data && data.error) || 'Bootstrap yanıtı geçersiz.', 'err');
      applyFallbackBootstrap();
      return;
    }
    applyBootstrap(data);
  }

  // ---------- 1) Tara ekranı ----------
  var scanAnim = { timer: null, idx: 0 };
  function paintScanStep(idx, done, isError) {
    document.querySelectorAll('#scanSteps [data-scan-step]').forEach(function (node) {
      var i = Number(node.dataset.scanStep);
      node.classList.toggle('done', !!done || i < idx);
      node.classList.toggle('active', !done && !isError && i === idx);
      node.classList.toggle('error', !!isError && i === idx);
    });
  }
  function startScanSteps() {
    stopScanSteps();
    scanAnim.idx = 0;
    paintScanStep(0, false, false);
    scanAnim.timer = setInterval(function () {
      if (scanAnim.idx < 2) { scanAnim.idx++; paintScanStep(scanAnim.idx, false, false); }
    }, 550);
  }
  function stopScanSteps() { if (scanAnim.timer) { clearInterval(scanAnim.timer); scanAnim.timer = null; } }
  function setScanBusy(busy) {
    var btn = $('btnAutoScan');
    if (btn) { btn.disabled = !!busy; btn.textContent = busy ? '⏳ Taranıyor... Lütfen bekleyin' : '⚡ Akıllı Otomatik Bağlan & Tam Sistem Tara'; }
    txt('scanHint', busy ? 'Port algılanıyor, VIN okunuyor ve ECU’lar taranıyor...' : 'Örnek/Simülatör ile dene: araç bağlı değilse Simülatör Demo Aracı ile deneyin.');
  }
  function overallTr(overall, faults) {
    var s = String(overall || '').toLocaleLowerCase('tr');
    if (/^(ok|saglikli|sağlıklı|healthy|good)$/.test(s)) return 'Sağlıklı';
    if (/^(fault|faults|ariza|arıza|critical|kritik)$/.test(s)) return 'Arıza Var';
    if (/^(warn|warning|dikkat|attention|partial)$/.test(s)) return 'Dikkat';
    if (s) return String(overall);
    return Number(faults) > 0 ? 'Arıza Var' : 'Sağlıklı';
  }
  function summarySeverity(overall, faults) {
    var s = String(overall || '').toLocaleLowerCase('tr');
    if (s) {
      if (/ok|saglik|sağlık|healthy|good/.test(s)) return 'ok';
      if (/fault|ariza|arıza|critical|kritik/.test(s)) return 'fault';
      return 'warn';
    }
    return Number(faults) > 0 ? 'fault' : 'ok';
  }
  function cardSeverity(card) {
    var s = String((card && card.severity) || '').toLowerCase();
    if (s === 'fault' || s === 'error' || s === 'critical') return 'fault';
    if (s === 'offline' || s === 'off' || s === 'yok') return 'offline';
    if (s === 'ok' || s === 'healthy' || s === 'good') return 'ok';
    if (card && card.online === false) return 'offline';
    return Number(card && card.fault_count) > 0 ? 'fault' : 'ok';
  }
  function statCard(label, value, sub, cls, mono) {
    return el('div', { class: 'stat-card' }, [
      el('div', { class: 'stat-label', text: label }),
      el('div', { class: 'stat-value' + (mono ? ' mono' : '') + (cls ? ' ' + cls : ''), text: value }),
      sub ? el('div', { class: 'stat-sub', text: sub }) : null
    ]);
  }
  function freezeFrameTable(ff) {
    if (!Array.isArray(ff) || !ff.length) return null;
    return el('div', { class: 'table-scroll' }, el('table', { class: 'ff-table' }, [
      el('thead', null, el('tr', null, [el('th', { text: 'Parametre' }), el('th', { text: 'Değer' })])),
      el('tbody', null, ff.map(function (f) {
        f = f || {};
        var val = (f.text !== undefined && f.text !== null && f.text !== '') ? String(f.text) : (f.value !== undefined && f.value !== null ? String(f.value) : '—');
        return el('tr', null, [
          el('td', { text: f.name || '—' }),
          el('td', null, [el('span', { class: 'ff-val', text: val }), f.unit ? el('span', { class: 'ff-unit', text: String(f.unit) }) : null])
        ]);
      }))
    ]));
  }
  function moduleCard(card, scan) {
    var sev = cardSeverity(card);
    var fc = Number(card.fault_count) || 0;
    var dtcs = arr(card.dtcs);
    var preview = '';
    if (dtcs.length) preview = (dtcs[0].code || '') + (dtcs[0].description_tr ? ' — ' + dtcs[0].description_tr : '');
    else if (card.note_tr) preview = card.note_tr;
    else preview = sev === 'offline' ? 'Modül yanıt vermedi' : 'Arıza kaydı yok';
    return el('button', {
      type: 'button', class: 'module-card mod-' + sev, 'aria-label': (card.title_tr || 'Modül') + ' arıza detayını aç',
      onclick: run(function () { openModuleModal(card, scan); })
    }, [
      el('span', { class: 'module-top' }, [
        el('span', { class: 'module-icon', 'aria-hidden': 'true', text: card.icon || '🔧' }),
        el('span', { class: 'module-title', text: card.title_tr || 'Modül' }),
        el('span', { class: 'module-count ' + (sev === 'fault' ? 'fault' : (sev === 'ok' ? 'ok' : '')), text: sev === 'offline' ? '—' : (fc > 0 ? String(fc) : '✓') })
      ]),
      el('span', { class: 'module-ecu', text: card.ecu_name || '—' }),
      el('span', { class: 'module-status' }, [el('span', { class: 'dot-sev', 'aria-hidden': 'true' }), el('span', { text: card.status_tr || (sev === 'offline' ? 'Çevrimdışı' : (fc > 0 ? fc + ' arıza' : 'Sağlıklı')) })]),
      el('span', { class: 'module-preview', text: preview })
    ]);
  }
  function dtcDetail(d, opts) {
    opts = opts || {};
    var desc = d.description_tr || d.title_tr || 'Açıklama yok';
    var children = [
      el('div', { class: 'dtc-card-head' }, [
        el('span', { class: 'dtc-code', text: d.code || '—' }),
        el('span', { class: 'dtc-desc', text: desc }),
        d.status ? el('span', { class: 'tag tag-amber', text: String(d.status) }) : null
      ])
    ];
    var meta = [];
    if (opts.showVehicle && d.failure_type_tr) meta.push('Arıza tipi: ' + d.failure_type_tr);
    if (opts.showVehicle && d.title_tr && d.title_tr !== desc) meta.push(d.title_tr);
    if (meta.length) children.push(el('div', { class: 'dtc-meta' }, meta.map(function (m) { return el('span', { class: 'tag', text: m }); })));
    var table = freezeFrameTable(d.freeze_frame);
    if (table) children.push(table);
    var techPairs = [];
    if (d.description_en) techPairs.push(['Açıklama (EN)', d.description_en]);
    if (d.dtc_source) techPairs.push(['DTC kaynağı', d.dtc_source]);
    if (d.snapshot_raw !== undefined && d.snapshot_raw !== null && d.snapshot_raw !== '') techPairs.push(['Snapshot (ham)', typeof d.snapshot_raw === 'string' ? d.snapshot_raw : pretty(d.snapshot_raw)]);
    if (Array.isArray(d.freeze_frame) && d.freeze_frame.length) {
      techPairs.push(['Freeze-frame (ham)', d.freeze_frame.map(function (f) { return (f.name || '?') + ': ' + (f.text !== undefined ? f.text : f.value) + (f.unit ? ' ' + f.unit : '') + (f.raw !== undefined ? ' [raw=' + f.raw + ']' : '') + (f.value !== undefined ? ' (value=' + f.value + ')' : ''); }).join('\n')]);
    }
    if (techPairs.length) {
      children.push(el('details', { class: 'tech' }, [
        el('summary', { text: 'Teknik detay' }),
        el('div', { class: 'tech-body' }, el('div', { class: 'kv-list' }, techPairs.map(function (p) {
          return el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: p[0] }), el('span', { class: 'kv-val', text: String(p[1]) })]);
        })))
      ]));
    }
    return el('div', { class: 'dtc-card' }, children);
  }
  function openModuleModal(card, scan) {
    var sev = cardSeverity(card);
    var dtcs = arr(card.dtcs);
    var content = [];
    content.push(el('div', { class: 'row wrap' }, [
      el('span', { class: 'tag ' + (sev === 'fault' ? 'tag-red' : (sev === 'ok' ? 'tag-teal' : '')) , text: card.status_tr || (sev === 'offline' ? 'Çevrimdışı' : (sev === 'fault' ? 'Arıza var' : 'Sağlıklı')) }),
      el('span', { class: 'tag', text: 'ECU: ' + (card.ecu_name || '—') }),
      el('span', { class: 'tag', text: 'Arıza: ' + (Number(card.fault_count) || 0) }),
      el('span', { class: 'tag', text: 'vehicle_verified:false' })
    ]));
    if (card.note_tr) content.push(el('p', { class: 'muted', text: card.note_tr }));
    if (dtcs.length) content.push(el('div', { class: 'stack-sm' }, dtcs.map(function (d) { return dtcDetail(d, { showVehicle: false }); })));
    else content.push(el('div', { class: 'empty-state', text: sev === 'offline' ? 'Bu modüle ulaşılamadı; arıza kaydı okunamadı.' : 'Bu modülde arıza kodu yok.' }));
    if (scan && scan.security_warning && scan.security_warning.text_tr) {
      content.push(el('div', { class: 'banner banner-warn' }, [el('strong', { text: scan.security_warning.title_tr || 'Güvenlik uyarısı' }), el('span', { text: scan.security_warning.text_tr })]));
    }
    U.openModal({ title: (card.icon ? card.icon + ' ' : '') + (card.title_tr || 'Modül') + ' — ' + (card.ecu_name || ''), wide: true, content: content });
  }
  function renderScanError(msg) {
    var host = $('scanResults'); if (!host) return;
    clear(host);
    host.appendChild(el('div', { class: 'banner banner-danger' }, [el('strong', { text: 'Tarama tamamlanamadı: ' }), el('span', { text: msg })]));
  }
  function renderScanResults(data) {
    var host = $('scanResults'); if (!host) return;
    clear(host);
    var sum = data.summary || {};
    var faults = Number(sum.fault_count) || 0;
    var sev = summarySeverity(sum.overall, faults);
    var veh = data.vehicle || {};
    var tel = data.telemetry || {};
    var cards = arr(data.cards);
    var others = arr(data.other_modules);

    // Özet bandı
    host.appendChild(el('div', { class: 'summary-banner sev-' + sev }, [
      el('div', { class: 'summary-icon', 'aria-hidden': 'true', text: sev === 'ok' ? '✅' : (sev === 'fault' ? '🚨' : '⚠️') }),
      el('div', { class: 'summary-main' }, [
        el('div', { class: 'summary-title', text: overallTr(sum.overall, faults) }),
        el('div', { class: 'summary-sub', text: [sum.status_tr || '', data.demo ? 'Demo / Simülasyon' : ''].filter(Boolean).join(' • ') || 'Tarama tamamlandı' })
      ]),
      el('div', { class: 'summary-stats' }, [
        el('span', { class: 'stat-pill', text: (sum.modules_online !== undefined ? sum.modules_online : '—') + ' / ' + (sum.modules_total !== undefined ? sum.modules_total : '—') + ' modül çevrimiçi' }),
        el('span', { class: 'stat-pill', text: faults + ' arıza' }),
        el('span', { class: 'stat-pill', text: (sum.healthy_count !== undefined ? sum.healthy_count : '—') + ' sağlıklı' }),
        data.scan_ms !== undefined ? el('span', { class: 'stat-pill', text: 'Süre: ' + fmtInt(data.scan_ms) + ' ms' }) : null
      ])
    ]));

    // Aday veri / demo notu
    var note = data.candidate_note_tr || 'Tüm sonuçlar aday veridir — vehicle_verified:false. Gerçek araç doğrulaması gerektirir.';
    host.appendChild(el('div', { class: 'banner banner-info' }, [
      el('strong', { text: data.demo ? '🚗 Simülatör Demo Aracı:' : 'ℹ️ Aday Veri:' }),
      el('span', { text: note }),
      el('span', { class: 'tag tag-blue', text: 'vehicle_verified:false' })
    ]));

    // Telemetri kartları
    var telKoeo = tel.koeo === true ? 'KOEO — Kontak açık, motor kapalı' : (tel.koeo === false ? 'Kontak kapalı' : (tel.status_tr || 'KOEO bilgisi yok'));
    if (tel.rpm !== undefined && tel.rpm !== null && Number(tel.rpm) > 0) telKoeo = 'Motor Çalışıyor';
    var volt = numOrNull(tel.voltage_v);
    host.appendChild(el('div', { class: 'stat-grid' }, [
      statCard('VIN', veh.vin || '—', 'Auto-VIN', '', true),
      statCard('Araç', veh.title_tr || [veh.brand, veh.model].filter(Boolean).join(' ') || '—', [veh.year, veh.fuel_tr].filter(Boolean).join(' • ') || (data.demo ? 'Demo araç' : '')),
      statCard('Akü Voltajı', volt === null ? '—' : fmtNum(volt, 1) + ' V', volt !== null && volt < 11.8 ? 'Düşük — 11.8 V altı!' : 'KOEO voltaj ölçümü', volt !== null && volt < 11.8 ? 'val-bad' : ''),
      statCard('Motor Devri / KOEO', (tel.rpm !== undefined && tel.rpm !== null ? fmtInt(tel.rpm) + ' dev/dk' : '0 dev/dk'), telKoeo)
    ]));

    // Güvenlik uyarısı
    var sw = data.security_warning;
    if (sw && (sw.title_tr || sw.text_tr)) {
      host.appendChild(el('div', { class: 'banner banner-warn' }, [el('strong', { text: '🔐 ' + (sw.title_tr || 'Güvenlik uyarısı') }), el('span', { text: sw.text_tr || '' })]));
    }

    // Modül kartları
    var modTitle = el('h2', { class: 'section-title', text: 'Sistem Modülleri' });
    host.appendChild(modTitle);
    if (cards.length) {
      host.appendChild(el('div', { class: 'module-grid' }, cards.map(function (card) { return moduleCard(card, data); })));
    } else {
      host.appendChild(el('div', { class: 'empty-state', text: 'Modül kartı döndürülmedi. Farklı bir marka/demo araç deneyin.' }));
    }
    if (others.length) {
      var chips = others.map(function (m) {
        if (m === null || m === undefined) return null;
        var label = typeof m === 'string' ? m : (m.title_tr || m.name_tr || m.name || m.ecu_name || 'Modül');
        var st = (m && (m.status_tr || (m.online === false ? 'Çevrimdışı' : null))) || null;
        var fc = m && Number(m.fault_count) > 0 ? ' • ' + m.fault_count + ' arıza' : '';
        return el('span', { class: 'tag' + (m && Number(m.fault_count) > 0 ? ' tag-red' : ''), text: String(label) + (st ? ' — ' + st : '') + fc });
      }).filter(Boolean);
      host.appendChild(el('div', { class: 'other-card' }, [el('h3', { text: 'Diğer Modüller (' + others.length + ')' }), el('div', { class: 'tag-row' }, chips)]));
    }
  }
  async function runScan() {
    if (!state.booted) { U.toast('Uygulama henüz hazır değil, lütfen bekleyin.', 'warn'); return; }
    if (state.scanning) { state.scanQueued = true; return; }
    if (!state.brand && !state.preset) { U.toast('Önce bir marka veya demo araç seçin.', 'warn'); return; }
    state.scanning = true;
    setScanBusy(true);
    startScanSteps();
    try {
      var data = await U.apiPost('/api/usta/scan', selectionBody());
      if (!data || !data.ok) {
        stopScanSteps(); paintScanStep(scanAnim.idx, false, true);
        renderScanError((data && data.error) || 'Tarama başarısız oldu.');
        U.toast((data && data.error) || 'Tarama başarısız oldu.', 'err');
      } else {
        state.scan = data;
        var veh = data.vehicle || {};
        state.vehicle = {
          title_tr: veh.title_tr || [veh.brand, veh.model].filter(Boolean).join(' ') || state.vehicle.title_tr,
          vin: veh.vin || state.vehicle.vin || '', brand: veh.brand || state.vehicle.brand || '',
          model: veh.model || state.vehicle.model || '', year: veh.year || state.vehicle.year || '', fuel_tr: veh.fuel_tr || state.vehicle.fuel_tr || ''
        };
        if (data.brand && data.brand.id && !state.preset) state.brand = data.brand.id;
        updateVehicleHeader();
        updateTelemetry(data.telemetry);
        updateAdapterFromScan(data.connection);
        U.logRaw('scan', { mode: data.mode, demo: data.demo, preset: data.preset, brand: data.brand, vehicle: data.vehicle, connection: data.connection, telemetry: data.telemetry, summary: data.summary, scan_ms: data.scan_ms });
        stopScanSteps(); paintScanStep(4, true, false);
        renderScanResults(data);
        var sum = data.summary || {};
        U.toast('Tarama tamamlandı: ' + overallTr(sum.overall, sum.fault_count) + (sum.fault_count !== undefined ? ' • ' + sum.fault_count + ' arıza' : ''), summarySeverity(sum.overall, sum.fault_count) === 'ok' ? 'ok' : 'warn');
      }
    } catch (e) {
      stopScanSteps(); paintScanStep(scanAnim.idx, false, true);
      if (isAbort(e)) { /* iptal */ }
      else { renderScanError(errText(e)); handleError(e); }
    } finally {
      stopScanSteps();
      state.scanning = false;
      setScanBusy(false);
      if (state.scanQueued) { state.scanQueued = false; setTimeout(function () { void runScan(); }, 40); }
    }
  }

  // ---------- Müşteri raporu ----------
  async function createReport() {
    var btn = $('btnReport'); if (btn) btn.disabled = true;
    var host = $('reportResult');
    if (host) { clear(host); host.appendChild(el('div', { class: 'muted small', text: 'Müşteri raporu hazırlanıyor…' })); }
    try {
      var data = await U.apiPost('/api/usta/report', selectionBody());
      if (!data || !data.ok) {
        if (host) { clear(host); host.appendChild(el('div', { class: 'report-result err', text: (data && data.error) || 'Rapor oluşturulamadı.' })); }
        U.toast((data && data.error) || 'Rapor oluşturulamadı.', 'err');
        return;
      }
      state.report = data;
      U.logRaw('report', { report_file: data.report_file, report_path: data.report_path, report_size_bytes: data.report_size_bytes, title_tr: data.title_tr });
      if (host) {
        clear(host);
        var kb = Number(data.report_size_bytes);
        var sizeTxt = isFinite(kb) && kb > 0 ? (kb >= 1024 ? fmtNum(kb / 1024, 1) + ' KB' : kb + ' bayt') : '—';
        var openBtn = el('button', { type: 'button', class: 'btn btn-primary', text: '📂 Raporu Aç', onclick: run(function () { return openReport(data.report_file); }) });
        host.appendChild(el('div', { class: 'report-result ok' }, [
          el('div', { class: 'result-title', text: '✅ ' + (data.title_tr || 'Müşteri Raporu hazır') }),
          el('div', { text: data.message_tr || 'Rapor reports/ klasörüne kaydedildi.' }),
          el('div', { class: 'kv-list' }, [
            el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Dosya' }), el('span', { class: 'kv-val' }, el('code', { text: data.report_file || '—' }))]),
            el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Kayıt yolu' }), el('span', { class: 'kv-val' }, el('code', { text: data.report_path || '—' }))]),
            el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Boyut' }), el('span', { class: 'kv-val', text: sizeTxt })])
          ]),
          el('div', { class: 'row wrap' }, [openBtn, el('span', { class: 'tag tag-teal', text: 'reports/ klasörüne kaydedildi' }), el('span', { class: 'tag', text: 'vehicle_verified:false' })]),
          el('div', { id: 'reportOpenStatus', class: 'small muted', 'aria-live': 'polite' })
        ]));
      }
      U.toast('Müşteri raporu kaydedildi: ' + (data.report_file || ''), 'ok');
    } catch (e) {
      if (host) { clear(host); host.appendChild(el('div', { class: 'report-result err', text: 'Rapor oluşturulamadı: ' + errText(e) })); }
      if (!e || !e.isApi) throw e;
      U.toast(errText(e), 'err');
    } finally { if (btn) btn.disabled = false; }
  }
  async function openReport(name) {
    var status = $('reportOpenStatus');
    if (status) status.textContent = 'Rapor açılıyor…';
    try {
      var blobUrl = await U.fetchReportBlob(name);
      U.logRaw('report-open', { file: name, blob_url: blobUrl });
      var win = null;
      try { win = window.open(blobUrl, '_blank'); } catch (_) { win = null; }
      if (!win) {
        if (status) {
          clear(status);
          status.appendChild(el('span', { text: 'Tarayıcı yeni sekmeyi engelledi: ' }));
          status.appendChild(el('a', { href: blobUrl, target: '_blank', rel: 'noopener', text: 'Raporu yeni sekmede aç' }));
        }
        U.toast('Rapor hazır — bağlantıya dokunarak açın.', 'info');
      } else if (status) status.textContent = 'Rapor yeni sekmede açıldı.';
      setTimeout(function () { try { URL.revokeObjectURL(blobUrl); } catch (_) {} }, 120000);
    } catch (e) {
      if (status) status.textContent = 'Rapor açılamadı: ' + errText(e);
      if (!e || !e.isApi) throw e;
      U.toast(errText(e), 'err');
    }
  }

  // ---------- 2) Arıza kodları ----------
  function setDtcStatus(msg, kind) {
    var n = $('dtcStatus');
    if (!n) return;
    n.textContent = msg || '';
    n.className = 'inline-note' + (kind === 'err' ? ' is-error' : (kind === 'ok' ? ' is-ok' : ''));
  }
  async function loadDtcs() {
    var btn = $('btnReadDtcs'); if (btn) btn.disabled = true;
    setDtcStatus('Arıza kodları okunuyor…', '');
    try {
      var data = await U.apiGet('/api/usta/dtcs?' + qs(selectionBody()));
      if (!data || !data.ok) {
        setDtcStatus((data && data.error) || 'Arıza kodları okunamadı.', 'err');
        U.toast((data && data.error) || 'Arıza kodları okunamadı.', 'err');
        return false;
      }
      state.dtcs = data;
      renderDtcs(data);
      var total = Number(data.total_faults) || 0;
      setDtcStatus('Son okuma: ' + new Date().toLocaleTimeString('tr-TR') + ' • ' + total + ' arıza • ' + arr(data.modules).length + ' modül tarandı.', 'ok');
      return true;
    } catch (e) {
      setDtcStatus('Arıza kodları okunamadı: ' + errText(e), 'err');
      if (!e || !e.isApi) throw e;
      U.toast(errText(e), 'err');
      return false;
    } finally { if (btn) btn.disabled = false; }
  }
  function renderDtcs(data) {
    var host = $('dtcResults'); if (!host) return;
    clear(host);
    var brand = data.brand || {};
    var veh = data.vehicle || {};
    var clearInfo = data.clear || {};
    var obd = data.obd_extra || {};
    var total = Number(data.total_faults) || 0;
    var allowed = clearInfo.allowed !== false;
    host.appendChild(el('div', { class: 'card dtc-summary' }, [
      el('div', { style: { flex: '1 1 280px', minWidth: '0' } }, [
        el('span', { class: 'eyebrow', text: 'OKUNAN ARAÇ' }),
        el('h2', { text: veh.title_tr || brand.name_tr || brandName(state.brand) }),
        el('div', { class: 'muted small', text: 'VIN: ' + (veh.vin || '—') + (data.preset ? ' • Demo: ' + data.preset : '') + ' • Mod: ' + state.modeLabel })
      ]),
      el('div', { class: 'row wrap' }, [
        el('span', { class: 'tag ' + (total > 0 ? 'tag-red' : 'tag-teal'), text: total + ' arıza' }),
        el('span', { class: 'tag', text: 'OBD bekleyen: ' + (obd.pending_dtcs !== undefined ? obd.pending_dtcs : '—') }),
        el('span', { class: 'tag', text: 'OBD kalıcı: ' + (obd.permanent_dtcs !== undefined ? obd.permanent_dtcs : '—') }),
        el('span', { class: 'tag ' + (allowed ? 'tag-teal' : 'tag-amber'), text: clearInfo.label_tr || (allowed ? 'Silme açık' : 'Silme kapalı') })
      ])
    ]));
    var modules = arr(data.modules);
    if (!modules.length) {
      host.appendChild(el('div', { class: 'empty-state', text: 'Modül kaydı döndürülmedi.' }));
      return;
    }
    modules.forEach(function (mod) {
      mod = mod || {};
      var dtcs = arr(mod.dtcs);
      var box = el('div', { class: 'dtc-module' });
      box.appendChild(el('div', { class: 'dtc-module-head' }, [
        el('h3', { text: mod.name_tr || mod.name || 'Modül' }),
        el('span', { class: 'tag ' + (mod.online === false ? '' : 'tag-teal'), text: mod.online === false ? 'Çevrimdışı' : 'Çevrimiçi' }),
        el('span', { class: 'tag ' + (Number(mod.fault_count) > 0 ? 'tag-red' : ''), text: (Number(mod.fault_count) || 0) + ' arıza' }),
        mod.name ? el('span', { class: 'code-inline', text: mod.name }) : null
      ]));
      if (!dtcs.length) box.appendChild(el('div', { class: 'small muted', text: mod.online === false ? 'Modüle ulaşılamadı.' : 'Arıza kaydı yok.' }));
      else dtcs.forEach(function (d) { box.appendChild(dtcDetail(d, { showVehicle: true })); });
      host.appendChild(box);
    });
    host.appendChild(el('p', { class: 'small muted', text: 'Tüm DTC açıklamaları ve freeze-frame değerleri aday veridir — vehicle_verified:false. Silme işlemi öncesi SHA-256 yedeği zorunludur.' }));
  }
  function renderDtcClearOutcome(host, data, httpErr) {
    clear(host);
    if (httpErr) {
      host.appendChild(el('div', { class: 'result-box err' }, [
        el('div', { class: 'result-title', text: '⛔ Silme doğrulanamadı' }),
        el('div', { text: errText(httpErr) }),
        el('div', { class: 'small', text: 'HTTP ' + ((httpErr && httpErr.status) || '—') + ' • Yedek dosyanız korunuyor. Sorunu giderip tekrar deneyebilirsiniz.' })
      ]));
      return;
    }
    if (data && data.ok) {
      host.appendChild(el('div', { class: 'result-box ok' }, [
        el('div', { class: 'result-title', text: '✅ Arıza kodları silindi' }),
        el('div', { text: data.message_tr || 'Silme işlemi tamamlandı.' }),
        el('div', { class: 'kv-list' }, [
          el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Durum' }), el('span', { class: 'kv-val', text: 'cleared: true • ' + state.modeLabel })]),
          el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Yedek dosya' }), el('span', { class: 'kv-val' }, el('code', { text: data.backup_file || '—' }))]),
          el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'SHA-256' }), el('span', { class: 'kv-val' }, el('code', { text: data.backup_sha256 || '—' }))])
        ]),
        data.result ? el('details', { class: 'tech' }, [el('summary', { text: 'Teknik detay' }), el('div', { class: 'tech-body' }, el('pre', { class: 'code-block', text: pretty(data.result) }))]) : null,
        el('div', { class: 'row wrap' }, [
          el('button', { type: 'button', class: 'btn btn-small btn-primary', text: '🔄 Arızaları Yenile', onclick: run(function () { U.closeModal(); return loadDtcs(); }) }),
          el('button', { type: 'button', class: 'btn btn-small', text: 'Kapat', onclick: function () { U.closeModal(); } })
        ])
      ]));
    } else {
      var blocked = !!(data && data.blocked);
      host.appendChild(el('div', { class: 'result-box ' + (blocked ? 'warn' : 'err') }, [
        el('div', { class: 'result-title', text: blocked ? '🔒 Güvenlik modu silmeyi engelledi' : '⛔ Silme tamamlanamadı' }),
        el('div', { text: (data && (data.error || data.message_tr)) || 'Bilinmeyen sunucu hatası.' }),
        blocked ? el('div', { class: 'small', text: 'Salt Okunur / güvenlik modunda arıza silme kapalıdır. Sunucu modu: ' + state.modeLabel + '. Yedek dosyanız silinmedi.' }) : null
      ]));
    }
  }
  function openDtcBackupModal(backup) {
    var entries = arr(backup.entries);
    var content = [];
    var clearInfo = (state.dtcs && state.dtcs.clear) || {};
    content.push(el('div', { class: 'banner banner-info' }, [el('strong', { text: '🧾 Yedek alındı:' }), el('span', { text: backup.message_tr || 'Silme öncesi SHA-256 yedeği oluşturuldu.' })]));
    var box = el('div', { class: 'backup-box' }, [
      el('div', { class: 'kv-list' }, [
        el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Yedek dosya' }), el('span', { class: 'kv-val' }, el('code', { text: backup.backup_path || backup.backup_file || '—' }))]),
        el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Araç' }), el('span', { class: 'kv-val', text: (backup.brand || brandName(state.brand)) + (backup.vin ? ' • VIN: ' + backup.vin : '') })]),
        el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Kayıt sayısı' }), el('span', { class: 'kv-val', text: String(backup.count !== undefined ? backup.count : entries.length) })])
      ]),
      el('div', null, [el('div', { class: 'label', text: 'SHA-256 Özeti' }), el('code', { class: 'hash', text: backup.backup_sha256 || '—' })])
    ]);
    if (entries.length) {
      var shown = entries.slice(0, 14).map(function (en) {
        return el('span', { class: 'tag', text: (en && en.code ? en.code : String(en || '—')) + (en && en.status ? ' (' + en.status + ')' : '') });
      });
      if (entries.length > 14) shown.push(el('span', { class: 'tag', text: '+' + (entries.length - 14) + ' kayıt daha' }));
      box.appendChild(el('div', { class: 'tag-row' }, shown));
    }
    content.push(box);
    content.push(el('div', { class: 'banner banner-danger' }, [
      el('strong', { text: '⚠️ Dikkat:' }),
      el('span', { text: 'Bu işlem seçili araçtaki arıza kodlarını silecek. Yedek dosyası ve SHA-256 özeti yukarıdadır; onaylamadan devam edilmez.' })
    ]));
    if (clearInfo.allowed === false) {
      content.push(el('div', { class: 'banner banner-warn' }, [el('strong', { text: 'Güvenlik modu notu:' }), el('span', { text: (clearInfo.label_tr || 'Silme izni kapalı') + ' — Salt Okunur modda sunucu silme isteğini engelleyecek ve gerekçesini döndürecektir.' })]));
    } else if (clearInfo.label_tr) {
      content.push(el('p', { class: 'small muted', text: 'Sunucu silme durumu: ' + clearInfo.label_tr + (clearInfo.requires_backup ? ' • Yedek zorunlu' : '') }));
    }
    var confirmBtn = el('button', { type: 'button', class: 'btn btn-danger', text: 'Onayla ve Arızaları Sil', disabled: true });
    var check = el('input', { type: 'checkbox', id: 'dtcConfirmCheck' });
    check.addEventListener('change', function () { confirmBtn.disabled = !check.checked; });
    var checkLabel = el('label', { class: 'check-card', for: 'dtcConfirmCheck' }, [check, el('span', { text: 'SHA-256 yedeğini onaylıyorum — yedek dosyası ve özeti doğru.' })]);
    var resultHost = el('div', { class: 'stack-sm', 'aria-live': 'polite' });
    var actions = el('div', { class: 'wizard-nav' }, [
      el('button', { type: 'button', class: 'btn btn-ghost', text: 'Vazgeç', onclick: function () { U.closeModal(); } }),
      confirmBtn
    ]);
    content.push(checkLabel);
    confirmBtn.addEventListener('click', run(async function () {
      if (!check.checked) return;
      confirmBtn.disabled = true; confirmBtn.textContent = '⏳ Siliniyor...';
      try {
        var data = await U.apiPost('/api/usta/dtc/clear', selectionBody({ backup_file: backup.backup_file, backup_sha256: backup.backup_sha256, confirm: true }));
        U.logRaw('dtc-clear', data && data.ok ? (data.result || { ok: true, backup_file: data.backup_file, backup_sha256: data.backup_sha256, message_tr: data.message_tr }) : { ok: false, blocked: !!data.blocked, error: data.error });
        renderDtcClearOutcome(resultHost, data, null);
        if (data && data.ok) U.toast('Arıza kodları silindi.', 'ok'); else U.toast((data && data.error) || 'Silme engellendi.', 'warn');
      } catch (e) {
        if (isAbort(e)) return;
        if (e && e.isApi) { renderDtcClearOutcome(resultHost, null, e); U.toast(errText(e), 'err'); }
        else { renderDtcClearOutcome(resultHost, null, e); handleError(e); }
      } finally {
        confirmBtn.textContent = 'Onayla ve Arızaları Sil';
        confirmBtn.disabled = !check.checked;
      }
    }));
    content.push(actions);
    content.push(resultHost);
    U.openModal({ title: '🧾 Yedekli Arıza Silme — SHA-256 Onayı', wide: true, content: content });
  }
  async function startDtcBackup() {
    if (!state.booted) { U.toast('Uygulama henüz hazır değil.', 'warn'); return; }
    var btn = $('btnDtcBackup'); if (btn) btn.disabled = true;
    try {
      if (!state.dtcs) await loadDtcs();
      setDtcStatus('SHA-256 yedeği alınıyor…', '');
      var data = await U.apiPost('/api/usta/dtc/backup', selectionBody());
      if (!data || !data.ok) {
        setDtcStatus((data && data.error) || 'Yedek alınamadı.', 'err');
        U.toast((data && data.error) || 'Yedek alınamadı.', 'err');
        return;
      }
      state.dtcBackup = data;
      U.logRaw('dtc-backup', { backup_file: data.backup_file, backup_path: data.backup_path, backup_sha256: data.backup_sha256, count: data.count, brand: data.brand, vin: data.vin });
      setDtcStatus('Yedek alındı: ' + (data.backup_file || '—') + ' • ' + (data.count !== undefined ? data.count : arr(data.entries).length) + ' kayıt.', 'ok');
      openDtcBackupModal(data);
    } catch (e) {
      if (!e || !e.isApi) throw e;
      setDtcStatus('Yedek alınamadı: ' + errText(e), 'err');
      U.toast(errText(e), 'err');
    } finally { if (btn) btn.disabled = false; }
  }

  // ---------- 3) Servis & Bakım ----------
  function serviceCardEl(card, compact) {
    var title = card.title_tr || card.title || card.id || 'Servis Fonksiyonu';
    var tags = [el('span', { class: 'tag tag-amber', text: 'Aday' })];
    if (card.requires_security) tags.push(el('span', { class: 'tag tag-blue', text: 'Güvenlik doğrulaması olabilir' }));
    return el('button', {
      type: 'button', class: 'service-card' + (compact ? ' compact' : ''), dataset: { serviceId: String(card.id || '') },
      onclick: run(function () { openServiceWizard(card); })
    }, [
      el('span', { class: 'service-icon', 'aria-hidden': 'true', text: card.icon || '🔧' }),
      el('span', { class: 'service-body' }, [
        el('span', { class: 'service-title', text: title }),
        card.subtitle_tr ? el('span', { class: 'service-sub', text: card.subtitle_tr }) : null,
        card.note_tr ? el('span', { class: 'service-note', text: card.note_tr }) : null,
        el('span', { class: 'service-tags' }, tags)
      ])
    ]);
  }
  function renderServiceGrid() {
    var host = $('serviceGrid'); if (!host) return;
    clear(host);
    state.serviceCards.forEach(function (card) { host.appendChild(serviceCardEl(card, false)); });
    var extra = $('extraServiceGrid'); if (!extra) return;
    clear(extra);
    if (!state.extraCards.length) extra.appendChild(el('p', { class: 'muted small', text: 'Ek servis fonksiyonu bildirilmedi.' }));
    else state.extraCards.forEach(function (card) { extra.appendChild(serviceCardEl(card, true)); });
  }
  function openServiceWizard(card) {
    card = card || {};
    var functionId = card.id || card.function_id || '';
    var needsMes = isFiatGroup();
    var cables = mesCables();
    var wiz = { step: 0, c1: false, c2: false, cable: '', c4: false, busy: false, done: false, result: null };
    var modal = U.openModal({ title: '🛠️ ' + (card.title_tr || 'Servis Fonksiyonu'), wide: true });
    if (!modal) return;
    var body = modal.body;
    var nav = { back: null, next: null, start: null, primary: null };

    function voltage() { return currentVoltage(); }
    function canAdvance() {
      if (wiz.step === 0) return wiz.c1;
      if (wiz.step === 1) return wiz.c2 && voltage() >= 11.8;
      if (wiz.step === 2) return !!wiz.cable;
      return !!(wiz.c1 && wiz.c2 && wiz.cable && wiz.c4 && voltage() >= 11.8);
    }
    function syncNav() {
      if (nav.back) nav.back.disabled = wiz.step === 0 || wiz.busy;
      var ok = canAdvance();
      if (nav.next) nav.next.disabled = !ok || wiz.busy;
      if (nav.start) nav.start.disabled = !ok || wiz.busy;
    }
    function checkCard(id, checked, text, disabled, onChange) {
      var input = el('input', { type: 'checkbox', id: id });
      input.checked = !!checked;
      if (disabled) input.disabled = true;
      input.addEventListener('change', function () { onChange(!!input.checked); syncNav(); });
      return el('label', { class: 'check-card' + (disabled ? ' disabled' : ''), for: id }, [input, el('span', { text: text })]);
    }
    function stepKontak() {
      return el('div', { class: 'wizard-step' }, [
        el('h3', { text: 'Adım 1 — Kontak Açık / Motor Kapalı (KOEO)' }),
        checkCard('wizKontak', wiz.c1, 'Kontak açık ve motor kapalı (KOEO). El freni çekili, vites P/N konumunda.', false, function (v) { wiz.c1 = v; }),
        el('p', { class: 'small muted', text: 'Servis fonksiyonları genellikle kontak açık, motor çalışmıyorken yürütülür. Motor çalışırken yazma işlemi yapılmamalıdır.' })
      ]);
    }
    function stepVoltaj() {
      var v = voltage();
      var low = v < 11.8;
      var step = el('div', { class: 'wizard-step' }, [
        el('h3', { text: 'Adım 2 — Akü Voltajı (min 11.8 V)' }),
        el('div', { class: 'row wrap' }, [
          el('span', { class: 'voltage-big ' + (low ? 'low' : 'good'), text: fmtNum(v, 1) + ' V' }),
          el('span', { class: 'tag ' + (low ? 'tag-red' : 'tag-teal'), text: low ? 'Yetersiz — 11.8 V altı' : 'Yeterli — 11.8 V üzeri' }),
          el('span', { class: 'muted small', text: 'Ölçüm: ' + (state.telemetry.voltage_v !== null ? 'tarama/canlı telemetri' : 'varsayılan demo değeri') })
        ])
      ]);
      if (low) {
        step.appendChild(el('div', { class: 'banner banner-danger' }, [el('strong', { text: '⛔ Akü voltajı 11.8 V altında!' }), el('span', { text: 'Servis fonksiyonu başlatılamaz. Aküyü şarj edin veya motoru çalıştırıp voltajı yükseltin.' })]));
        step.appendChild(checkCard('wizVoltaj', false, 'Akü voltajı 11.8 V üzerinde olmalı — şu an ' + fmtNum(v, 1) + ' V (onaylanamaz).', true, function () {}));
      } else {
        step.appendChild(checkCard('wizVoltaj', wiz.c2, 'Akü voltajı ' + fmtNum(v, 1) + ' V — 11.8 V ve üzerinde, onaylıyorum.', false, function (val) { wiz.c2 = val; }));
      }
      return step;
    }
    function stepKablo() {
      var step = el('div', { class: 'wizard-step' }, [el('h3', { text: 'Adım 3 — MES A1-A6 Kablo Rengi Seçimi' })]);
      if (needsMes) {
        step.appendChild(el('div', { class: 'banner banner-warn' }, [el('strong', { text: '⚠️ MES A1-A6 Uyarısı:' }), el('span', { text: (state.mes && (state.mes.warning_tr || state.mes.summary_tr)) || 'Fiat / Alfa / Jeep / Lancia araçlarda MES kablo rengi kritik önemdedir. Yanlış renk modüllere zarar verebilir.' })]));
      }
      var select = el('select', { class: 'select', id: 'wizKablo', 'aria-label': 'MES kablo rengi' });
      select.appendChild(el('option', { value: '', text: 'Kablo seçin...' }));
      cables.forEach(function (c) {
        select.appendChild(el('option', { value: c.code || '', text: (c.code || '?') + ' — ' + (c.color || '') + (c.modules_tr ? ' (' + c.modules_tr + ')' : '') }));
      });
      select.appendChild(el('option', { value: 'Yok / Gerekmiyor', text: 'Yok / Gerekmiyor' }));
      select.value = wiz.cable;
      select.addEventListener('change', function () { wiz.cable = select.value; syncNav(); });
      step.appendChild(el('label', { class: 'label', for: 'wizKablo', text: 'Kullanılan MES kablo rengi' }));
      step.appendChild(select);
      if (cables.length) {
        step.appendChild(el('div', { class: 'swatch-row' }, cables.map(function (c) {
          return el('span', { class: 'swatch-pill' }, [el('span', { class: 'swatch-dot', style: { background: safeColor(c.color_hex, '#8a94a6') } }), el('span', { text: (c.code || '') + ' ' + (c.color || '') })]);
        })));
      }
      step.appendChild(el('p', { class: 'small muted', text: 'Kabloyu bilmiyorsanız “Yok / Gerekmiyor” seçin; Fiat grubunda MES kablo rengi olmadan işlem yapılmamalıdır.' }));
      return step;
    }
    function stepOnay() {
      return el('div', { class: 'wizard-step' }, [
        el('h3', { text: 'Adım 4 — Aday Veri ve Güvenlik Onayı' }),
        checkCard('wizAday', wiz.c4, 'vehicle_verified:false — Bu servis fonksiyonunun aday/doğrulanmamış veriyle çalıştığını anladım.', false, function (v) { wiz.c4 = v; }),
        el('ul', { class: 'reminder-list' }, [
          el('li', { text: 'El freni çekili, vites P/N konumunda ve motor kapalı olmalı.' }),
          el('li', { text: 'Kontak açık (KOEO) ve akü voltajı 11.8 V üzerinde olmalı.' }),
          el('li', { text: 'MES kablo rengi doğru seçilmeli; yanlış kablo bağlantısından kaçınılmalı.' })
        ]),
        card.requires_security ? el('div', { class: 'banner banner-info' }, [el('strong', { text: 'Güvenlik doğrulaması:' }), el('span', { text: 'Bu fonksiyon Seed-Key / güvenlik erişimi gerektirebilir; sunucu uygun değilse işlemi engeller.' })]) : null,
        state.modeLabel !== 'Simülasyon' ? el('div', { class: 'banner banner-warn' }, [el('strong', { text: 'Güvenlik modu: ' + state.modeLabel }), el('span', { text: 'Salt Okunur modda sunucu bu yazma işlemini engelleyecektir.' })]) : null,
        el('div', { class: 'kv-list' }, [
          el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Kontak / Motor' }), el('span', { class: 'kv-val', text: 'Kontak açık • Motor kapalı (KOEO)' })]),
          el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Akü Voltajı' }), el('span', { class: 'kv-val', text: fmtNum(voltage(), 1) + ' V' })]),
          el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Kablo Rengi' }), el('span', { class: 'kv-val', text: wiz.cable || 'Seçilmedi' })]),
          el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Aday Onayı' }), el('span', { class: 'kv-val', text: 'vehicle_verified:false' })])
        ])
      ]);
    }
    function renderResult() {
      clear(body);
      var data = wiz.result || {};
      if (data.ok) {
        body.appendChild(el('div', { class: 'result-box ok' }, [
          el('div', { class: 'result-title', text: '✅ Tamamlandı — ' + (data.title_tr || card.title_tr || 'Servis Fonksiyonu') }),
          el('div', { text: data.message_tr || 'Servis fonksiyonu başarıyla yürütüldü.' }),
          el('div', { class: 'tag-row' }, [
            el('span', { class: 'tag tag-teal', text: 'Durum: ' + (data.status_tr || data.status_name || data.status || 'Tamamlandı') }),
            data.routine_id ? el('span', { class: 'tag', text: 'Rutin: ' + data.routine_id }) : null,
            data.ecu_name ? el('span', { class: 'tag', text: 'ECU: ' + data.ecu_name }) : null,
            el('span', { class: 'tag', text: 'Ön kontrol: ' + (data.preflight_accepted ? 'kabul edildi' : '—') }),
            el('span', { class: 'tag', text: 'vehicle_verified:false' })
          ]),
          data.result !== undefined ? el('details', { class: 'tech' }, [el('summary', { text: 'Teknik detay' }), el('div', { class: 'tech-body' }, el('pre', { class: 'code-block', text: pretty(data.result) }))]) : null,
          el('div', { class: 'row wrap' }, [el('button', { type: 'button', class: 'btn btn-primary', text: 'Kapat', onclick: function () { U.closeModal(); } })])
        ]));
      } else {
        var blocked = !!data.blocked;
        body.appendChild(el('div', { class: 'result-box ' + (blocked ? 'warn' : 'err') }, [
          el('div', { class: 'result-title', text: blocked ? '🔒 Güvenlik modu engelledi' : '⛔ İşlem tamamlanamadı' }),
          el('div', { text: data.error || 'Bilinmeyen hata.' }),
          blocked ? el('div', { class: 'small', text: 'Salt Okunur / güvenlik modu servis yazma işlemine izin vermiyor. Sunucu modu: ' + state.modeLabel + '.' }) : null,
          data.preflight_required ? el('div', { class: 'small', text: 'Sunucu ön kontrol bilgilerinin eksik olduğunu bildirdi; sihirbazı baştan doldurun.' }) : null,
          el('div', { class: 'row wrap' }, [
            el('button', { type: 'button', class: 'btn btn-primary', text: 'Kapat', onclick: function () { U.closeModal(); } }),
            el('button', { type: 'button', class: 'btn', text: '↺ Tekrar Dene', onclick: function () { wiz.done = false; wiz.result = null; wiz.c1 = false; wiz.c2 = false; wiz.cable = ''; wiz.c4 = false; wiz.step = 0; render(); } })
          ])
        ]));
      }
    }
    async function start() {
      if (wiz.busy) return;
      if (!(wiz.c1 && wiz.c2 && wiz.cable && wiz.c4 && voltage() >= 11.8)) { U.toast('Ön kontroller tamamlanmadı.', 'warn'); return; }
      var preflight = {
        kontak_acik: !!wiz.c1, motor_kapali: !!wiz.c1, aku_voltaji: Number(voltage().toFixed(1)),
        kablo_rengi: wiz.cable, aday_onay: !!wiz.c4
      };
      wiz.busy = true;
      if (nav.start) { nav.start.disabled = true; nav.start.textContent = '⏳ Başlatılıyor...'; }
      try {
        var data = await U.apiPost('/api/usta/service/run', selectionBody({ function_id: functionId, action: 'run', preflight: preflight }));
        U.logRaw('service-run', data && data.ok ? (data.result !== undefined ? data.result : { ok: true, function_id: functionId, status_tr: data.status_tr }) : { ok: false, blocked: !!data.blocked, error: data.error });
        wiz.result = data; wiz.done = true;
      } catch (e) {
        if (isAbort(e)) { wiz.busy = false; return; }
        if (e && e.isApi) {
          var d = e.data || {};
          wiz.result = { ok: false, error: errText(e), preflight_required: !!d.preflight_required, blocked: !!d.blocked };
          wiz.done = true;
        } else { wiz.busy = false; throw e; }
      }
      wiz.busy = false;
      render();
      if (wiz.result && wiz.result.ok) U.toast('Servis fonksiyonu tamamlandı.', 'ok');
      else if (wiz.result) U.toast(wiz.result.error || 'Servis fonksiyonu tamamlanamadı.', 'warn');
    }
    function render() {
      clear(body);
      nav = { back: null, next: null, start: null };
      if (wiz.done) { renderResult(); return; }
      body.appendChild(el('div', { class: 'wizard-head' }, [
        el('span', { class: 'service-icon big', 'aria-hidden': 'true', text: card.icon || '🔧' }),
        el('div', null, [
          el('h3', { text: card.title_tr || 'Servis Fonksiyonu' }),
          card.subtitle_tr ? el('p', { class: 'muted small', text: card.subtitle_tr }) : null,
          card.note_tr ? el('p', { class: 'small muted', text: card.note_tr }) : null,
          el('div', { class: 'service-tags' }, [el('span', { class: 'tag tag-amber', text: 'Aday servis fonksiyonu' }), el('span', { class: 'tag', text: 'vehicle_verified:false' })])
        ])
      ]));
      var labels = ['1 · Kontak & Motor', '2 · Akü Voltajı', '3 · Kablo Rengi', '4 · Aday Onayı'];
      body.appendChild(el('div', { class: 'wizard-steps' }, labels.map(function (label, i) {
        return el('span', { class: 'wstep' + (i === wiz.step ? ' active' : (i < wiz.step ? ' done' : '')), text: label });
      })));
      if (wiz.step === 0) body.appendChild(stepKontak());
      else if (wiz.step === 1) body.appendChild(stepVoltaj());
      else if (wiz.step === 2) body.appendChild(stepKablo());
      else body.appendChild(stepOnay());

      nav.back = el('button', { type: 'button', class: 'btn btn-ghost', text: '← Geri', onclick: function () { if (wiz.step > 0) { wiz.step--; render(); } } });
      var actions = [nav.back];
      if (wiz.step < 3) {
        nav.next = el('button', { type: 'button', class: 'btn btn-primary', text: 'İleri →', onclick: function () { if (canAdvance() && wiz.step < 3) { wiz.step++; render(); } } });
        actions.push(nav.next);
      } else {
        nav.start = el('button', { type: 'button', class: 'btn btn-primary', text: '🚀 Başlat', onclick: run(start) });
        actions.push(nav.start);
      }
      body.appendChild(el('div', { class: 'wizard-nav' }, actions));
      syncNav();
    }
    render();
  }

  // ---------- 4) Canlı değerler ----------
  function setLiveStatus(text, cls) {
    var n = $('liveStatus'); if (!n) return;
    n.textContent = text;
    n.className = 'live-status' + (cls === 'on' ? ' live-on' : (cls === 'err' ? ' live-err' : ''));
  }
  function readingKey(r) {
    var k = String((r && r.key) || '').toLowerCase().trim();
    if (KEY_ALIASES[k]) return KEY_ALIASES[k];
    var pid = String((r && r.pid) || '').toUpperCase().replace(/^0X/, '');
    if (pid.length === 1) pid = '0' + pid;
    if (PID_TO_KEY[pid]) return PID_TO_KEY[pid];
    return k || 'pid_' + pid;
  }
  function initGauges() {
    var host = $('liveGauges'); if (!host) return;
    clear(host);
    var NS = 'http://www.w3.org/2000/svg';
    var R = 46, C = 2 * Math.PI * R, ARC = C * 0.75;
    GAUGE_DEFS.forEach(function (def) {
      var svg = document.createElementNS(NS, 'svg');
      svg.setAttribute('viewBox', '0 0 120 120');
      svg.setAttribute('aria-hidden', 'true');
      function circle(cls, color) {
        var c = document.createElementNS(NS, 'circle');
        c.setAttribute('cx', '60'); c.setAttribute('cy', '60'); c.setAttribute('r', String(R));
        c.setAttribute('class', cls);
        if (color) c.setAttribute('stroke', color);
        c.setAttribute('stroke-dasharray', ARC.toFixed(2) + ' ' + C.toFixed(2));
        c.setAttribute('stroke-dashoffset', ARC.toFixed(2));
        c.setAttribute('transform', 'rotate(135 60 60)');
        return c;
      }
      var bg = circle('gauge-arc-bg', null);
      var arc = circle('gauge-arc', def.color);
      svg.appendChild(bg); svg.appendChild(arc);
      var valEl = el('span', { class: 'gauge-val', text: '—' });
      var dial = el('div', { class: 'gauge-dial' }, [svg, el('div', { class: 'gauge-center' }, [valEl, el('span', { class: 'gauge-unit', text: def.unit })])]);
      host.appendChild(el('div', { class: 'gauge', dataset: { gauge: def.key } }, [dial, el('div', { class: 'gauge-label', text: def.label })]));
      state.live.gauges[def.key] = {
        def: def, arc: arc, arcLen: ARC, valEl: valEl,
        set: function (raw) {
          var v = numOrNull(raw);
          if (v === null) { this.valEl.textContent = '—'; this.arc.setAttribute('stroke-dashoffset', this.arcLen.toFixed(2)); return; }
          var frac = (v - def.min) / (def.max - def.min);
          frac = Math.max(0, Math.min(1, frac));
          this.valEl.textContent = def.digits ? fmtNum(v, def.digits) : fmtInt(v);
          this.arc.setAttribute('stroke-dashoffset', (this.arcLen * (1 - frac)).toFixed(2));
        }
      };
    });
  }
  function initChart() {
    var canvas = $('liveChart');
    if (!canvas || !window.UstaCharts || typeof window.UstaCharts.createLineChart !== 'function') {
      var host = $('chartLegend');
      if (host) { clear(host); host.appendChild(el('span', { class: 'muted small', text: 'Grafik motoru yüklenemedi.' })); }
      return;
    }
    var chart = window.UstaCharts.createLineChart(canvas, {
      windowMs: 60000,
      channels: CHANNELS.map(function (c) { return { key: c.key, label: c.label, unit: c.unit, color: c.color, range: c.range, visible: c.visible !== false }; })
    });
    if (!chart) return;
    state.live.chart = chart;
    var legend = $('chartLegend'); if (!legend) return;
    clear(legend);
    CHANNELS.forEach(function (c) {
      var valEl = el('span', { class: 'legend-val', text: '—' });
      var chip = el('button', {
        type: 'button', class: 'legend-chip' + (c.visible === false ? ' off' : ''), 'aria-pressed': c.visible === false ? 'false' : 'true',
        dataset: { chartKey: c.key }, title: c.label + ' kanalını aç/kapat',
        onclick: run(function () {
          var visible = chart.toggle(c.key);
          chip.classList.toggle('off', !visible);
          chip.setAttribute('aria-pressed', visible ? 'true' : 'false');
        })
      }, [el('span', { class: 'legend-dot', style: { background: c.color } }), el('span', { text: c.label }), valEl]);
      legend.appendChild(chip);
      state.live.legendVals[c.key] = valEl;
    });
  }
  function resetLiveData() {
    state.live.values = {}; state.live.readings = {};
    if (state.live.chart) state.live.chart.clear();
    GAUGE_DEFS.forEach(function (g) { var gg = state.live.gauges[g.key]; if (gg) gg.set(null); });
    CHANNELS.forEach(function (c) { var v = state.live.legendVals[c.key]; if (v) v.textContent = '—'; });
    txt('liveLastSample', 'Son örnek: —');
  }
  function applyLiveSample(data) {
    var values = {};
    arr(data.readings).forEach(function (r) {
      if (!r) return;
      var key = readingKey(r);
      state.live.readings[key] = r;
      var n = numOrNull(r.value);
      if (n !== null) { values[key] = n; state.live.values[key] = n; }
      else if (r.text !== undefined && r.text !== null) state.live.values[key] = String(r.text);
    });
    var t = data.telemetry || {};
    var tv = numOrNull(t.voltage_v); if (tv !== null) values.voltage = tv;
    var tr = numOrNull(t.rpm); if (tr !== null) values.rpm = tr;
    var tc = numOrNull(t.coolant_c); if (tc !== null) values.coolant = tc;
    var koeo = (t.koeo !== undefined && t.koeo !== null) ? !!t.koeo : (values.rpm !== undefined ? values.rpm === 0 : null);
    if (values.voltage !== undefined) state.telemetry.voltage_v = values.voltage;
    if (values.rpm !== undefined) state.telemetry.rpm = values.rpm;
    if (values.coolant !== undefined) state.telemetry.coolant_c = values.coolant;
    if (koeo !== null) state.telemetry.koeo = koeo;
    if (t.status_tr) state.telemetry.status_tr = String(t.status_tr);
    renderTelemetryHeader();
    GAUGE_DEFS.forEach(function (g) { var gg = state.live.gauges[g.key]; if (gg) gg.set(values[g.key]); });
    CHANNELS.forEach(function (c) {
      var vEl = state.live.legendVals[c.key]; if (!vEl) return;
      var v = values[c.key];
      vEl.textContent = v === undefined ? '—' : ((c.digits ? fmtNum(v, c.digits) : fmtInt(v)) + (c.unit ? ' ' + c.unit : ''));
    });
    var tms = numOrNull(data.t_ms); if (tms === null) tms = Date.now();
    var chartVals = {};
    Object.keys(values).forEach(function (k) { if (typeof values[k] === 'number' && isFinite(values[k])) chartVals[k] = values[k]; });
    if (state.live.chart) state.live.chart.push({ t_ms: tms, values: chartVals });
    txt('liveLastSample', 'Son örnek: ' + new Date().toLocaleTimeString('tr-TR'));
    if (state.live.recording) {
      state.live.recSamples.push({ t_ms: tms, values: chartVals });
      txt('recInfo', 'Kayıt sürüyor: ' + state.live.recSamples.length + ' örnek');
    }
    setLiveStatus('Canlı akış • 1 sn', 'on');
  }
  async function pollLiveOnce() {
    if (!state.booted || !state.live.active || state.live.inFlight) return;
    if (!state.brand && !state.preset) return;
    state.live.inFlight = true;
    var seq = ++state.live.seq;
    var ctrl = typeof AbortController !== 'undefined' ? new AbortController() : null;
    state.live.abort = ctrl;
    try {
      var url = '/api/usta/live/sample?' + qs({ brand: state.brand, preset: state.preset || undefined, pids: LIVE_PIDS });
      var data = await U.apiGet(url, ctrl ? { signal: ctrl.signal } : {});
      if (seq !== state.live.seq || !state.live.active) return;
      if (data && data.ok) applyLiveSample(data);
      else { setLiveStatus('Canlı akış hatası', 'err'); if (data && data.error) U.toast(String(data.error), 'err'); }
    } catch (e) {
      if (isAbort(e)) return;
      if (seq !== state.live.seq) return;
      setLiveStatus('Bağlantı hatası', 'err');
      if (e && e.isApi) U.toast('Canlı veri: ' + errText(e), 'err'); else handleError(e);
    } finally {
      if (seq === state.live.seq) { state.live.inFlight = false; state.live.abort = null; }
    }
  }
  function startLivePolling() {
    if (state.live.active) { if (state.live.timer) return; }
    state.live.active = true;
    if (!state.live.timer) state.live.timer = setInterval(function () { void pollLiveOnce(); }, 1000);
    void pollLiveOnce();
  }
  function stopLivePolling() {
    state.live.active = false;
    if (state.live.timer) { clearInterval(state.live.timer); state.live.timer = null; }
    if (state.live.abort) { try { state.live.abort.abort(); } catch (_) {} state.live.abort = null; }
    state.live.inFlight = false;
    state.live.seq++;
    if (state.screen !== 'live') setLiveStatus('Canlı akış duraklatıldı', '');
  }
  function updateRecUi() {
    var btn = $('btnRecToggle'); if (!btn) return;
    if (state.live.recording) { btn.textContent = '⏹ Kayıt Durdur'; btn.classList.add('rec-on'); }
    else { btn.textContent = '⏺ Kayıt Başlat'; btn.classList.remove('rec-on'); }
    txt('recInfo', (state.live.recording ? 'Kayıt sürüyor: ' : 'Kayıt durduruldu • ') + state.live.recSamples.length + ' örnek');
  }
  function renderRecordResult(data, count, isErr) {
    var host = $('recordResult'); if (!host) return;
    clear(host);
    if (data && data.ok) {
      host.appendChild(el('div', { class: 'result-box ok' }, [
        el('div', { class: 'result-title', text: '✅ Kayıt kaydedildi (' + (data.count !== undefined ? data.count : count) + ' örnek)' }),
        el('div', { text: data.message_tr || 'Canlı kayıt dosyaya yazıldı.' }),
        el('div', { class: 'kv-list' }, [
          el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Dosya' }), el('span', { class: 'kv-val' }, el('code', { text: data.file || '—' }))]),
          el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Yol' }), el('span', { class: 'kv-val' }, el('code', { text: data.path || '—' }))])
        ])
      ]));
    } else {
      host.appendChild(el('div', { class: 'result-box err', text: (data && data.error) || 'Kayıt kaydedilemedi.' }));
    }
  }
  async function toggleRecording() {
    if (state.live.recBusy) return;
    if (!state.live.recording) {
      state.live.recSamples = []; state.live.recording = true;
      updateRecUi();
      var rr = $('recordResult'); if (rr) clear(rr);
      U.toast('Kayıt başladı — canlı örnekler toplanıyor.', 'info');
      return;
    }
    state.live.recording = false;
    updateRecUi();
    var samples = state.live.recSamples.slice();
    if (!samples.length) { U.toast('Kayıt boş — önce en az bir canlı örnek alın.', 'warn'); return; }
    state.live.recBusy = true;
    var btn = $('btnRecToggle'); if (btn) btn.disabled = true;
    try {
      var data = await U.apiPost('/api/usta/live/record', selectionBody({ samples: samples }));
      renderRecordResult(data, samples.length, false);
      if (data && data.ok) U.toast('Kayıt kaydedildi: ' + (data.file || ''), 'ok');
      else U.toast((data && data.error) || 'Kayıt kaydedilemedi.', 'err');
    } catch (e) {
      if (!e || !e.isApi) { renderRecordResult({ ok: false, error: errText(e) }, samples.length, true); throw e; }
      renderRecordResult({ ok: false, error: errText(e) }, samples.length, true);
      U.toast(errText(e), 'err');
    } finally { state.live.recBusy = false; if (btn) btn.disabled = false; }
  }
  function downloadCsv() {
    var samples = state.live.recSamples;
    if (!samples || !samples.length) { U.toast('CSV için önce kayıt alın (Kayıt Başlat → birkaç örnek → Kayıt Durdur).', 'warn'); return; }
    var keys = [];
    CHANNELS.forEach(function (c) { keys.push(c.key); });
    samples.forEach(function (s) { Object.keys(s.values || {}).forEach(function (k) { if (keys.indexOf(k) < 0) keys.push(k); }); });
    var lines = ['t_ms,' + keys.join(',')];
    samples.forEach(function (s) {
      var row = [String(s.t_ms)];
      keys.forEach(function (k) { var v = (s.values || {})[k]; row.push(v === undefined || v === null ? '' : String(v)); });
      lines.push(row.join(','));
    });
    var ok = U.downloadFile('openlaunch-usta-canli-kayit.csv', 'text/csv;charset=utf-8', '\uFEFF' + lines.join('\n'));
    U.toast(ok ? 'CSV indirildi (' + samples.length + ' örnek).' : 'CSV indirilemedi.', ok ? 'ok' : 'err');
  }
  var liveSearchSeq = 0;
  function renderLiveSearch(data, q) {
    var host = $('liveSearchResults'); if (!host) return;
    clear(host);
    if (!data || !data.ok) {
      host.appendChild(el('div', { class: 'live-read-err', text: 'Arama başarısız: ' + ((data && data.error) || 'Bilinmeyen hata') }));
      return;
    }
    var results = arr(data.results);
    host.appendChild(el('div', { class: 'row wrap between' }, [
      el('span', { class: 'small muted', text: '“' + q + '” için ' + (data.count !== undefined ? data.count : results.length) + ' sonuç • Marka: ' + brandName(state.brand) }),
      el('span', { class: 'tag', text: 'vehicle_verified:false' })
    ]));
    if (data.stale_data_warning) host.appendChild(el('div', { class: 'banner banner-warn', text: '⚠️ ' + data.stale_data_warning }));
    if (!results.length) { host.appendChild(el('div', { class: 'empty-state', text: 'Sonuç bulunamadı. Farklı bir PID/DID veya ad deneyin.' })); return; }
    results.forEach(function (r) {
      r = r || {};
      var id = r.identifier || '';
      var readHost = el('div', { class: 'live-read-result' });
      var btn = el('button', { type: 'button', class: 'btn btn-small btn-primary', text: '📡 Canlı Oku', onclick: run(function () { return readLive(id, readHost, btn); }) });
      var head = el('div', { class: 'live-pid-head' }, [
        el('span', { class: 'live-pid-name', text: r.name || id || 'Değer' }),
        id ? el('span', { class: 'code-inline', text: id }) : null,
        r.kind ? el('span', { class: 'tag tag-blue', text: r.kind }) : null,
        r.unit ? el('span', { class: 'tag', text: 'Birim: ' + r.unit }) : null
      ]);
      var card = el('div', { class: 'live-pid-card' }, [head]);
      if (r.description) card.appendChild(el('div', { class: 'live-pid-desc', text: r.description }));
      if (r.formula) card.appendChild(el('div', { class: 'formula-line', text: 'Formül: ' + r.formula }));
      var meta = [el('span', { class: 'tag', text: 'Köken: ' + [r.brand || state.brand || '—', r.source || '—'].join(' • ') })];
      if (r.confidence !== undefined && r.confidence !== null) meta.push(el('span', { class: 'tag', text: 'Güven: ' + r.confidence }));
      if (r.ecu) meta.push(el('span', { class: 'tag', text: 'ECU: ' + r.ecu }));
      meta.push(el('span', { class: 'tag', text: 'vehicle_verified:false' }));
      card.appendChild(el('div', { class: 'live-pid-meta' }, [btn].concat(meta)));
      card.appendChild(readHost);
      host.appendChild(card);
    });
  }
  async function searchLive(qOverride) {
    var input = $('liveSearchInput');
    var q = (qOverride !== undefined ? String(qOverride) : (input ? input.value : '')).trim();
    if (!q) { U.toast('Arama için bir PID, DID veya ad yazın (örn. F190).', 'warn'); return; }
    if (input) input.value = q;
    var host = $('liveSearchResults'); if (!host) return;
    clear(host); host.appendChild(el('div', { class: 'muted small', text: 'Veritabanında aranıyor: ' + q + '…' }));
    var seq = ++liveSearchSeq;
    try {
      var data = await U.apiGet('/api/usta/live/search?' + qs({ brand: state.brand, q: q, limit: 25 }));
      if (seq !== liveSearchSeq) return;
      renderLiveSearch(data, q);
    } catch (e) {
      if (seq !== liveSearchSeq) return;
      if (!host.isConnected) return;
      clear(host); host.appendChild(el('div', { class: 'live-read-err', text: 'Arama başarısız: ' + errText(e) }));
      if (!e || !e.isApi) throw e;
    }
  }
  async function readLive(identifier, host, btn) {
    if (!host) return;
    clear(host); host.appendChild(el('div', { class: 'muted small', text: 'Okunuyor: ' + identifier + '…' }));
    if (btn) btn.disabled = true;
    try {
      var data = await U.apiPost('/api/usta/live/read', selectionBody({ query: identifier }));
      if (!host.isConnected) return;
      clear(host);
      if (data && data.ok) {
        U.logRaw('live-read', { query: data.query || identifier, name: data.name, identifier: data.identifier, did: data.did, protocol: data.protocol, unit: data.unit, formula: data.formula, value: data.value, text: data.text, raw: data.raw, ecu_name: data.ecu_name });
        var valStr = (data.value !== undefined && data.value !== null) ? String(data.value) : '—';
        host.appendChild(el('div', { class: 'live-read-box' }, [
          el('span', { class: 'live-read-value', text: valStr + (data.unit ? ' ' + data.unit : '') }),
          el('span', { class: 'live-read-text', text: data.text !== undefined && data.text !== null ? String(data.text) : '' }),
          el('span', { class: 'tag tag-teal', text: data.name || identifier })
        ]));
        var meta = [];
        if (data.identifier || data.did) meta.push('Tanımlayıcı: ' + (data.identifier || '—') + (data.did ? ' • DID: ' + data.did : ''));
        if (data.protocol) meta.push('Protokol: ' + data.protocol);
        if (data.ecu_name) meta.push('ECU: ' + data.ecu_name);
        if (data.formula) meta.push('Formül: ' + data.formula);
        if (meta.length) host.appendChild(el('div', { class: 'small muted mt-sm', text: meta.join(' • ') }));
        if (data.raw !== undefined && data.raw !== null) host.appendChild(el('div', { class: 'raw-small mt-sm', text: 'Ham: ' + (typeof data.raw === 'string' ? data.raw : pretty(data.raw)) + ' • vehicle_verified:false' }));
      } else {
        host.appendChild(el('div', { class: 'live-read-hint', text: 'ℹ️ ' + ((data && (data.hint_tr || data.error)) || 'Bu değer canlı okunamadı.') }));
      }
    } catch (e) {
      if (!host.isConnected) return;
      clear(host);
      host.appendChild(el('div', { class: 'live-read-err', text: 'Canlı okuma hatası: ' + errText(e) }));
      if (!e || !e.isApi) throw e;
    } finally { if (btn) btn.disabled = false; }
  }

  // ---------- 5) Marka & Model ----------
  function isPopularBrand(b, index) {
    if (b && b.popular === true) return true;
    var id = String((b && (b.id || b.name_tr)) || '').toLocaleLowerCase('tr');
    return POPULAR_TR_ORDER.indexOf(id) >= 0;
  }
  function brandTileEl(b) {
    var models = arr(b.models).map(function (m) { return typeof m === 'string' ? m : (m && (m.name || m.name_tr || m.model || m.title_tr)) || ''; }).filter(Boolean);
    var shown = models.slice(0, 5);
    var name = b.name_tr || b.id || 'Marka';
    var kids = [
      el('span', { class: 'brand-top' }, [
        el('span', { class: 'brand-name', text: name }),
        b.popular ? el('span', { class: 'brand-star', 'aria-label': 'Popüler marka', text: '★' }) : null
      ])
    ];
    if (shown.length) {
      var chips = shown.map(function (m) { return el('span', { class: 'model-chip', text: m }); });
      if (models.length > shown.length) chips.push(el('span', { class: 'brand-more', text: '+' + (models.length - shown.length) + ' model' }));
      kids.push(el('span', { class: 'brand-models' }, chips));
    } else {
      kids.push(el('span', { class: 'small muted', text: b.builtin_profile ? 'Yerleşik profil: ' + b.builtin_profile : 'Model listesi yok' }));
    }
    return el('button', {
      type: 'button', class: 'brand-tile' + (state.brand === b.id && !state.preset ? ' selected' : ''), dataset: { brandId: b.id || '' },
      'aria-label': name + ' markasını seç', onclick: run(function () { return selectBrand(b.id); })
    }, kids);
  }
  function renderBrandTiles(filterOverride) {
    var filter = (filterOverride !== undefined ? String(filterOverride) : state.brandFilter).toLocaleLowerCase('tr').trim();
    state.brandFilter = filter;
    var all = state.brands.filter(function (b) {
      if (!filter) return true;
      var hay = ((b.name_tr || '') + ' ' + (b.id || '') + ' ' + arr(b.models).join(' ')).toLocaleLowerCase('tr');
      return hay.indexOf(filter) >= 0;
    });
    var popular = [];
    if (filter) {
      popular = all.filter(function (b) { return isPopularBrand(b); });
    } else {
      // Popüler TR markaları önce (öngörülen sırayla), ardından sunucunun popular işaretledikleri
      var byId = {};
      state.brands.forEach(function (b) { byId[String(b.id || '').toLocaleLowerCase('tr')] = b; });
      var used = {};
      POPULAR_TR_ORDER.forEach(function (key) { var b = byId[key]; if (b && !used[b.id || key]) { popular.push(b); used[b.id || key] = true; } });
      state.brands.forEach(function (b) { if (!used[b.id]) { if (b.popular === true && popular.length < 15) popular.push(b); used[b.id] = true; } });
      if (!popular.length) popular = state.brands.slice(0, 8);
    }
    var sorted = all.slice().sort(function (a, b) { return String(a.name_tr || a.id || '').localeCompare(String(b.name_tr || b.id || ''), 'tr'); });
    var popHost = $('popularBrands'), allHost = $('allBrands');
    if (popHost) {
      clear(popHost);
      if (!popular.length) popHost.appendChild(el('div', { class: 'empty-state', text: filter ? 'Filtreyle eşleşen popüler marka yok.' : 'Marka listesi yüklenemedi.' }));
      else popular.forEach(function (b) { popHost.appendChild(brandTileEl(b)); });
    }
    if (allHost) {
      clear(allHost);
      if (!sorted.length) allHost.appendChild(el('div', { class: 'empty-state', text: filter ? 'Marka bulunamadı.' : 'Marka listesi yüklenemedi.' }));
      else sorted.forEach(function (b) { allHost.appendChild(brandTileEl(b)); });
    }
    txt('popularCount', '(' + popular.length + ')');
    txt('allBrandsCount', '(' + sorted.length + ' marka)');
  }
  function syncBrandSelection() {
    document.querySelectorAll('.brand-tile[data-brand-id]').forEach(function (t) {
      t.classList.toggle('selected', t.dataset.brandId === state.brand && !state.preset);
    });
  }
  async function selectBrand(id) {
    if (!id) return;
    state.brand = id; state.preset = '';
    var b = state.brands.find(function (x) { return x.id === id; });
    state.vehicle = { title_tr: (b && b.name_tr) || brandName(id), vin: '', brand: id, model: '', year: '', fuel_tr: '' };
    resetSelectionViews();
    syncDemoActive(); updateVehicleHeader();
    renderBrandTiles(state.brandFilter);
    await loadBrandDetail(id);
  }
  function sampleText(x) {
    if (x === null || x === undefined) return '';
    if (typeof x === 'string' || typeof x === 'number') return String(x);
    return String(x.identifier || x.code || x.name || x.name_tr || x.title_tr || x.id || pretty(x));
  }
  async function loadBrandDetail(id) {
    var host = $('brandDbPanel'); if (!host) return;
    state.brandDetailId = id;
    clear(host);
    host.appendChild(el('div', { class: 'card muted', text: brandName(id) + ' veritabanı yükleniyor…' }));
    try {
      var data = await U.apiGet('/api/usta/brand?' + qs({ brand: id }));
      if (state.brand !== id) return;
      if (!data || !data.ok) {
        clear(host); host.appendChild(el('div', { class: 'banner banner-danger', text: 'Marka veritabanı alınamadı: ' + ((data && data.error) || 'Bilinmeyen hata') }));
        return;
      }
      state.brandDetail = data;
      renderBrandDetail(data);
    } catch (e) {
      if (state.brand !== id) return;
      clear(host); host.appendChild(el('div', { class: 'banner banner-danger', text: 'Marka veritabanı alınamadı: ' + errText(e) }));
      if (!e || !e.isApi) throw e;
    }
  }
  function renderBrandDetail(data) {
    var host = $('brandDbPanel'); if (!host) return;
    clear(host);
    var brand = data.brand || {};
    var db = data.db || {};
    var counts = db.counts || {};
    var profile = data.profile || {};
    var functions = arr(data.functions);
    var panel = el('div', { class: 'card db-panel' });
    panel.appendChild(el('div', { class: 'db-panel-head' }, [
      el('div', null, [
        el('span', { class: 'eyebrow', text: 'BİRLEŞİK VERİTABANI — MARKA PANELİ' }),
        el('h2', { text: brand.name_tr || brandName(state.brand) }),
        el('p', { class: 'muted small', text: 'Profil: ' + (profile.display || profile.id || brand.builtin_profile || '—') + ' • Tüm kayıtlar vehicle_verified:false aday veridir.' })
      ]),
      el('div', { class: 'row wrap' }, [
        el('button', { type: 'button', class: 'btn btn-primary', text: '⚡ Bu markayla tara', onclick: run(async function () { if (!state.preset) state.brand = brand.id || state.brand; showScreen('scan'); if (state.scanning) state.scanQueued = true; else await runScan(); }) }),
        el('button', { type: 'button', class: 'btn btn-ghost btn-small', text: 'Kapat', onclick: function () { var p = $('brandDbPanel'); if (p) clear(p); } })
      ])
    ]));
    if (db.available === false) panel.appendChild(el('div', { class: 'banner banner-warn', text: 'Bu marka için birleşik veritabanı kaydı bulunamadı; yalnızca yerleşik profil kullanılabilir.' }));
    if (db.stale_data_warning) panel.appendChild(el('div', { class: 'banner banner-warn mt', text: '⚠️ ' + db.stale_data_warning }));
    var countDefs = [['dtcs', 'Arıza Kodu (DTC)'], ['dids', 'DID / PID'], ['ecus', 'ECU'], ['proxi', 'PROXI'], ['routines', 'Rutin'], ['topology', 'Topoloji']];
    panel.appendChild(el('div', { class: 'count-grid mt' }, countDefs.map(function (cd) {
      return el('div', { class: 'count-box' }, [el('div', { class: 'count-num', text: counts[cd[0]] !== undefined ? fmtInt(counts[cd[0]]) : '—' }), el('div', { class: 'count-label', text: cd[1] })]);
    })));
    if (db.path) panel.appendChild(el('div', { class: 'small muted mt-sm' }, el('code', { text: db.path })));

    var topEcus = arr(db.top_ecus);
    if (topEcus.length) {
      panel.appendChild(el('h3', { class: 'mt', text: 'En Çok Kayıtlı ECU’lar' }));
      panel.appendChild(el('div', { class: 'tag-row mt-sm' }, topEcus.slice(0, 14).map(function (e) {
        if (typeof e === 'string') return el('span', { class: 'tag', text: e });
        return el('span', { class: 'tag', text: String((e && (e.name || e.ecu_name)) || 'ECU') + (e && e.count !== undefined ? ' • ' + e.count : '') });
      })));
    }

    panel.appendChild(el('h3', { class: 'mt', text: 'Servis Fonksiyonları (' + functions.length + ')' }));
    if (!functions.length) {
      panel.appendChild(el('p', { class: 'muted small mt-sm', text: 'Bu marka için listelenen servis fonksiyonu yok.' }));
    } else {
      var list = el('div', { class: 'fn-list mt-sm' });
      functions.forEach(function (fn) {
        fn = fn || {};
        var title = fn.title_tr || fn.id || 'Fonksiyon';
        var available = fn.available !== false;
        var tags = [
          el('span', { class: 'tag ' + (available ? 'tag-teal' : ''), text: available ? 'Hazır' : 'Veri yok' }),
          fn.requires_security ? el('span', { class: 'tag tag-blue', text: 'Güvenlik doğrulaması' }) : null
        ];
        if (fn.ecu_name) tags.push(el('span', { class: 'tag', text: 'ECU: ' + fn.ecu_name }));
        if (fn.routine_id) tags.push(el('span', { class: 'tag', text: 'Rutin: ' + fn.routine_id }));
        var mapped = {
          id: fn.id, title_tr: title, subtitle_tr: fn.description_tr || '', icon: fn.icon || '🔧',
          requires_security: !!fn.requires_security, routine_id: fn.routine_id || '', note_tr: fn.note_tr || '', available: available
        };
        list.appendChild(el('div', { class: 'fn-row' }, [
          el('div', { class: 'fn-main' }, [
            el('div', { class: 'fn-title', text: title }),
            fn.description_tr ? el('div', { class: 'fn-desc', text: fn.description_tr }) : null,
            fn.note_tr ? el('div', { class: 'small muted', text: fn.note_tr }) : null,
            el('div', { class: 'fn-tags' }, tags)
          ]),
          el('button', {
            type: 'button', class: 'btn btn-small' + (available ? ' btn-primary' : ''), disabled: !available,
            text: available ? '🛠️ Servis Sihirbazı' : 'Kullanılamıyor',
            onclick: run(function () { openServiceWizard(mapped); })
          })
        ]));
      });
      panel.appendChild(list);
    }

    var samplesDtcs = arr(db.sample_dtcs);
    if (samplesDtcs.length) {
      panel.appendChild(el('h3', { class: 'mt', text: 'Örnek Arıza Kodları' }));
      panel.appendChild(el('div', { class: 'sample-grid mt-sm' }, samplesDtcs.slice(0, 9).map(function (d) {
        d = d || {};
        return el('div', { class: 'sample-card' }, [
          el('div', null, [el('strong', { text: d.code || '—' }), el('span', { text: d.title || '' })]),
          d.description_tr ? el('div', { class: 'small muted', text: d.description_tr }) : null
        ]);
      })));
    }
    var sampleGroups = [['Örnek ECU’lar', db.sample_ecus], ['Örnek DID’ler', db.sample_dids], ['Örnek PROXI', db.sample_proxi]];
    sampleGroups.forEach(function (g) {
      var items = arr(g[1]);
      if (!items.length) return;
      panel.appendChild(el('h3', { class: 'mt', text: g[0] }));
      var shown = items.slice(0, 18);
      var chips = shown.map(function (it) { return el('span', { class: 'tag', text: sampleText(it) }); });
      if (items.length > shown.length) chips.push(el('span', { class: 'tag', text: '+' + (items.length - shown.length) + ' daha' }));
      panel.appendChild(el('div', { class: 'tag-row mt-sm' }, chips));
    });

    var preset = data.preset;
    if (preset) panel.appendChild(el('p', { class: 'small muted mt', text: 'Önerilen demo araç: ' + (preset.title_tr || preset.id || '—') + '. Taramada demo profili kullanılır.' }));

    host.appendChild(panel);
    try { panel.scrollIntoView({ behavior: 'smooth', block: 'start' }); } catch (_) {}
  }

  // ---------- 5b) Araç Destek Rehberi (otomatik tarama dışı sayfa) ----------
  function supportText(v) { return String(v === null || v === undefined ? '' : v).toLocaleLowerCase('tr'); }
  function supportBrandById(id) {
    if (!state.support) return null;
    return arr(state.support.brands).find(function (b) { return b && b.id === id; }) || null;
  }
  function supportDbCounts(b) {
    var db = (b && b.db) || {};
    return {
      available: db.available === true,
      dtcs: Number(db.dtcs) || 0, dids: Number(db.dids) || 0, proxi: Number(db.proxi) || 0,
      ecus: Number(db.ecus) || 0, routines: Number(db.routines) || 0,
      topology: Number(db.topology) || 0, total: Number(db.total) || 0
    };
  }
  function supportFunctionHaystack(fn) {
    fn = fn || {};
    return supportText([fn.title_tr, fn.short_title_tr, fn.subtitle_tr, fn.note_tr, fn.category_tr, fn.id].join(' '));
  }
  function supportBrandHaystack(b) {
    var funcs = arr(b.functions).map(supportFunctionHaystack).join(' ');
    return supportText([b.name_tr, b.id, arr(b.models).join(' '), b.profile_display, b.support_level_tr, funcs].join(' '));
  }
  function supportBrandMatches(b, query, cat) {
    if (cat && cat !== 'all' && !arr(b.functions).some(function (fn) { return fn.category_id === cat; })) return false;
    if (!query) return true;
    return supportBrandHaystack(b).indexOf(query) >= 0;
  }
  function supportInitial(name) {
    var s = String(name || '?').trim();
    return s ? s.charAt(0).toLocaleUpperCase('tr') : '?';
  }
  function supportStatCard(icon, num, label, sub) {
    return el('div', { class: 'support-stat-card' }, [
      el('div', { class: 'support-stat-ico', 'aria-hidden': 'true', text: icon }),
      el('div', null, [
        el('div', { class: 'support-stat-num', text: num }),
        el('div', { class: 'support-stat-label', text: label }),
        sub ? el('div', { class: 'support-stat-sub', text: sub }) : null
      ])
    ]);
  }
  function renderSupportStats(data) {
    var host = $('supportStats'); if (!host) return;
    clear(host);
    var totals = (data && data.totals) || {};
    var brands = arr(data && data.brands).length;
    var models = Number(totals.models) || 0;
    var functions = Number(totals.service_functions) || 0;
    host.appendChild(supportStatCard('🚗', String(brands), 'Desteklenen Marka', 'Sadece desteklenen araçlar'));
    host.appendChild(supportStatCard('📋', fmtInt(models), 'Araç / Model', 'Listede gösterilen modeller'));
    host.appendChild(supportStatCard('🛠️', String(functions), 'Servis İşlemi', 'Adım adım yönlendirmeli'));
    host.appendChild(supportStatCard('🛡️', 'Önce Oku', 'Güvenli Kullanım', 'Yedek almadan yazma yok'));
  }
  function renderSupportCategories(data) {
    var host = $('supportCategories'); if (!host) return;
    clear(host);
    arr(data && data.categories).forEach(function (cat) {
      cat = cat || {};
      var id = cat.id || 'all';
      var active = (state.supportCategory || 'all') === id;
      host.appendChild(el('button', {
        type: 'button',
        class: 'support-cat-btn' + (active ? ' active' : ''),
        dataset: { supportCat: id },
        'aria-pressed': active ? 'true' : 'false',
        onclick: run(function () { state.supportCategory = id; renderSupportPage(); })
      }, [el('span', { 'aria-hidden': 'true', text: cat.icon || '•' }), el('span', { text: cat.label_tr || id })]));
    });
  }
  function supportJobCard(fn) {
    fn = fn || {};
    var tags = [el('span', { class: 'tag tag-teal', text: '✅ Hazır' })];
    if (fn.requires_security) tags.push(el('span', { class: 'tag tag-blue', text: '🔐 Güvenlik onayı' }));
    if (fn.recommended) tags.push(el('span', { class: 'tag tag-amber', text: '🏁 Önerilen' }));
    if (fn.category_tr) tags.push(el('span', { class: 'tag', text: (fn.category_icon ? fn.category_icon + ' ' : '') + fn.category_tr }));
    return el('div', { class: 'support-job' }, [
      el('div', { class: 'support-job-icon', 'aria-hidden': 'true', text: fn.icon || '🔧' }),
      el('div', { class: 'support-job-main' }, [
        el('div', { class: 'support-job-title-row' }, [el('span', { class: 'support-job-title', text: fn.title_tr || fn.short_title_tr || 'Servis işlemi' })].concat(tags)),
        fn.subtitle_tr ? el('div', { class: 'support-job-sub', text: fn.subtitle_tr }) : null,
        fn.note_tr ? el('div', { class: 'support-job-note', text: 'ℹ️ ' + fn.note_tr }) : null
      ])
    ]);
  }
  function supportCountMini(label, value) {
    return el('div', { class: 'support-count-mini' }, [
      el('strong', { text: fmtInt(value) }),
      el('span', { text: label })
    ]);
  }
  function renderSupportDetail(data, brand) {
    var host = $('supportDetail'); if (!host) return;
    clear(host);
    if (!brand) {
      host.appendChild(el('div', { class: 'support-empty-detail' }, [
        el('div', { class: 'support-empty-icon', 'aria-hidden': 'true', text: '👈' }),
        el('h2', { text: 'Bir araç seçin' }),
        el('p', { class: 'muted', text: 'Soldaki listeden marka seçtiğinizde o araçta yapabileceğiniz tüm işlemler ve kısa açıklamaları burada görünür.' }),
        el('div', { class: 'support-legend' }, [
          el('span', { class: 'tag tag-teal', text: '✅ Hazır işlem' }),
          el('span', { class: 'tag tag-blue', text: '🔐 Güvenlik onayı gerekir' }),
          el('span', { class: 'tag', text: '🏁 Önerilen işlem' })
        ])
      ]));
      return;
    }
    var q = supportText(state.supportQuery).trim();
    var cat = state.supportCategory || 'all';
    var allFuncs = arr(brand.functions);
    var funcs = allFuncs.filter(function (fn) { return cat === 'all' || fn.category_id === cat; });
    var queryMatchedFunction = false;
    if (q) {
      var anyFn = funcs.some(function (fn) { return supportFunctionHaystack(fn).indexOf(q) >= 0; });
      if (anyFn) {
        queryMatchedFunction = true;
        funcs = funcs.filter(function (fn) { return supportFunctionHaystack(fn).indexOf(q) >= 0; });
      }
    }
    var levelId = brand.support_level_id || 'profile';
    host.appendChild(el('div', { class: 'support-detail-head' }, [
      el('div', { class: 'support-detail-brand' }, [
        el('div', { class: 'support-detail-logo', 'aria-hidden': 'true', text: supportInitial(brand.name_tr) }),
        el('div', null, [
          el('h2', { text: brand.name_tr || brand.id || 'Araç' }),
          el('div', { class: 'small muted', text: brand.support_level_note_tr || 'Bu araç için desteklenen işlemler listelenir.' })
        ])
      ]),
      el('span', { class: 'support-level level-' + levelId, text: brand.support_level_tr || 'Destek' })
    ]));
    if (arr(brand.models).length) {
      host.appendChild(el('div', { class: 'support-detail-models' }, arr(brand.models).map(function (m) {
        return el('span', { class: 'model-chip', text: String(m) });
      })));
    }

    var funcsSection = el('div', { class: 'support-detail-section' });
    funcsSection.appendChild(el('h3', null, [
      el('span', { 'aria-hidden': 'true', text: '🛠️' }),
      el('span', { text: 'Bu Araçta Yapabilecekleriniz (' + funcs.length + ')' })
    ]));
    funcsSection.appendChild(el('p', { class: 'muted small', text: (q || cat !== 'all') ? 'Seçtiğiniz arama ve işlem türüne uygun işlemler gösteriliyor.' : 'Yeşil işaretli işlemler bu araç için hazırdır. En sık kullanılan işlemler önce listelenir.' }));
    if (!funcs.length) {
      funcsSection.appendChild(el('div', { class: 'empty-state', text: 'Bu filtre için hazır işlem bulunamadı. Aramayı temizleyip tekrar deneyin.' }));
    } else {
      var split = cat === 'all' && !queryMatchedFunction;
      var primary = funcs.filter(function (fn) { return fn.primary === true; });
      var other = funcs.filter(function (fn) { return fn.primary !== true; });
      if (split && primary.length && other.length) {
        funcsSection.appendChild(el('div', { class: 'support-jobs' }, primary.map(supportJobCard)));
        host.appendChild(funcsSection);
        var more = el('details', { class: 'support-more-jobs' }, [
          el('summary', { text: 'Diğer işlemler (' + other.length + ')' })
        ]);
        more.appendChild(el('div', { class: 'support-jobs' }, other.map(supportJobCard)));
        host.appendChild(more);
      } else {
        funcsSection.appendChild(el('div', { class: 'support-jobs' }, funcs.map(supportJobCard)));
        host.appendChild(funcsSection);
      }
    }
    var db = supportDbCounts(brand);
    if (db.available) {
      host.appendChild(el('div', { class: 'support-detail-section' }, [
        el('h3', null, [el('span', { 'aria-hidden': 'true', text: '📊' }), el('span', { text: 'Bu Araç İçin Veri Desteği' })]),
        el('p', { class: 'muted small', text: 'Veritabanında bu araç için hazır bilgi sayısı:' }),
        el('div', { class: 'support-counts-mini' }, [
          supportCountMini('Arıza Kodu', db.dtcs),
          supportCountMini('Canlı Değer', db.dids),
          supportCountMini('Beyin (ECU)', db.ecus),
          supportCountMini('Servis Reçetesi', db.routines),
          supportCountMini('Gizli Özellik', db.proxi),
          supportCountMini('Bağlantı Haritası', db.topology)
        ])
      ]));
    } else {
      host.appendChild(el('div', { class: 'support-detail-section' }, [
        el('p', { class: 'muted small', text: 'Veritabanı bağlı değil; bu araç için servis profili gösteriliyor.' })
      ]));
    }
    host.appendChild(el('div', { class: 'support-detail-section' }, [
      el('h3', null, [el('span', { 'aria-hidden': 'true', text: '✅' }), el('span', { text: 'Uygulama Öncesi 3 Altın Kural' })]),
      el('ul', { class: 'support-rules' }, [
        el('li', { text: 'Kontak açık, motor kapalı (KOEO) olsun.' }),
        el('li', { text: 'Akü voltajı en az 11.8 V olsun; tüketiciler kapalı olsun.' }),
        el('li', { text: 'Önce oku, gerekirse yedek al; sonra uygula.' })
      ]),
      el('p', { class: 'small muted', text: 'Bu sayfa sadece rehberdir; araç üzerinde işlem yapmaz. İşlemi başlatmak için Servis & Bakım ekranına geçin.' })
    ]));
    host.appendChild(el('div', { class: 'support-detail-actions' }, [
      el('button', {
        type: 'button', class: 'btn btn-primary', text: '🛠️ Bu Araç İçin Servis & Bakım’a Git',
        onclick: run(openSupportService)
      })
    ]));
  }
  function renderSupportBrandCard(b) {
    b = b || {};
    var activeCat = state.supportCategory || 'all';
    var funcs = arr(b.functions).filter(function (fn) { return activeCat === 'all' || fn.category_id === activeCat; });
    var sorted = funcs.slice().sort(function (a, c) { return (c.primary === true ? 1 : 0) - (a.primary === true ? 1 : 0); });
    var preview = sorted.slice(0, 4);
    var selected = b.id === state.supportSelected;
    var models = arr(b.models).map(function (m) { return String(m); });
    var shownModels = models.slice(0, 4);
    var name = b.name_tr || b.id || 'Marka';
    var children = [
      el('div', { class: 'support-brand-head' }, [
        el('div', { class: 'support-brand-logo', 'aria-hidden': 'true', text: supportInitial(name) }),
        el('div', { class: 'support-brand-name', text: name }),
        b.popular ? el('span', { class: 'support-brand-star', 'aria-label': 'Popüler marka', text: '★' }) : null
      ]),
      el('div', null, el('span', { class: 'support-level level-' + (b.support_level_id || 'profile'), text: b.support_level_tr || 'Destek' }))
    ];
    if (shownModels.length) {
      var modelChips = shownModels.map(function (m) { return el('span', { class: 'model-chip', text: m }); });
      if (models.length > shownModels.length) modelChips.push(el('span', { class: 'brand-more', text: '+' + (models.length - shownModels.length) + ' model' }));
      children.push(el('div', { class: 'support-brand-models' }, modelChips));
    }
    if (preview.length) {
      var jobChips = preview.map(function (fn) {
        return el('span', { class: 'support-job-chip' }, [
          el('span', { 'aria-hidden': 'true', text: fn.icon || '🔧' }),
          el('span', { text: fn.short_title_tr || fn.title_tr || fn.id || 'İşlem' })
        ]);
      });
      var moreCount = funcs.length - preview.length;
      if (moreCount > 0) jobChips.push(el('span', { class: 'support-job-chip support-job-chip-more', text: '+' + moreCount + ' işlem' }));
      children.push(el('div', { class: 'support-brand-jobs' }, jobChips));
    }
    return el('button', {
      type: 'button',
      class: 'support-brand-card' + (selected ? ' selected' : ''),
      dataset: { supportBrand: b.id || '' },
      'aria-pressed': selected ? 'true' : 'false',
      'aria-label': name + ' desteklenen işlemleri göster',
      onclick: run(function () { state.supportSelected = b.id; renderSupportPage(); })
    }, children);
  }
  function renderSupportPage() {
    var data = state.support;
    if (!data) return;
    renderSupportStats(data);
    renderSupportCategories(data);
    var q = supportText(state.supportQuery).trim();
    var cat = state.supportCategory || 'all';
    var visible = arr(data.brands).filter(function (b) { return supportBrandMatches(b, q, cat); });
    if (!state.supportSelected || !visible.some(function (b) { return b.id === state.supportSelected; })) {
      state.supportSelected = visible.length ? (visible[0].id || '') : '';
    }
    var grid = $('supportBrandGrid'); if (grid) {
      clear(grid);
      visible.forEach(function (b) { grid.appendChild(renderSupportBrandCard(b)); });
    }
    var empty = $('supportEmpty'); if (empty) empty.hidden = visible.length > 0;
    var countEl = $('supportBrandCount');
    if (countEl) countEl.textContent = visible.length + ' / ' + arr(data.brands).length + ' marka gösteriliyor';
    var summary = $('supportSummaryLine');
    if (summary) {
      var totalModels = Number((data.totals || {}).models) || 0;
      var parts = ['Toplam ' + arr(data.brands).length + ' desteklenen marka', fmtInt(totalModels) + ' araç / model', (Number((data.totals || {}).service_functions) || 0) + ' servis işlemi'];
      if (q) parts.push('Arama: “' + String(state.supportQuery).trim() + '”');
      if (cat !== 'all') {
        var catObj = arr(data.categories).find(function (c) { return c.id === cat; });
        if (catObj) parts.push('İşlem türü: ' + (catObj.icon ? catObj.icon + ' ' : '') + (catObj.label_tr || cat));
      }
      summary.textContent = parts.join(' • ');
    }
    renderSupportDetail(data, supportBrandById(state.supportSelected));
  }
  async function loadSupport(force) {
    if (state.support && !force) { renderSupportPage(); return; }
    if (state.supportLoading) return;
    state.supportLoading = true;
    var summary = $('supportSummaryLine');
    if (summary) summary.textContent = 'Destek rehberi yükleniyor…';
    try {
      var data = await U.apiGet('/api/usta/support');
      if (!data || !data.ok) {
        throw new Error((data && data.error) || 'Destek rehberi yüklenemedi.');
      }
      state.support = data;
      state.supportError = '';
      renderSupportPage();
    } catch (e) {
      state.supportError = errText(e);
      var grid = $('supportBrandGrid');
      if (grid) {
        clear(grid);
        grid.appendChild(el('div', { class: 'banner banner-danger', text: 'Destek rehberi yüklenemedi: ' + state.supportError }));
      }
      var empty = $('supportEmpty'); if (empty) empty.hidden = true;
      var detail = $('supportDetail');
      if (detail) {
        clear(detail);
        detail.appendChild(el('div', { class: 'empty-state', text: 'Destek rehberi yüklenemedi. Sunucu bağlantısını kontrol edip tekrar deneyin.' }));
      }
      if (!e || !e.isApi) handleError(e);
    } finally {
      state.supportLoading = false;
    }
  }
  function openSupportService() {
    var brand = supportBrandById(state.supportSelected);
    if (!brand) { U.toast('Önce listeden bir araç seçin.', 'warn'); return; }
    state.brand = brand.id || state.brand;
    state.preset = '';
    state.vehicle = { title_tr: brand.name_tr || brand.id || 'Araç', vin: '', brand: state.brand, model: '', year: '', fuel_tr: '' };
    resetSelectionViews();
    syncDemoActive();
    updateVehicleHeader();
    populateDoctorBrands();
    showScreen('service');
    U.toast((brand.name_tr || brand.id || 'Araç') + ' seçildi — Servis & Bakım ekranındasınız.', 'ok');
  }

  // ---------- 6) Gizli özellik & kodlama ----------
  function renderProxiBackup() {
    var host = $('proxiBackupCard'); if (!host) return;
    clear(host);
    var b = state.proxiBackup;
    if (!b || !b.ok) {
      host.appendChild(el('div', { class: 'backup-hint', text: 'Kodlama için önce “Yedek Al (SHA-256)” adımını tamamlayın. Yedek alınmadan “Aday Kodlamayı Uygula” etkinleşmez.' }));
      return;
    }
    host.appendChild(el('div', { class: 'backup-box' }, [
      el('div', { class: 'result-title', text: '🔐 PROXI Yedeği Alındı — ' + brandName(b.brand || state.brand) }),
      el('div', { text: b.message_tr || 'Güncel PROXI verisi SHA-256 özetiyle yedeklendi.' }),
      el('div', { class: 'kv-list' }, [
        el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Yedek dosya' }), el('span', { class: 'kv-val' }, el('code', { text: b.backup_file || '—' }))]),
        el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Yol' }), el('span', { class: 'kv-val' }, el('code', { text: b.backup_path || '—' }))]),
        el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'DID' }), el('span', { class: 'kv-val', text: b.did || '—' })]),
        el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'VIN' }), el('span', { class: 'kv-val', text: b.vin || '—' })]),
        b.current_hex ? el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Mevcut hex' }), el('span', { class: 'kv-val' }, el('code', { class: 'code-inline', text: b.current_hex }))]) : null
      ]),
      el('div', null, [el('div', { class: 'label', text: 'SHA-256 Özeti' }), el('code', { class: 'hash', text: b.backup_sha256 || '—' })])
    ]));
  }
  function updateProxiApplyButton() {
    var btn = $('btnProxiApply'); if (!btn) return;
    var ready = !!(state.proxiBackup && state.proxiBackup.ok);
    btn.disabled = !ready;
    btn.title = ready ? 'Aday kodlamayı uygula (ön kontrol sihirbazı açılır)' : 'Önce Yedek Al (SHA-256) adımını tamamlayın';
  }
  function renderProxi(data) {
    var host = $('proxiResults'); if (!host) return;
    clear(host);
    if (!data || !data.ok) {
      host.appendChild(el('div', { class: 'banner banner-danger', text: 'PROXI satırları alınamadı: ' + ((data && data.error) || 'Bilinmeyen hata') }));
      return;
    }
    var rows = arr(data.rows);
    host.appendChild(el('div', { class: 'row wrap between' }, [
      el('span', { class: 'small muted', text: (data.brand && data.brand.name_tr ? data.brand.name_tr : brandName(state.brand)) + ' • ' + (data.count !== undefined ? data.count : rows.length) + ' / ' + (data.total !== undefined ? data.total : rows.length) + ' satır' + (data.q ? ' • Arama: “' + data.q + '”' : '') }),
      el('span', { class: 'tag', text: 'vehicle_verified:false aday veri' })
    ]));
    if (!rows.length) { host.appendChild(el('div', { class: 'empty-state', text: 'Bu marka/arama için PROXI / variant satırı bulunamadı.' })); return; }
    rows.forEach(function (r) {
      r = r || {};
      var head = el('div', { class: 'proxi-head' }, [
        el('span', { class: 'proxi-feature', text: r.feature || r.identifier || 'PROXI satırı' }),
        r.identifier ? el('span', { class: 'code-inline', text: r.identifier }) : null,
        r.kind ? el('span', { class: 'tag tag-purple', text: r.kind }) : null,
        r.brand ? el('span', { class: 'tag', text: r.brand }) : null,
        r.platform ? el('span', { class: 'tag', text: r.platform }) : null
      ]);
      var metaParts = [];
      if (r.byte_index !== undefined && r.byte_index !== null) metaParts.push('Byte: ' + r.byte_index);
      if (r.bit_mask !== undefined && r.bit_mask !== null && r.bit_mask !== '') metaParts.push('Bit mask: ' + r.bit_mask);
      metaParts.push('Kaynak: ' + (r.source || '—'));
      metaParts.push('Güven: ' + (r.confidence !== undefined && r.confidence !== null ? r.confidence : '—'));
      metaParts.push('vehicle_verified:false');
      var children = [head, el('div', { class: 'proxi-meta' }, metaParts.map(function (m) { return el('span', { text: m }); }))];
      if (r.values_json !== undefined && r.values_json !== null && r.values_json !== '') {
        children.push(el('pre', { class: 'code-block proxi-values', text: U.formatMaybeJson(r.values_json) }));
      }
      if (r.notes) children.push(el('div', { class: 'proxi-notes', text: r.notes }));
      host.appendChild(el('div', { class: 'proxi-row' }, children));
    });
  }
  async function loadProxi(qOverride) {
    var input = $('proxiSearch');
    if (qOverride !== undefined) { state.proxiQuery = String(qOverride); if (input) input.value = state.proxiQuery; }
    else if (input && input.value.trim() !== state.proxiQuery) state.proxiQuery = input.value.trim();
    var host = $('proxiResults'); if (!host) return;
    if (!state.brand) { clear(host); host.appendChild(el('div', { class: 'empty-state', text: 'Önce Marka & Model ekranından bir marka seçin.' })); return; }
    var brand = state.brand;
    clear(host); host.appendChild(el('div', { class: 'muted small', text: 'PROXI / variant satırları yükleniyor…' }));
    var seq = ++state.proxiSeq;
    try {
      var data = await U.apiGet('/api/usta/proxi?' + qs({ brand: brand, q: state.proxiQuery || '', limit: 50 }));
      if (seq !== state.proxiSeq) return;
      state.proxi = data;
      state.proxiLoadedFor = selectionKey();
      renderProxi(data);
    } catch (e) {
      if (seq !== state.proxiSeq) return;
      clear(host); host.appendChild(el('div', { class: 'banner banner-danger', text: 'PROXI verisi alınamadı: ' + errText(e) }));
      if (!e || !e.isApi) throw e;
    }
  }
  async function proxiBackup() {
    if (!state.brand && !state.preset) { U.toast('Önce marka seçin.', 'warn'); return; }
    var btn = $('btnProxiBackup'); if (btn) btn.disabled = true;
    try {
      var data = await U.apiPost('/api/usta/proxi/backup', selectionBody());
      if (!data || !data.ok) { U.toast((data && data.error) || 'PROXI yedeği alınamadı.', 'err'); return; }
      state.proxiBackup = data;
      U.logRaw('proxi-backup', { brand: data.brand, did: data.did, current_hex: data.current_hex, vin: data.vin, backup_file: data.backup_file, backup_sha256: data.backup_sha256 });
      renderProxiBackup(); updateProxiApplyButton();
      U.toast('PROXI yedeği alındı — SHA-256: ' + String(data.backup_sha256 || '').slice(0, 12) + '…', 'ok');
    } catch (e) {
      if (!e || !e.isApi) throw e;
      U.toast(errText(e), 'err');
    } finally { if (btn) btn.disabled = false; }
  }
  function openProxiApplyModal() {
    var backup = state.proxiBackup;
    if (!backup || !backup.ok) { U.toast('Önce “Yedek Al (SHA-256)” adımını tamamlayın.', 'warn'); return; }
    var modal = U.openModal({ title: '🧩 Aday Kodlamayı Uygula — PROXI / Variant', wide: true });
    if (!modal) return;
    var body = modal.body;
    var st = { c1: false, c2: false, c3: false, busy: false, done: false, result: null, hex: '01' };
    var refs = { hex: null, err: null, submit: null, check2: null };

    function voltage() { return currentVoltage(); }
    function validHex() { return /^[0-9a-fA-F]+$/.test(st.hex) && st.hex.length % 2 === 0; }
    function ready() { return !!(st.c1 && st.c2 && st.c3 && validHex() && voltage() >= 11.8); }
    function sync() {
      if (refs.err) refs.err.textContent = st.hex && !validHex() ? 'Geçersiz hex: yalnızca 0-9 ve a-f karakterleri, çift uzunlukta olmalı (örn. 01, A4B2).' : '';
      if (refs.submit) refs.submit.disabled = !ready() || st.busy;
    }
    function checkCard(id, checked, text, disabled, onChange) {
      var input = el('input', { type: 'checkbox', id: id });
      input.checked = !!checked; if (disabled) input.disabled = true;
      input.addEventListener('change', function () { onChange(!!input.checked); sync(); });
      return el('label', { class: 'check-card' + (disabled ? ' disabled' : ''), for: id }, [input, el('span', { text: text })]);
    }
    function renderForm() {
      clear(body);
      body.appendChild(el('div', { class: 'backup-box' }, [
        el('div', { class: 'small muted', text: 'Yedek dosyası' }),
        el('code', { class: 'hash', text: (backup.backup_file || '—') + '\nSHA-256: ' + (backup.backup_sha256 || '—') }),
        el('div', { class: 'small muted', text: 'DID: ' + (backup.did || '—') + ' • VIN: ' + (backup.vin || '—') + (backup.current_hex ? ' • Mevcut hex: ' + backup.current_hex : '') })
      ]));
      body.appendChild(el('div', { class: 'banner banner-warn' }, [
        el('strong', { text: '⚠️ Önce yedek alındı — şimdi aday kodlama:' }),
        el('span', { text: 'vehicle_verified:false aday veri. Gerçek Salt Okunur modda sunucu bu işlemi güvenlik gereği engeller.' })
      ]));
      var v = voltage(); var low = v < 11.8;
      body.appendChild(el('div', { class: 'wizard-step' }, [
        el('h3', { text: 'Ön Kontroller' }),
        checkCard('proxiC1', st.c1, 'Kontak açık ve motor kapalı (KOEO). El freni çekili, vites P/N konumunda.', false, function (val) { st.c1 = val; }),
        low
          ? el('div', { class: 'banner banner-danger', text: '⛔ Akü voltajı ' + fmtNum(v, 1) + ' V — 11.8 V altında. Kodlama başlatılamaz.' })
          : checkCard('proxiC2', st.c2, 'Akü voltajı ' + fmtNum(v, 1) + ' V (≥ 11.8 V) — onaylıyorum.', false, function (val) { st.c2 = val; }),
        low ? checkCard('proxiC2', false, 'Akü voltajı 11.8 V üzerinde olmalı — şu an ' + fmtNum(v, 1) + ' V.', true, function () {}) : null,
        checkCard('proxiC3', st.c3, 'vehicle_verified:false aday veriyi anladım; yedek aldım ve riski kabul ediyorum.', false, function (val) { st.c3 = val; })
      ]));
      var hexInput = el('input', { class: 'input code', id: 'proxiHex', type: 'text', value: st.hex, placeholder: '01', autocomplete: 'off', spellcheck: 'false', 'aria-label': 'Uygulanacak veri (hex)' });
      hexInput.addEventListener('input', function () { st.hex = hexInput.value.trim(); sync(); });
      refs.hex = hexInput;
      body.appendChild(el('div', { class: 'form-block' }, [
        el('label', { class: 'label', for: 'proxiHex', text: 'Uygulanacak veri (data_hex) — varsayılan 01' }),
        hexInput,
        (refs.err = el('div', { class: 'small', style: { color: '#ffb3b3' }, 'aria-live': 'polite' }))
      ]));
      refs.submit = el('button', { type: 'button', class: 'btn btn-danger', text: '🧩 Aday Kodlamayı Uygula', onclick: run(submit) });
      body.appendChild(el('div', { class: 'wizard-nav' }, [
        el('button', { type: 'button', class: 'btn btn-ghost', text: 'Vazgeç', onclick: function () { U.closeModal(); } }),
        refs.submit
      ]));
      sync();
    }
    function renderOutcome() {
      clear(body);
      var data = st.result || {};
      var host = $('proxiApplyResult');
      if (data.ok) {
        var box = el('div', { class: 'result-box ok' }, [
          el('div', { class: 'result-title', text: '✅ Aday kodlama uygulandı' }),
          el('div', { text: data.message_tr || 'Kodlama isteği sunucu tarafından uygulandı.' }),
          el('div', { class: 'kv-list' }, [
            el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'DID' }), el('span', { class: 'kv-val', text: data.did || backup.did || '—' })]),
            el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Yedek dosya' }), el('span', { class: 'kv-val' }, el('code', { text: data.backup_file || backup.backup_file || '—' }))]),
            el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'SHA-256' }), el('span', { class: 'kv-val' }, el('code', { text: data.backup_sha256 || backup.backup_sha256 || '—' }))])
          ]),
          data.result !== undefined ? el('details', { class: 'tech' }, [el('summary', { text: 'Teknik detay' }), el('div', { class: 'tech-body' }, el('pre', { class: 'code-block', text: pretty(data.result) }))]) : null
        ]);
        body.appendChild(box);
        if (host) { clear(host); host.appendChild(box.cloneNode(true)); }
      } else {
        var blocked = !!data.blocked;
        var fail = el('div', { class: 'result-box ' + (blocked ? 'warn' : 'err') }, [
          el('div', { class: 'result-title', text: blocked ? '🔒 Güvenlik modu kodlamayı engelledi' : '⛔ Kodlama uygulanamadı' }),
          el('div', { text: data.error || 'Bilinmeyen hata.' }),
          blocked ? el('div', { class: 'small', text: 'Salt Okunur / güvenlik modu yazma işlemine izin vermiyor. Yedek dosyanız korunuyor. Sunucu modu: ' + state.modeLabel + '.' }) : null
        ]);
        body.appendChild(fail);
        if (host) { clear(host); host.appendChild(fail.cloneNode(true)); }
      }
      body.appendChild(el('div', { class: 'row wrap' }, [
        el('button', { type: 'button', class: 'btn btn-primary', text: 'Kapat', onclick: function () { U.closeModal(); } }),
        !data.ok ? el('button', { type: 'button', class: 'btn', text: '↺ Formu Tekrar Aç', onclick: function () { st.done = false; st.result = null; st.c1 = false; st.c2 = false; st.c3 = false; st.hex = '01'; renderForm(); } }) : null
      ]));
    }
    async function submit() {
      if (st.busy || !ready()) return;
      st.busy = true; sync();
      if (refs.submit) refs.submit.textContent = '⏳ Uygulanıyor...';
      try {
        var payload = selectionBody({
          backup_file: backup.backup_file, backup_sha256: backup.backup_sha256, data_hex: st.hex, onay: true,
          preflight: { kontak_acik: true, motor_kapali: true, aku_voltaji: Number(voltage().toFixed(1)), aday_onay: true }
        });
        var data = await U.apiPost('/api/usta/proxi/apply', payload);
        U.logRaw('proxi-apply', data && data.ok ? (data.result !== undefined ? data.result : { ok: true, did: data.did, applied: data.applied }) : { ok: false, blocked: !!data.blocked, error: data.error });
        st.result = data; st.done = true;
      } catch (e) {
        if (isAbort(e)) { st.busy = false; return; }
        if (e && e.isApi) {
          var d = e.data || {};
          st.result = { ok: false, error: errText(e), blocked: !!d.blocked };
          st.done = true;
        } else { st.busy = false; throw e; }
      }
      st.busy = false;
      renderOutcome();
      if (st.result && st.result.ok) U.toast('Aday kodlama uygulandı.', 'ok'); else U.toast((st.result && st.result.error) || 'Kodlama uygulanamadı.', 'warn');
    }
    renderForm();
  }

  // ---------- 7) Araçlar & Doctor ----------
  async function runSniffDemo() {
    var btn = $('btnSniffDemo'); if (btn) btn.disabled = true;
    var host = $('sniffResults');
    if (host) { clear(host); host.appendChild(el('div', { class: 'muted small', text: 'Demo yakalama dinleniyor ve dersler çıkarılıyor…' })); }
    try {
      var data = await U.apiPost('/api/usta/sniff/learn', { demo: true, tool: 'delphi_ds150e', label: 'usta-demo' });
      U.logRaw('sniff-learn', data && data.result !== undefined ? data.result : data);
      renderSniffResult(data);
    } catch (e) {
      if (host) { clear(host); host.appendChild(el('div', { class: 'live-read-err', text: 'Sniff-learn hatası: ' + errText(e) })); }
      if (!e || !e.isApi) throw e;
    } finally { if (btn) btn.disabled = false; }
  }
  async function runSniffReplay() {
    var area = $('sniffCandump');
    var text = area ? area.value.trim() : '';
    if (!text) { U.toast('Önce candump metnini yapıştırın veya demo yakalamayı kullanın.', 'warn'); return; }
    var btn = $('btnSniffReplay'); if (btn) btn.disabled = true;
    var host = $('sniffResults');
    if (host) { clear(host); host.appendChild(el('div', { class: 'muted small', text: 'Candump replay edilerek öğreniliyor (pasif)…' })); }
    try {
      var data = await U.apiPost('/api/usta/sniff/learn', { candump: text });
      U.logRaw('sniff-learn-replay', data && data.result !== undefined ? data.result : data);
      renderSniffResult(data);
    } catch (e) {
      if (host) { clear(host); host.appendChild(el('div', { class: 'live-read-err', text: 'Replay hatası: ' + errText(e) })); }
      if (!e || !e.isApi) throw e;
    } finally { if (btn) btn.disabled = false; }
  }
  function renderSniffResult(data) {
    var host = $('sniffResults'); if (!host) return;
    clear(host);
    if (!data || !data.ok) {
      host.appendChild(el('div', { class: 'banner banner-danger', text: 'Sniff-learn başarısız: ' + ((data && data.error) || 'Bilinmeyen hata') }));
      return;
    }
    var cards = arr(data.lesson_cards);
    host.appendChild(el('div', { class: 'row wrap' }, [
      el('span', { class: 'tag tag-teal', text: 'Zero-TX' }),
      el('span', { class: 'tag tag-teal', text: 'Listen-Only' }),
      el('span', { class: 'tag', text: data.demo ? 'Demo Yakalama' : 'Candump Replay' }),
      el('span', { class: 'tag', text: 'Mod: ' + state.modeLabel })
    ]));
    if (data.summary_tr) host.appendChild(el('p', { text: data.summary_tr }));
    if (cards.length) {
      host.appendChild(el('div', { class: 'lesson-grid' }, cards.map(function (c) {
        c = c || {};
        return el('div', { class: 'lesson-card' }, [
          el('div', { class: 'lesson-title', text: c.title_tr || 'Ders' }),
          el('div', { class: 'lesson-value', text: c.value_tr !== undefined ? String(c.value_tr) : '—' })
        ]);
      })));
    } else {
      host.appendChild(el('div', { class: 'empty-state', text: 'Ders kartı döndürülmedi.' }));
    }
    host.appendChild(el('div', { class: 'small muted', text: 'Zero-TX / listen-only / pasif öğrenme — vehicle_verified:false. Ham sonuç Uzman / Ham Veri panelinde.' }));
    if (data.result !== undefined) {
      host.appendChild(el('details', { class: 'tech' }, [
        el('summary', { text: 'Teknik detay (sniff-learn sonucu)' }),
        el('div', { class: 'tech-body' }, el('pre', { class: 'code-block', text: pretty(data.result) }))
      ]));
    }
    host.appendChild(el('div', { class: 'row wrap' }, [
      el('button', { type: 'button', class: 'btn btn-small btn-ghost', text: '🧰 Ham sonucu Uzman panelinde gör', onclick: U.openExpert })
    ]));
  }
  function populateDoctorBrands() {
    var sel = $('doctorBrand'); if (!sel) return;
    clear(sel);
    if (!state.brands.length) { sel.appendChild(el('option', { value: state.brand || '', text: brandName(state.brand) })); return; }
    state.brands.slice().sort(function (a, b) { return String(a.name_tr || a.id).localeCompare(String(b.name_tr || b.id), 'tr'); }).forEach(function (b) {
      sel.appendChild(el('option', { value: b.id, text: b.name_tr || b.id }));
    });
    syncDoctorBrand();
  }
  function syncDoctorBrand() {
    var sel = $('doctorBrand'); if (!sel) return;
    if (state.brand) {
      var has = Array.prototype.some.call(sel.options || [], function (o) { return o.value === state.brand; });
      if (has) sel.value = state.brand;
    }
  }
  function portListBlock(title, list) {
    var items = arr(list);
    return el('div', { class: 'kv-row' }, [
      el('span', { class: 'kv-key', text: title }),
      el('span', { class: 'kv-val' }, items.length ? el('ul', { class: 'detail-list', style: { margin: '0', paddingLeft: '18px' } }, items.map(function (x) { return el('li', { text: typeof x === 'string' ? x : String((x && (x.path || x.name || x.device)) || pretty(x)) }); })) : el('span', { class: 'muted', text: '— (algılanmadı)' }))
    ]);
  }
  function renderDoctor(data) {
    var host = $('doctorResults'); if (!host) return;
    clear(host);
    if (!data || !data.ok) {
      host.appendChild(el('div', { class: 'banner banner-danger', text: 'Doktor çalıştırılamadı: ' + ((data && data.error) || 'Bilinmeyen hata') }));
      return;
    }
    var adapter = data.adapter || {};
    var ports = data.ports || {};
    var guide = data.cable_guide || {};
    var gate = data.security_gate;
    var mes = data.mes || state.mes || {};
    var pc = discoveryCounts(ports);

    // 1) Adaptör & portlar
    var adapterCard = el('div', { class: 'doctor-card' }, [
      el('h3', { text: '🔌 Adaptör & Linux Portları' }),
      el('div', { class: 'row wrap' }, [
        el('span', { class: 'tag ' + (adapter.connected ? 'tag-teal' : 'tag-amber'), text: adapter.connected ? 'Bağlı' : 'Bağlı değil / Simülatör' }),
        el('span', { class: 'tag', text: adapter.label_tr || 'Adaptör' }),
        el('span', { class: 'tag', text: 'Mod: ' + state.modeLabel })
      ]),
      adapter.detail_tr ? el('div', { class: 'small muted', text: adapter.detail_tr }) : null,
      el('div', { class: 'kv-list' }, [
        el('div', { class: 'kv-row' }, [el('span', { class: 'kv-key', text: 'Platform' }), el('span', { class: 'kv-val', text: ports.platform || '—' })]),
        portListBlock('serial_by_id', ports.serial_by_id),
        portListBlock('ttyUSB', ports.tty_usb),
        portListBlock('ttyACM', ports.tty_acm),
        portListBlock('CAN', ports.can),
        portListBlock('vcan', ports.vcan)
      ]),
      ports.note_tr ? el('div', { class: 'small muted', text: ports.note_tr }) : null,
      pc.total === 0 ? el('div', { class: 'banner banner-info', text: 'Algılanan port yok — Simülatör hazır. Gerçek araç için USB/CAN adaptörü takın.' }) : null
    ]);
    host.appendChild(adapterCard);

    // 2) SGW / SFD güvenlik kapısı
    if (gate) {
      var ev = arr(gate.evidence);
      host.appendChild(el('div', { class: 'doctor-card gate-card' + (gate.gate ? '' : ' ok') }, [
        el('h3', { text: '🔐 Güvenlik Kapısı — ' + (gate.label_tr || gate.gate || 'SGW / SFD') }),
        gate.gate ? el('div', { class: 'small muted', text: 'Kapı: ' + gate.gate }) : null,
        gate.advice_tr ? el('div', { text: gate.advice_tr }) : null,
        ev.length ? el('div', null, [el('h4', { text: 'Kanıtlar' }), el('ul', { class: 'evidence-list' }, ev.map(function (x) { return el('li', { text: typeof x === 'string' ? x : pretty(x) }); }))]) : null
      ]));
    } else {
      host.appendChild(el('div', { class: 'doctor-card' }, [el('h3', { text: '🔐 Güvenlik Kapısı (SGW / SFD)' }), el('div', { class: 'small muted', text: 'Bu marka için SGW/SFD güvenlik kapısı raporlanmadı.' })]));
    }

    // 3) Kablo rehberi
    var guideCard = el('div', { class: 'doctor-card' }, [el('h3', { text: '🧵 Kablo Rehberi' })]);
    if (guide.summary_tr) guideCard.appendChild(el('p', { text: guide.summary_tr }));
    var gCables = arr(guide.cables);
    if (gCables.length) guideCard.appendChild(el('div', { class: 'cable-grid' }, gCables.map(function (c) { return cableCard(c); })));
    var steps = arr(guide.steps);
    if (steps.length) {
      guideCard.appendChild(el('h4', { text: 'Adımlar' }));
      guideCard.appendChild(el('ol', { class: 'step-list' }, steps.map(function (s) {
        return el('li', { text: typeof s === 'string' ? s : String((s && (s.text_tr || s.text || s.title_tr || s.step)) || pretty(s)) });
      })));
    }
    var warns = arr(guide.warnings);
    if (warns.length) {
      guideCard.appendChild(el('div', { class: 'banner banner-warn' }, [
        el('strong', { text: '⚠️ Uyarılar: ' }),
        el('span', { text: warns.map(function (w) { return typeof w === 'string' ? w : pretty(w); }).join(' • ') })
      ]));
    }
    if (!guide.summary_tr && !gCables.length && !steps.length && !warns.length) guideCard.appendChild(el('div', { class: 'small muted', text: 'Kablo rehberi bilgisi döndürülmedi.' }));
    host.appendChild(guideCard);

    // 4) MES A1-A6 renkleri
    var mesCables = arr(mes.cables);
    var mesCard = el('div', { class: 'doctor-card' }, [
      el('h3', { text: '🎨 ' + (mes.title_tr || 'MES A1-A6 Kablo Renkleri') }),
      mes.summary_tr ? el('p', { class: 'muted small', text: mes.summary_tr }) : null
    ]);
    if (mes.warning_tr) mesCard.appendChild(el('div', { class: 'banner banner-warn', text: '⚠️ ' + mes.warning_tr }));
    if (mesCables.length) mesCard.appendChild(el('div', { class: 'cable-grid' }, mesCables.map(function (c) { return cableCard(c); })));
    else mesCard.appendChild(el('div', { class: 'small muted', text: 'MES kablo renk listesi yok.' }));
    host.appendChild(mesCard);

    if (data.message_tr) host.appendChild(el('div', { class: 'small muted', text: '🩺 ' + data.message_tr + ' • Salt okunur teşhis — araç üzerinde değişiklik yapılmaz • vehicle_verified:false' }));
  }
  async function runDoctor() {
    var sel = $('doctorBrand');
    var brand = (sel && sel.value) || state.brand;
    if (!brand) { U.toast('Doktor için bir marka seçin.', 'warn'); return; }
    var btn = $('btnDoctor'); if (btn) btn.disabled = true;
    var host = $('doctorResults');
    if (host) { clear(host); host.appendChild(el('div', { class: 'muted small', text: 'Kablo / cihaz doktoru çalışıyor (salt okunur)…' })); }
    try {
      var data = await U.apiGet('/api/usta/doctor?' + qs({ brand: brand }));
      U.logRaw('doctor', { brand: data.brand, profile: data.profile, security_gate: data.security_gate, adapter: data.adapter, message_tr: data.message_tr });
      if (!data || !data.ok) {
        if (host) { clear(host); host.appendChild(el('div', { class: 'banner banner-danger', text: 'Doktor çalıştırılamadı: ' + ((data && data.error) || 'Bilinmeyen hata') })); }
        return;
      }
      state.doctor = data;
      renderDoctor(data);
    } catch (e) {
      if (host) { clear(host); host.appendChild(el('div', { class: 'banner banner-danger', text: 'Doktor çalıştırılamadı: ' + errText(e) })); }
      if (!e || !e.isApi) throw e;
    } finally { if (btn) btn.disabled = false; }
  }

  // ---------- Uzman / Ham Veri ----------
  function renderExpert() {
    if (!U.isExpertOpen()) return;
    var logEl = $('expertLog'), rawEl = $('expertRaw');
    if (logEl) {
      if (!U.apiLog.length) logEl.textContent = 'Henüz kayıt yok.';
      else {
        var chunks = [];
        U.apiLog.slice().reverse().forEach(function (en) {
          var body = typeof en.body === 'string' ? en.body : pretty(en.body);
          if (body && body.length > 7000) body = body.slice(0, 7000) + '\n… (kısaltıldı)';
          chunks.push('[' + en.time + '] ' + en.method + ' ' + en.path + ' → HTTP ' + en.status + '\n' + body);
        });
        logEl.textContent = chunks.join('\n\n');
      }
    }
    if (rawEl) {
      if (!U.rawLog.length) rawEl.textContent = 'Henüz ham veri yok.';
      else {
        var rc = [];
        U.rawLog.slice(-12).reverse().forEach(function (en) {
          var body = typeof en.data === 'string' ? en.data : pretty(en.data);
          if (body && body.length > 6000) body = body.slice(0, 6000) + '\n… (kısaltıldı)';
          rc.push('[' + en.time + '] ' + en.label + '\n' + body);
        });
        rawEl.textContent = rc.join('\n\n');
      }
    }
  }
  var ftsSeq = 0;
  async function expertSearch() {
    var input = $('expertSearchInput'); var q = input ? input.value.trim() : '';
    var host = $('expertSearchResults'); if (!host) return;
    if (!q) { clear(host); host.appendChild(el('div', { class: 'small muted', text: 'Aramak için bir kelime yazın (örn. P0300, PROXI, motor).' })); return; }
    var seq = ++ftsSeq;
    clear(host); host.appendChild(el('div', { class: 'small muted', text: 'FTS5 aranıyor…' }));
    try {
      var data = await U.apiGet('/api/unified/search?' + qs({ q: q, limit: 10 }));
      if (seq !== ftsSeq) return;
      clear(host);
      if (!data || !data.ok) { host.appendChild(el('div', { class: 'live-read-hint', text: (data && data.error) || 'Arama başarısız.' })); return; }
      var results = arr(data.results);
      host.appendChild(el('div', { class: 'small muted', text: 'FTS5 • ' + (data.count !== undefined ? data.count : results.length) + ' sonuç • vehicle_verified:false' }));
      if (!results.length) { host.appendChild(el('div', { class: 'empty-state', text: 'Sonuç bulunamadı.' })); return; }
      results.forEach(function (r) {
        r = r || {};
        host.appendChild(el('div', { class: 'fts-result' }, [
          el('div', { class: 'fts-head' }, [
            el('span', { class: 'tag tag-blue', text: r.kind || 'kayıt' }),
            el('span', { class: 'fts-title', text: r.title_tr || r.title || r.identifier || '—' }),
            r.brand ? el('span', { class: 'tag', text: r.brand }) : null
          ]),
          r.identifier ? el('div', { class: 'raw-small', text: r.identifier }) : null,
          (r.description_tr || r.description) ? el('div', { class: 'fts-desc', text: r.description_tr || r.description }) : null,
          el('div', { class: 'fts-meta' }, [
            el('span', { text: 'Kaynak: ' + (r.source || '—') }),
            el('span', { text: 'Güven: ' + (r.confidence !== undefined && r.confidence !== null ? r.confidence : '—') }),
            el('span', { text: 'vehicle_verified:' + String(r.vehicle_verified === true) })
          ])
        ]));
      });
    } catch (e) {
      if (seq !== ftsSeq) return;
      clear(host); host.appendChild(el('div', { class: 'live-read-err', text: 'FTS5 arama hatası: ' + errText(e) }));
      if (!e || !e.isApi) throw e;
    }
  }

  // ---------- Navigasyon & olay bağlama ----------
  var SCREENS = ['scan', 'support', 'dtc', 'service', 'live', 'brands', 'coding', 'tools'];
  function showScreen(name) {
    if (SCREENS.indexOf(name) < 0) name = 'scan';
    var prev = state.screen;
    state.screen = name;
    document.querySelectorAll('.screen').forEach(function (sec) { sec.hidden = sec.dataset.screenPanel !== name; });
    document.querySelectorAll('#navTabs .nav-tab').forEach(function (tab) {
      var on = tab.dataset.screen === name;
      tab.classList.toggle('active', on);
      tab.setAttribute('aria-selected', on ? 'true' : 'false');
    });
    if (prev === 'live' && name !== 'live') stopLivePolling();
    if (name === 'live') { if (state.live.chart) state.live.chart.resize(); startLivePolling(); }
    if (name === 'support' && !state.support && !state.supportLoading) loadSupport().catch(handleError);
    if (name === 'coding' && state.proxiLoadedFor !== selectionKey()) loadProxi().catch(handleError);
    if (name === 'tools') syncDoctorBrand();
    try { window.scrollTo(0, 0); } catch (_) {}
  }
  function bindStaticEvents() {
    document.querySelectorAll('#navTabs .nav-tab').forEach(function (btn) {
      btn.addEventListener('click', run(function () { showScreen(btn.dataset.screen); }));
    });
    bindClick('btnAutoScan', runScan);
    bindClick('btnReport', createReport);
    bindClick('btnReadDtcs', loadDtcs);
    bindClick('btnDtcBackup', startDtcBackup);
    bindClick('btnSniffDemo', runSniffDemo);
    bindClick('btnSniffReplay', runSniffReplay);
    bindClick('btnDoctor', runDoctor);
    bindClick('btnExpert', U.openExpert);
    bindClick('btnExpertClose', U.closeExpert);
    bindClick('btnExpertClear', function () { U.clearLogs(); renderExpert(); });
    bindClick('expertSearchBtn', expertSearch);
    bindEnter('expertSearchInput', expertSearch);
    bindClick('btnMesInfo', openMesModal);
    bindClick('btnAdapterDetail', function () {
      var panel = $('adapterDetail'), btn = $('btnAdapterDetail');
      if (!panel) return;
      panel.hidden = !panel.hidden;
      if (btn) btn.setAttribute('aria-expanded', panel.hidden ? 'false' : 'true');
    });
    bindClick('btnLiveSearch', function () { return searchLive(); });
    bindEnter('liveSearchInput', function () { return searchLive(); });
    document.querySelectorAll('#liveQuickChips [data-live-q]').forEach(function (chip) {
      chip.addEventListener('click', run(function () { return searchLive(chip.dataset.liveQ); }));
    });
    bindClick('btnRecToggle', toggleRecording);
    bindClick('btnCsv', downloadCsv);
    bindClick('btnLiveRefresh', function () { return pollLiveOnce(); });
    bindClick('btnProxiSearch', function () { return loadProxi(); });
    bindEnter('proxiSearch', function () { return loadProxi(); });
    bindClick('btnProxiBackup', proxiBackup);
    bindClick('btnProxiApply', openProxiApplyModal);
    var bf = $('brandFilter');
    if (bf) bf.addEventListener('input', function () { renderBrandTiles(bf.value); });
    var sf = $('supportSearch');
    if (sf) sf.addEventListener('input', function () {
      state.supportQuery = sf.value || '';
      if (state.support) renderSupportPage();
    });
    bindClick('btnSupportClear', function () {
      state.supportQuery = ''; state.supportCategory = 'all';
      if (sf) sf.value = '';
      if (state.support) renderSupportPage();
    });
    var logHandler = function () { if (U.isExpertOpen()) renderExpert(); };
    U.onLogChange(logHandler);
    U.onExpertRender(renderExpert);
  }

  // ---------- Başlatma ----------
  async function init() {
    try {
      bindStaticEvents();
      initGauges();
      initChart();
      state.mode = CFG.mode || ''; state.modeLabel = CFG.modeLabel || MODE_LABELS[state.mode] || 'Salt Okunur';
      applySafetyMode(state.mode, state.modeLabel);
      txt('ustaVersion', CFG.version ? 'v' + CFG.version : '');
      updateAdapterHeader();
      updateVehicleHeader();
      renderTelemetryHeader();
      renderServiceGrid();
      renderDemoStrips();
      renderProxiBackup(); updateProxiApplyButton();
      await loadBootstrap();
    } catch (e) {
      U.recordError('Başlatma: ' + errText(e));
      U.toast('Başlatma hatası: ' + errText(e), 'err');
    } finally {
      state.booted = true;
      try { document.body.dataset.ustaReady = '1'; } catch (_) {}
      window.__USTA_BOOTED = true;
    }
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', function () { void init(); });
  else void init();
})();
