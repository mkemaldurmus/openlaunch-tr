/* OpenLaunch Usta — charts.js: bağımlılıksız, canvas tabanlı çok kanallı zaman grafiği (rAF döngüsü yok). */
(function () {
  'use strict';

  var FONT = '12px system-ui, -apple-system, "Segoe UI", Roboto, Arial, sans-serif';
  var AXIS_COLOR = '#8b9cb0';
  var GRID_COLOR = 'rgba(255,255,255,0.07)';

  function isNum(v) { return typeof v === 'number' && isFinite(v); }

  function createLineChart(canvas, options) {
    if (!canvas || typeof canvas.getContext !== 'function') return null;
    options = options || {};
    var ctx = canvas.getContext('2d');
    var windowMs = Number(options.windowMs) > 0 ? Number(options.windowMs) : 60000;
    var emptyText = options.emptyText || 'Veri bekleniyor…';
    var channels = [];
    var byKey = {};
    var latestT = 0;
    var destroyed = false;

    function addChannel(def) {
      if (!def || !def.key) return;
      var ch = {
        key: def.key,
        label: def.label || def.key,
        unit: def.unit || '',
        color: def.color || '#22d3a6',
        range: Array.isArray(def.range) && def.range.length === 2 ? def.range : null,
        visible: def.visible !== false,
        points: []
      };
      channels.push(ch);
      byKey[ch.key] = ch;
    }
    (options.channels || []).forEach(addChannel);

    function resize() {
      if (destroyed) return;
      var rect = canvas.getBoundingClientRect();
      var cssW = Math.max(0, Math.round(rect.width || canvas.clientWidth || 0));
      var cssH = Math.max(0, Math.round(rect.height || canvas.clientHeight || 0));
      var dpr = Math.min(3, Math.max(1, window.devicePixelRatio || 1));
      if (cssW <= 0 || cssH <= 0) return;
      var pw = Math.round(cssW * dpr);
      var ph = Math.round(cssH * dpr);
      if (canvas.width !== pw || canvas.height !== ph) { canvas.width = pw; canvas.height = ph; }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      draw(cssW, cssH);
    }

    function draw(cssW, cssH) {
      if (destroyed) return;
      var rect = canvas.getBoundingClientRect();
      var w = cssW || Math.round(rect.width || 0);
      var h = cssH || Math.round(rect.height || 0);
      if (w <= 0 || h <= 0) return;
      ctx.clearRect(0, 0, w, h);
      var padL = 46, padR = 16, padT = 14, padB = 30;
      var plotW = Math.max(10, w - padL - padR);
      var plotH = Math.max(10, h - padT - padB);
      var x0 = padL, y0 = padT;

      ctx.lineWidth = 1;
      ctx.font = FONT;
      ctx.textBaseline = 'middle';

      // Yatay ızgara
      for (var gy = 0; gy <= 4; gy++) {
        var yy = y0 + (plotH * gy) / 4;
        ctx.strokeStyle = GRID_COLOR;
        ctx.beginPath(); ctx.moveTo(x0, yy + 0.5); ctx.lineTo(x0 + plotW, yy + 0.5); ctx.stroke();
      }

      // Zaman ekseni
      var end = latestT > 0 ? latestT : windowMs;
      var start = Math.max(0, end - windowMs);
      if (latestT <= 0) { start = 0; end = windowMs; }
      var ticks = 6;
      ctx.textAlign = 'center';
      ctx.fillStyle = AXIS_COLOR;
      for (var i = 0; i <= ticks; i++) {
        var tx = x0 + (plotW * i) / ticks;
        ctx.strokeStyle = GRID_COLOR;
        ctx.beginPath(); ctx.moveTo(tx + 0.5, y0); ctx.lineTo(tx + 0.5, y0 + plotH); ctx.stroke();
        var sec = (start + ((end - start) * i) / ticks) / 1000;
        ctx.fillText(Math.round(sec) + ' sn', Math.min(x0 + plotW - 16, Math.max(x0 + 16, tx)), y0 + plotH + 15);
      }
      ctx.textAlign = 'right';
      ctx.fillStyle = AXIS_COLOR;
      ctx.fillText('Zaman (sn)', x0 + plotW, y0 + plotH + 28);
      ctx.strokeStyle = 'rgba(255,255,255,0.16)';
      ctx.beginPath(); ctx.moveTo(x0 + 0.5, y0); ctx.lineTo(x0 + 0.5, y0 + plotH); ctx.lineTo(x0 + plotW, y0 + plotH); ctx.stroke();

      // Görünür kanal çizimleri
      var anyPoint = false;
      var span = Math.max(1, end - start);
      channels.forEach(function (ch) {
        if (!ch.visible || !ch.points.length) return;
        anyPoint = true;
        var min, max;
        if (ch.range) { min = ch.range[0]; max = ch.range[1]; }
        else {
          min = Infinity; max = -Infinity;
          ch.points.forEach(function (p) { if (p.v < min) min = p.v; if (p.v > max) max = p.v; });
          var pad = (max - min) * 0.1 || Math.abs(max) * 0.05 || 1;
          min -= pad; max += pad;
        }
        if (max <= min) max = min + 1;
        ctx.strokeStyle = ch.color;
        ctx.fillStyle = ch.color;
        ctx.lineWidth = 2.4;
        ctx.lineJoin = 'round';
        ctx.lineCap = 'round';
        ctx.beginPath();
        var started = false;
        var lastX = 0, lastY = 0;
        for (var k = 0; k < ch.points.length; k++) {
          var p = ch.points[k];
          if (p.t < start - 1000) continue;
          var px = x0 + ((Math.min(end, Math.max(start, p.t)) - start) / span) * plotW;
          var py = y0 + plotH - ((p.v - min) / (max - min)) * plotH;
          py = Math.max(y0, Math.min(y0 + plotH, py));
          if (!started) { ctx.moveTo(px, py); started = true; }
          else ctx.lineTo(px, py);
          lastX = px; lastY = py;
        }
        if (started) {
          ctx.stroke();
          ctx.beginPath(); ctx.arc(lastX, lastY, 3.6, 0, Math.PI * 2); ctx.fill();
        }
      });

      if (!anyPoint) {
        ctx.fillStyle = '#8b9cb0';
        ctx.font = '15px system-ui, -apple-system, "Segoe UI", Roboto, Arial, sans-serif';
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText(emptyText, x0 + plotW / 2, y0 + plotH / 2);
      }
    }

    function safeResize() { try { resize(); } catch (_) { /* çizim hatası UI'ı bozmasın */ } }

    function push(sample) {
      if (destroyed || !sample || typeof sample !== 'object') return;
      var t = Number(sample.t_ms);
      if (!isFinite(t) || t <= 0) t = latestT > 0 ? latestT : 0;
      if (t > latestT) latestT = t;
      var values = sample.values || {};
      channels.forEach(function (ch) {
        var v = values[ch.key];
        if (typeof v === 'string') v = parseFloat(v.replace(',', '.'));
        if (!isNum(v)) return;
        ch.points.push({ t: t, v: v });
        var cutoff = latestT - windowMs;
        while (ch.points.length && ch.points[0].t < cutoff) ch.points.shift();
      });
      // Bellek sınırı
      var maxPoints = 900;
      channels.forEach(function (ch) { if (ch.points.length > maxPoints) ch.points.splice(0, ch.points.length - maxPoints); });
      safeResize();
    }

    function clear() {
      latestT = 0;
      channels.forEach(function (ch) { ch.points = []; });
      safeResize();
    }

    function toggle(key) {
      var ch = byKey[key];
      if (!ch) return false;
      ch.visible = !ch.visible;
      safeResize();
      return ch.visible;
    }

    function setVisible(key, visible) {
      var ch = byKey[key];
      if (!ch) return;
      ch.visible = !!visible;
      safeResize();
    }

    function getChannels() {
      return channels.map(function (ch) {
        return { key: ch.key, label: ch.label, unit: ch.unit, color: ch.color, visible: ch.visible, count: ch.points.length };
      });
    }

    function destroy() {
      destroyed = true;
      window.removeEventListener('resize', safeResize);
      if (ro && ro.disconnect) { try { ro.disconnect(); } catch (_) {} }
    }

    window.addEventListener('resize', safeResize);
    var ro = null;
    if (typeof ResizeObserver !== 'undefined') {
      try { ro = new ResizeObserver(safeResize); ro.observe(canvas); } catch (_) { ro = null; }
    }
    safeResize();

    return {
      push: push,
      clear: clear,
      toggle: toggle,
      setVisible: setVisible,
      getChannels: getChannels,
      resize: safeResize,
      destroy: destroy
    };
  }

  window.UstaCharts = { createLineChart: createLineChart };
})();
