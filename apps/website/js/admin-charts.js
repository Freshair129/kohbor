// Shared by the overview and the command center: Thai time, DOM helpers and hand-written SVG charts
// (the page's CSP allows no outside libraries). A value of null means "not known" and is never drawn as zero.
window.KohborCharts = (function () {
  'use strict';
  var HR = 3600e3, DAY = 864e5, TZ = 7 * HR; // Thai time is UTC+7 all year
  var RAMP = ['#1757ac', '#2370cd', '#338ced', '#6aabf1', '#b6d5f8'];
  var lang = 'th';
  function L(th, en) { return lang === 'th' ? th : en; }
  function setLang(l) { lang = l; }
  function el(tag, a, kids) {
    var e = document.createElement(tag), k;
    if (a) for (k in a) {
      if (k === 'class') { if (a[k]) e.className = a[k]; }
      else if (k === 'text') e.textContent = a[k];
      else if (k.slice(0, 2) === 'on') { if (a[k]) e.addEventListener(k.slice(2), a[k]); }
      else if (a[k] === true) e.setAttribute(k, '');
      else if (a[k] != null && a[k] !== false) e.setAttribute(k, a[k]);
    }
    (kids || []).forEach(function (c) { if (c != null) e.appendChild(typeof c === 'string' ? document.createTextNode(c) : c); });
    return e;
  }
  function sv(tag, a) { var e = document.createElementNS('http://www.w3.org/2000/svg', tag), k; for (k in a) e.setAttribute(k, a[k]); return e; }
  function p2(n) { return (n < 10 ? '0' : '') + n; }
  function num(n) { return n == null ? '—' : Number(n).toLocaleString('en-US'); }
  function pct(a, b) { return b ? Math.round(100 * a / b) + '%' : '—'; }
  function hourStart(ms) { return Math.floor((ms + TZ) / HR) * HR - TZ; }
  function dayStart(ms) { return Math.floor((ms + TZ) / DAY) * DAY - TZ; }
  function parts(ms) { var d = new Date(ms + TZ); return { y: d.getUTCFullYear(), m: d.getUTCMonth(), d: d.getUTCDate(), h: d.getUTCHours(), min: d.getUTCMinutes(), dow: d.getUTCDay() }; }
  function dateKey(ms) { var p = parts(ms); return p.y + '-' + p2(p.m + 1) + '-' + p2(p.d); }
  function month(m) { return L(['ม.ค.', 'ก.พ.', 'มี.ค.', 'เม.ย.', 'พ.ค.', 'มิ.ย.', 'ก.ค.', 'ส.ค.', 'ก.ย.', 'ต.ค.', 'พ.ย.', 'ธ.ค.'][m], ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'][m]); }
  function dow(d) { return L(['อา.', 'จ.', 'อ.', 'พ.', 'พฤ.', 'ศ.', 'ส.'][d], ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'][d]); }
  function fDay(ms) { var p = parts(ms); return p.d + ' ' + month(p.m); }
  function fDowDay(ms) { var p = parts(ms); return dow(p.dow) + ' ' + p.d + ' ' + month(p.m); }
  function fHM(ms) { var p = parts(ms); return p2(p.h) + ':' + p2(p.min); }
  function fWhen(ms) { return ms == null || isNaN(ms) ? '—' : fDay(ms) + ' ' + fHM(ms); }
  function fSpan(h) { return p2(h) + ':00–' + p2((h + 1) % 24) + ':00'; }
  function fUtcSpan(h) { return p2((h + 17) % 24) + ':00–' + p2((h + 18) % 24) + ':00 UTC'; }
  // First index not below x in a sorted array, and the count inside [a, b).
  function lb(arr, x) { var lo = 0, hi = arr.length, mid; while (lo < hi) { mid = (lo + hi) >> 1; if (arr[mid] < x) lo = mid + 1; else hi = mid; } return lo; }
  function cnt(arr, a, b) { return lb(arr, b) - lb(arr, a); }
  function valText(p, unit, k) {
    if (p.v == null) return p.st === 'future' ? L('ยังไม่ถึง', 'Not yet') : k === 'got' ? L('— ยังไม่ได้บันทึกเวลา', '— time not recorded') : L('— ไม่มีข้อมูล', '— no data');
    return num(p.v) + ' ' + unit + (p.st === 'live' ? L(' (ยังนับไม่ครบ)', ' (still counting)') : p.st === 'partial' ? L(' (เริ่มบันทึกกลางช่วง)', ' (recording began part-way)') : '');
  }

  // ---------------------------------------------------------------- tooltip
  var clearActive = null;
  var tipEl = document.getElementById('adTip');
  function tipShow(rect, head, rows, foot) {
    var w, ht, x, y;
    tipEl.textContent = '';
    tipEl.appendChild(el('b', { text: head }));
    rows.forEach(function (r) {
      var line = el('div', { class: 'r' });
      if (r.color) { var i = el('i', { class: 'sw' }); i.style.background = r.color; line.appendChild(i); }
      line.appendChild(el('span', { text: r.name })); line.appendChild(el('strong', { text: r.value })); tipEl.appendChild(line);
    });
    if (foot) tipEl.appendChild(el('small', { text: foot }));
    tipEl.hidden = false;
    w = tipEl.offsetWidth; ht = tipEl.offsetHeight;
    x = Math.max(8, Math.min(rect.left + rect.width / 2 - w / 2, window.innerWidth - w - 8));
    y = rect.top - ht - 8; if (y < 8) y = Math.min(rect.bottom + 8, window.innerHeight - ht - 8);
    tipEl.style.left = x + 'px'; tipEl.style.top = y + 'px';
  }
  function tipHide() { tipEl.hidden = true; if (clearActive) { clearActive(); clearActive = null; } }
  document.addEventListener('pointerdown', function (e) { if (!e.target.closest || !e.target.closest('.ch-svg')) tipHide(); });
  window.addEventListener('scroll', tipHide, true);

  // ---------------------------------------------------------------- column chart
  var uid = 0;
  function nice(max) { var s = [4, 8, 12, 16, 20, 24, 32, 40, 60, 80, 100, 120, 160, 200, 240, 320, 400, 600, 800, 1000, 1200, 1600, 2000, 4000, 8000], i; for (i = 0; i < s.length; i++) if (s[i] >= max) return s[i]; return Math.ceil(max / 4000) * 4000; }
  function barPath(x, y, w, h, r) { r = Math.max(0, Math.min(r, w / 2, h)); return 'M' + x + ',' + (y + h) + 'V' + (y + r) + 'Q' + x + ',' + y + ' ' + (x + r) + ',' + y + 'H' + (x + w - r) + 'Q' + (x + w) + ',' + y + ' ' + (x + w) + ',' + (y + r) + 'V' + (y + h) + 'Z'; }
  function hatch(s, id) {
    var defs = sv('defs', {}), pat = sv('pattern', { id: id, width: 6, height: 6, patternUnits: 'userSpaceOnUse', patternTransform: 'rotate(45)' });
    pat.appendChild(sv('line', { x1: 0, y1: 0, x2: 0, y2: 6, stroke: '#57534d', 'stroke-width': 1.5 })); defs.appendChild(pat); s.appendChild(defs);
  }
  // cfg: { label, buckets: [{ label, sub, tip, foot }], series: [{ key, name, color, unit, pts: [{ v, st }] }], peak, nowAt, hourTicks }
  function columns(box, cfg) {
    box.textContent = ''; box.className = 'ch-box';
    var n = cfg.buckets.length, k = cfg.series.length, bw0 = box.clientWidth || 320, i, j, x, y, tx;
    var m = { l: 38, r: 8, t: 20, b: cfg.buckets.some(function (b) { return b.sub; }) ? 42 : 26 };
    var W = Math.max(bw0, m.l + m.r + n * (k * 3 + (k - 1) + 3)), Ht = bw0 < 520 ? 204 : 240;
    var pw = W - m.l - m.r, ph = Ht - m.t - m.b, slot = pw / n, max = 0, id = 'pt' + (++uid), base = m.t + ph;
    cfg.series.forEach(function (s) { s.pts.forEach(function (p) { if (p.v > max) max = p.v; }); });
    var top = nice(max);
    var s = sv('svg', { 'class': 'ch-svg', width: W, height: Ht, viewBox: '0 0 ' + W + ' ' + Ht, role: 'img', 'aria-label': cfg.label + L(' (ใช้ปุ่มลูกศรซ้ายขวาเพื่ออ่านทีละช่วง)', ' (left and right arrows read one period at a time)'), tabindex: '0' });
    hatch(s, id);
    for (i = 4; i >= 0; i--) {
      y = base - ph * i / 4;
      s.appendChild(sv('line', { 'class': i ? 'grid' : 'axis', x1: m.l, x2: W - m.r, y1: y, y2: y }));
      tx = sv('text', { x: m.l - 6, y: y + 4, 'text-anchor': 'end' }); tx.textContent = num(top * i / 4); s.appendChild(tx);
    }
    var hl = sv('rect', { 'class': 'hl', x: -999, y: m.t, width: slot, height: ph }); s.appendChild(hl);
    var gap = k > 1 ? (slot < 30 ? 1 : 2) : 0, pad = slot < 12 ? 2 : Math.min(10, slot * 0.24);
    var bw = Math.min(22, Math.max(1, (slot - pad - gap * (k - 1)) / k)), gw = bw * k + gap * (k - 1);
    // not-known and not-yet-reached spans are drawn, so they never read as zero
    cfg.series.forEach(function (sr, si) {
      var run = null;
      function flush() {
        if (!run) return;
        var x0 = m.l + run.a * slot, w = (run.b - run.a + 1) * slot, t2;
        if (run.st === 'unknown' && k === 1 && w >= 128) { t2 = sv('text', { 'class': 'mark', x: x0 + w / 2, y: m.t + ph / 2 + 4, 'text-anchor': 'middle' }); t2.textContent = sr.key === 'got' ? L('ยังไม่ได้บันทึกเวลา', 'Time not recorded') : L('ไม่มีข้อมูล', 'No data'); s.appendChild(t2); }
        if (run.st === 'future' && si === 0 && w >= 60) { t2 = sv('text', { x: x0 + w / 2, y: m.t + ph / 2 + 4, 'text-anchor': 'middle' }); t2.textContent = L('ยังไม่ถึง', 'Not yet'); s.appendChild(t2); }
        run = null;
      }
      sr.pts.forEach(function (p, bi) {
        var st = p.v == null ? p.st : null;
        if (st === 'unknown') s.appendChild(sv('rect', { x: k === 1 ? m.l + bi * slot : m.l + bi * slot + (slot - gw) / 2 + si * (bw + gap), y: m.t, width: k === 1 ? slot : bw, height: ph, fill: 'url(#' + id + ')', opacity: .7 }));
        if (run && run.st === st) run.b = bi; else { flush(); if (st) run = { st: st, a: bi, b: bi }; }
      });
      flush();
    });
    var peakI = -1, peakV = 0;
    if (cfg.peak) cfg.series[0].pts.forEach(function (p, bi) { if (p.v > peakV) { peakV = p.v; peakI = bi; } });
    cfg.series.forEach(function (sr, si) {
      sr.pts.forEach(function (p, bi) {
        if (!p.v) return;
        var h = Math.max(2, p.v / top * ph), bx = m.l + bi * slot + (slot - gw) / 2 + si * (bw + gap);
        s.appendChild(sv('path', { d: barPath(bx, base - h, bw, h, 4), fill: sr.color }));
        if ((n <= 7 && bw >= 14) || (cfg.peak && bi === peakI)) { tx = sv('text', { 'class': 'val', x: bx + bw / 2, y: base - h - 5, 'text-anchor': 'middle' }); tx.textContent = num(p.v); s.appendChild(tx); }
      });
    });
    var maxLen = 0; cfg.buckets.forEach(function (b) { if (b.label.length > maxLen) maxLen = b.label.length; });
    var step = Math.max(1, Math.ceil((maxLen * 6.8 + 10) / slot));
    if (cfg.hourTicks) step = [1, 2, 3, 4, 6, 12].filter(function (q) { return q >= step; })[0] || 12;
    cfg.buckets.forEach(function (b, bi) {
      if (bi % step === 0) { tx = sv('text', { x: m.l + bi * slot + slot / 2, y: base + 15, 'text-anchor': 'middle' }); tx.textContent = b.label; s.appendChild(tx); }
      if (b.sub) { tx = sv('text', { 'class': 'sub', x: Math.min(m.l + bi * slot + 1, W - m.r - b.sub.length * 6.8), y: base + 31 }); tx.textContent = b.sub; s.appendChild(tx); }
    });
    if (cfg.nowAt != null && cfg.nowAt > 0 && cfg.nowAt < 1) {
      x = m.l + pw * cfg.nowAt;
      s.appendChild(sv('line', { 'class': 'now', x1: x, x2: x, y1: m.t - 4, y2: base }));
      tx = sv('text', { 'class': 'mark', x: Math.max(m.l + 30, Math.min(x, W - m.r - 34)), y: m.t - 8, 'text-anchor': 'middle' }); tx.textContent = L('ตอนนี้ ', 'Now ') + fHM(cfg.now); s.appendChild(tx);
    }
    var hits = [], cur = -1;
    function show(bi) {
      var b = cfg.buckets[bi]; cur = bi; hl.setAttribute('x', m.l + bi * slot);
      tipShow(hits[bi].getBoundingClientRect(), b.tip, cfg.series.map(function (sr) { return { color: sr.color, name: sr.name, value: valText(sr.pts[bi], sr.unit, sr.key) }; }), b.foot);
      clearActive = function () { hl.setAttribute('x', -999); };
    }
    cfg.buckets.forEach(function (b, bi) {
      var r = sv('rect', { 'class': 'hit', x: m.l + bi * slot, y: m.t, width: slot, height: ph + 18 });
      r.addEventListener('mouseenter', function () { show(bi); }); r.addEventListener('mouseleave', tipHide); r.addEventListener('click', function () { show(bi); });
      hits.push(r); s.appendChild(r);
    });
    s.addEventListener('keydown', function (e) {
      var to = e.key === 'ArrowRight' ? Math.min(n - 1, cur + 1) : e.key === 'ArrowLeft' ? Math.max(0, cur - 1) : e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : null;
      if (e.key === 'Escape') { tipHide(); return; }
      if (to == null) return;
      e.preventDefault(); show(to);
    });
    s.addEventListener('blur', tipHide);
    box.appendChild(s);
    if (W > bw0) box.scrollLeft = W;                                     // a chart wider than a phone starts at the newest end
  }

  // ---------------------------------------------------------------- heatmap (rows x 24 hours)
  // cfg: { label, name, unit, key, rows: [{ label, cells: [{ v, st, tip, foot }] }] }
  function heat(box, cfg) {
    box.textContent = ''; box.className = 'ch-box';
    var bw0 = box.clientWidth || 320, narrow = bw0 < 560, left = narrow ? 50 : 92, right = 40, topM = 20, W = bw0;
    var cw = (W - left - right) / 24, ch = Math.max(16, Math.min(28, Math.round(cw * 0.8))), g = cw < 13 ? 1 : 2, nr = cfg.rows.length, Ht = topM + nr * ch + 6;
    var max = 0, id = 'ph' + (++uid), i, tx;
    cfg.rows.forEach(function (r) { r.cells.forEach(function (c) { if (c.v > max) max = c.v; }); });
    var s = sv('svg', { 'class': 'ch-svg', width: W, height: Ht, viewBox: '0 0 ' + W + ' ' + Ht, role: 'img', 'aria-label': cfg.label + L(' (ใช้ปุ่มลูกศรเพื่ออ่านทีละช่อง)', ' (arrow keys read one cell at a time)'), tabindex: '0' });
    hatch(s, id);
    var step = cw >= 30 ? 1 : cw >= 15 ? 3 : 6;
    for (i = 0; i < 24; i += step) { tx = sv('text', { x: left + i * cw + cw / 2, y: 12, 'text-anchor': 'middle' }); tx.textContent = p2(i); s.appendChild(tx); }
    var hits = [], pos = { r: 0, c: -1 };
    var ring = sv('rect', { 'class': 'ring', x: -999, y: 0, width: cw - g, height: ch - g, rx: 3 });
    cfg.rows.forEach(function (row, ri) {
      var y = topM + ri * ch, sum = 0, known = false;
      tx = sv('text', { 'class': 'sub', x: left - 8, y: y + ch / 2 + 4, 'text-anchor': 'end' }); tx.textContent = narrow ? row.short || row.label : row.label; s.appendChild(tx);
      hits.push([]);
      row.cells.forEach(function (c, ci) {
        var x = left + ci * cw, a = { x: x + g / 2, y: y + g / 2, width: cw - g, height: ch - g, rx: 3 };
        if (c.v != null) { known = true; sum += c.v; a.fill = c.v === 0 ? '#272625' : RAMP[Math.min(4, Math.ceil(c.v / max * 5) - 1)]; s.appendChild(sv('rect', a)); }
        else if (c.st === 'unknown') { a.fill = 'url(#' + id + ')'; a.opacity = .7; s.appendChild(sv('rect', a)); }
      });
      tx = sv('text', { x: W - 2, y: y + ch / 2 + 4, 'text-anchor': 'end' }); tx.textContent = known ? num(sum) : '—'; s.appendChild(tx);
    });
    tx = sv('text', { x: W - 2, y: 12, 'text-anchor': 'end' }); tx.textContent = L('รวม', 'Total'); s.appendChild(tx);
    s.appendChild(ring);
    function show(ri, ci) {
      var c = cfg.rows[ri].cells[ci]; pos = { r: ri, c: ci };
      ring.setAttribute('x', left + ci * cw + g / 2); ring.setAttribute('y', topM + ri * ch + g / 2);
      tipShow(hits[ri][ci].getBoundingClientRect(), c.tip, [{ color: c.v ? RAMP[Math.min(4, Math.ceil(c.v / max * 5) - 1)] : null, name: cfg.name, value: valText(c, cfg.unit, cfg.key) }], c.foot);
      clearActive = function () { ring.setAttribute('x', -999); };
    }
    cfg.rows.forEach(function (row, ri) {
      row.cells.forEach(function (c, ci) {
        var r = sv('rect', { 'class': 'hit', x: left + ci * cw, y: topM + ri * ch, width: cw, height: ch });
        r.addEventListener('mouseenter', function () { show(ri, ci); }); r.addEventListener('mouseleave', tipHide); r.addEventListener('click', function () { show(ri, ci); });
        hits[ri].push(r); s.appendChild(r);
      });
    });
    s.addEventListener('keydown', function (e) {
      var r = pos.r, c = pos.c;
      if (e.key === 'Escape') { tipHide(); return; }
      if (e.key === 'ArrowRight') c = Math.min(23, c + 1); else if (e.key === 'ArrowLeft') c = Math.max(0, c - 1);
      else if (e.key === 'ArrowDown') { r = Math.min(nr - 1, r + 1); c = Math.max(0, c); } else if (e.key === 'ArrowUp') { r = Math.max(0, r - 1); c = Math.max(0, c); } else return;
      e.preventDefault(); show(r, c);
    });
    s.addEventListener('blur', tipHide);
    box.appendChild(s);
    var lg = el('ul', { 'class': 'ad-legend', style: 'margin:10px 0 0' }), ramp = el('span', { 'class': 'ramp' });
    RAMP.forEach(function (col) { var i2 = el('i', { 'class': 'cell' }); i2.style.background = col; ramp.appendChild(i2); });
    lg.appendChild(el('li', null, [el('i', { 'class': 'cell zero' }), '0']));
    lg.appendChild(el('li', null, ['1', ramp, max > 1 ? num(max) + ' ' + cfg.unit : cfg.unit]));
    if (cfg.rows.some(function (r) { return r.cells.some(function (c) { return c.v == null && c.st === 'unknown'; }); })) lg.appendChild(el('li', null, [el('i', { 'class': 'cell unk' }), cfg.key === 'got' ? L('ยังไม่ได้บันทึกเวลา', 'Time not recorded') : L('ไม่มีข้อมูล', 'No data')]));
    if (cfg.rows.some(function (r) { return r.cells.some(function (c) { return c.st === 'future'; }); })) lg.appendChild(el('li', null, [L('ช่องว่าง = ยังไม่ถึง', 'Blank = not yet')]));
    box.appendChild(lg);
  }

  function table(box, heads, rows) {
    var t = el('table', { 'class': 'ad-table' }), tr = el('tr');
    heads.forEach(function (hd, i) { tr.appendChild(el('th', { 'class': i ? 'n' : null, scope: 'col', text: hd })); });
    t.appendChild(el('thead', null, [tr]));
    var tb = el('tbody');
    rows.forEach(function (r) { var row = el('tr'); r.forEach(function (c, i) { row.appendChild(el(i ? 'td' : 'th', { 'class': i ? 'n' : null, scope: i ? null : 'row', text: c })); }); tb.appendChild(row); });
    t.appendChild(tb);
    box.textContent = ''; box.className = 'tbl-wrap'; box.appendChild(t);
  }
  function bars(box, rows, emptyText) {
    var max = rows.reduce(function (m, r) { return r.value > m ? r.value : m; }, 0);
    box.textContent = '';
    if (!max) { box.appendChild(el('p', { 'class': 'ad-empty', text: emptyText || L('ยังไม่มีข้อมูลในช่วงนี้', 'No data in this period') })); return; }
    var ul = el('ul', { 'class': 'ad-bars' });
    rows.forEach(function (r) {
      var fill = el('span', { 'class': 'fill' }); fill.style.width = (r.value ? Math.max(2, 100 * r.value / max) : 0) + '%'; if (r.color) fill.style.background = r.color;
      ul.appendChild(el('li', null, [el('span', { 'class': 'name', text: r.name }), el('span', { 'class': 'track' }, [fill]), el('b', { text: r.shown == null ? num(r.value) : r.shown })]));
    });
    box.appendChild(ul);
  }
  function emptyBox(box, title, text, buttons) {
    box.textContent = ''; box.className = '';
    var row = el('div', { 'class': 'row' });
    (buttons || []).forEach(function (b) { row.appendChild(el('button', { type: 'button', 'class': 'ad-btn ad-quiet ad-small', text: b.label, onclick: b.go })); });
    box.appendChild(el('div', { 'class': 'ad-empty' }, [el('b', { text: title }), el('span', { text: text }), buttons && buttons.length ? row : null]));
  }

  return {
    HR: HR, DAY: DAY, TZ: TZ, L: L, setLang: setLang, el: el, p2: p2, num: num, pct: pct, hourStart: hourStart, dayStart: dayStart,
    parts: parts, dateKey: dateKey, month: month, dow: dow, fDay: fDay, fDowDay: fDowDay, fHM: fHM, fWhen: fWhen, fSpan: fSpan, fUtcSpan: fUtcSpan,
    lb: lb, cnt: cnt, columns: columns, heat: heat, table: table, bars: bars, emptyBox: emptyBox, tipHide: tipHide
  };
})();
