// Dashboard charts for admin.html. Hand-written SVG: the page's CSP allows no outside libraries.
// Draws only what it is given. Days are the browser's local days; visit days come from Vercel in UTC.
(function () {
  'use strict';
  var NS = 'http://www.w3.org/2000/svg';
  var $ = function (id) { return document.getElementById(id); };
  var TXT = {
    visitors: ['ผู้เข้าชมเว็บ', 'Site visitors'], signups: ['ลงทะเบียน', 'Sign-ups'], invited: ['เชิญแล้ว', 'Invited'],
    downloads: ['ดาวน์โหลด', 'Downloads'], today: ['วันนี้ {n}', 'today {n}'], allTotal: ['สะสมทั้งหมด', 'all time'],
    waiting: ['รอคิว', 'Waiting'], notYet: ['เชิญแล้ว ยังไม่โหลด', 'Invited, not downloaded'], got: ['โหลดแล้ว', 'Downloaded'],
    people: ['คน', 'people'], none: ['ยังไม่มีข้อมูลในช่วงนี้', 'No data in this period'], date: ['วันที่', 'Date'],
    direct: ['เข้าตรง / ไม่ทราบที่มา', 'Direct or unknown'],
    since: ['จำนวนดาวน์โหลดแยกตามวันเริ่มนับ {n}', 'Downloads by day are counted from {n}'],
    noEvents: ['ยังไม่มีการบันทึกดาวน์โหลดแยกตามวัน (เริ่มนับหลังอัปเดตฐานข้อมูล)', 'Downloads by day are not recorded yet (they start after the database update)'],
    old: ['ฝั่งเซิร์ฟเวอร์ยังไม่อัปเดต จึงยังไม่มีข้อมูลผู้เข้าชมและดาวน์โหลดรายวัน', 'The server is not updated yet, so visits and daily downloads are missing'],
    not_configured: ['ยังไม่ได้เชื่อมสถิติเว็บ: ต้องตั้งค่า VERCEL_ANALYTICS_TOKEN ใน Supabase Secrets', 'Site statistics are not connected: set VERCEL_ANALYTICS_TOKEN in Supabase Secrets'],
    failed: ['ดึงสถิติเว็บจาก Vercel ไม่สำเร็จ', 'Could not read site statistics from Vercel']
  };
  var lang = 'th';
  function t(k, n) { return TXT[k][lang === 'th' ? 0 : 1].replace('{n}', String(n)); }
  function key(d) { d = new Date(d); return d.getFullYear() + '-' + ('0' + (d.getMonth() + 1)).slice(-2) + '-' + ('0' + d.getDate()).slice(-2); }
  function short(k) { var p = k.split('-'); return Number(p[2]) + '/' + Number(p[1]); }
  function el(tag, cls, text) { var e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; }
  function svg(tag, attrs) { var e = document.createElementNS(NS, tag); for (var a in attrs) e.setAttribute(a, attrs[a]); return e; }
  function tip(node, text) { var n = svg('title', {}); n.textContent = text; node.appendChild(n); return node; }
  function empty(box) { box.textContent = ''; box.appendChild(el('p', 'ad-empty', t('none'))); }

  function span(range, queue) {
    var n = range === 'all' ? 1 : Number(range);
    if (range === 'all') {
      var first = queue.reduce(function (m, q) { var v = Date.parse(q.joined_at); return v < m ? v : m; }, Date.now());
      n = Math.min(90, Math.max(7, Math.ceil((Date.now() - first) / 864e5) + 1));
    }
    var days = [], d = new Date(); d.setHours(12, 0, 0, 0); d.setDate(d.getDate() - n + 1);
    for (var i = 0; i < n; i++) { days.push(key(d)); d.setDate(d.getDate() + 1); }
    return days;
  }
  function count(times, days) {
    var m = {}; days.forEach(function (k) { m[k] = 0; });
    times.forEach(function (v) { if (!v) return; var k = key(v); if (k in m) m[k]++; });
    return days.map(function (k) { return m[k]; });
  }
  function sum(a) { return a.reduce(function (s, v) { return s + v; }, 0); }

  // Columns per day; one group of bars per day, one bar per series.
  function columns(box, days, series) {
    if (!sum(series.map(function (s) { return sum(s.values); }))) { empty(box); return; }
    var W = Math.max(280, Math.round(box.clientWidth) || 640), H = 220, L = 30, B = 24, T = 14, max = 1;
    series.forEach(function (s) { s.values.forEach(function (v) { if (v > max) max = v; }); });
    var step = Math.max(1, Math.ceil(max / 4)); max = step * Math.ceil(max / step);
    var s = svg('svg', { viewBox: '0 0 ' + W + ' ' + H, role: 'img', 'aria-label': series.map(function (x) { return x.name; }).join(', ') });
    for (var v = 0; v <= max; v += step) {
      var y = H - B - (H - B - T) * v / max;
      s.appendChild(svg('line', { x1: L, x2: W, y1: y, y2: y, 'class': 'grid' }));
      var lab = svg('text', { x: L - 6, y: y + 4, 'text-anchor': 'end' }); lab.textContent = v; s.appendChild(lab);
    }
    var slot = (W - L) / days.length, bar = Math.max(1.5, Math.min(22, (slot * 0.8) / series.length - 2));
    var every = Math.ceil(days.length / Math.max(3, Math.floor(W / 56)));
    days.forEach(function (day, i) {
      var x = L + slot * i + (slot - (bar + 2) * series.length) / 2;
      series.forEach(function (se, j) {
        var val = se.values[i]; if (!val) return;
        var h = (H - B - T) * val / max, x0 = x + j * (bar + 2), y0 = H - B - h, r = Math.min(4, bar / 2, h);
        var p = svg('path', { d: 'M' + x0 + ' ' + (H - B) + 'V' + (y0 + r) + 'q0 ' + -r + ' ' + r + ' ' + -r + 'h' + (bar - 2 * r) + 'q' + r + ' 0 ' + r + ' ' + r + 'V' + (H - B) + 'z', 'class': se.cls });
        s.appendChild(tip(p, short(day) + ' · ' + se.name + ': ' + val));
        if (days.length <= 7 && bar >= 14) { var n = svg('text', { x: x0 + bar / 2, y: y0 - 4, 'text-anchor': 'middle' }); n.textContent = val; s.appendChild(n); }
      });
      if (i % every === 0) { var d = svg('text', { x: L + slot * i + slot / 2, y: H - 6, 'text-anchor': 'middle' }); d.textContent = short(day); s.appendChild(d); }
    });
    box.textContent = ''; box.appendChild(s);
  }

  function table(box, days, series) {
    var tb = el('table', 'ad-table'), head = el('tr');
    [t('date')].concat(series.map(function (s) { return s.name; })).forEach(function (h) { head.appendChild(el('th', null, h)); });
    tb.appendChild(head);
    for (var i = days.length - 1; i >= 0; i--) {
      var tr = el('tr'); tr.appendChild(el('td', 'num', short(days[i])));
      series.forEach(function (s) { tr.appendChild(el('td', 'num', String(s.values[i]))); });
      tb.appendChild(tr);
    }
    box.textContent = ''; box.appendChild(tb);
  }

  function donut(box, parts) {
    var total = sum(parts.map(function (p) { return p.value; }));
    if (!total) { empty(box); return; }
    var s = svg('svg', { viewBox: '0 0 120 120', role: 'img', 'class': 'ad-donut' }), R = 46, C = 2 * Math.PI * R, at = 0;
    var gap = parts.filter(function (p) { return p.value; }).length > 1 ? 2 : 0;
    parts.forEach(function (p) {
      if (!p.value) return;
      var len = C * p.value / total;
      s.appendChild(tip(svg('circle', { cx: 60, cy: 60, r: R, 'class': p.cls, fill: 'none', 'stroke-width': 18, 'stroke-dasharray': Math.max(1, len - gap) + ' ' + (C - Math.max(1, len - gap)), 'stroke-dashoffset': -at, transform: 'rotate(-90 60 60)' }), p.name + ': ' + p.value));
      at += len;
    });
    var n = svg('text', { x: 60, y: 62, 'text-anchor': 'middle', 'class': 'big' }); n.textContent = total; s.appendChild(n);
    var u = svg('text', { x: 60, y: 76, 'text-anchor': 'middle' }); u.textContent = t('people'); s.appendChild(u);
    var ul = el('ul', 'ad-legend ad-legend-col');
    parts.forEach(function (p) {
      var li = el('li'); li.appendChild(el('i', p.cls)); li.appendChild(el('span', null, p.name));
      li.appendChild(el('b', null, p.value + ' · ' + Math.round(100 * p.value / total) + '%')); ul.appendChild(li);
    });
    box.textContent = ''; box.appendChild(s); box.appendChild(ul);
  }

  // Horizontal bars with their value written beside them.
  function bars(box, rows) {
    var max = rows.reduce(function (m, r) { return r.value > m ? r.value : m; }, 0);
    if (!max) { empty(box); return; }
    var ul = el('ul', 'ad-bars');
    rows.forEach(function (r) {
      var li = el('li'), track = el('span', 'track'), fill = el('span', 'fill');
      li.appendChild(el('span', 'name', r.name));
      fill.style.width = (r.value ? Math.max(2, 100 * r.value / max) : 0) + '%';
      track.appendChild(fill); li.appendChild(track);
      li.appendChild(el('b', null, r.shown == null ? String(r.value) : r.shown));
      ul.appendChild(li);
    });
    box.textContent = ''; box.appendChild(ul);
  }

  function render(d) {
    lang = d.lang;
    var queue = d.queue, stats = d.stats, days = span(d.range, queue), today = key(Date.now());
    var events = stats && stats.downloads || [];
    var web = stats && stats.analytics;
    var joined = queue.map(function (q) { return q.joined_at; }), invited = queue.map(function (q) { return q.invited_at; }), got = events.map(function (e) { return e.at; });
    var sJoin = count(joined, days), sInv = count(invited, days), sGot = count(got, days);
    var lifetime = d.links.reduce(function (s, l) { return s + (Number(l.downloads) || 0); }, 0);
    var visits = null, visitsToday = null;
    if (web) {
      var byDay = {}; web.daily.forEach(function (r) { byDay[String(r.timestamp).slice(0, 10)] = r.visitors; });
      visits = days.map(function (k) { return byDay[k] || 0; });
      visitsToday = byDay[new Date().toISOString().slice(0, 10)] || 0;
    }
    function tile(id, value, sub) { $(id).textContent = value; $(id + 'Sub').textContent = sub; }
    tile('kpiVisit', visits ? String(sum(visits)) : '—', visits ? t('today', visitsToday) : '');
    tile('kpiJoin', String(d.range === 'all' ? queue.length : sum(sJoin)), t('today', count(joined, [today])[0]));
    tile('kpiInv', String(d.range === 'all' ? invited.filter(Boolean).length : sum(sInv)), t('today', count(invited, [today])[0]));
    tile('kpiGot', d.range === 'all' ? String(lifetime) : stats ? String(sum(sGot)) : '—', stats ? t('today', count(got, [today])[0]) : d.range === 'all' ? t('allTotal') : '');

    var series = [{ name: t('signups'), values: sJoin, cls: 's1' }, { name: t('invited'), values: sInv, cls: 's2' }, { name: t('downloads'), values: sGot, cls: 's3' }];
    (d.asTable ? table : columns)($('chDaily'), days, series);
    var legend = $('chDailyLegend'); legend.textContent = '';
    series.forEach(function (s) { var li = el('li'); li.appendChild(el('i', s.cls)); li.appendChild(el('span', null, s.name)); legend.appendChild(li); });
    $('chSince').textContent = !stats ? '' : stats.first_download ? t('since', short(key(stats.first_download))) : t('noEvents');

    var downloaded = queue.filter(function (q) { return Number(q.downloads) > 0; }).length;
    var invitedOnly = queue.filter(function (q) { return q.invited_at && !(Number(q.downloads) > 0); }).length;
    donut($('chStatus'), [
      { name: t('waiting'), value: queue.filter(function (q) { return !q.invited_at && !(Number(q.downloads) > 0); }).length, cls: 's2' },
      { name: t('notYet'), value: invitedOnly, cls: 's1' },
      { name: t('got'), value: downloaded, cls: 's3' }
    ]);

    // The funnel follows one group of people: those who signed up in the period.
    var inRange = {}; days.forEach(function (k) { inRange[k] = 1; });
    var group = d.range === 'all' ? queue : queue.filter(function (q) { return inRange[key(q.joined_at)]; });
    var steps = [group.length, group.filter(function (q) { return q.invited_at; }).length, group.filter(function (q) { return Number(q.downloads) > 0; }).length];
    bars($('chFunnel'), [t('signups'), t('invited'), t('got')].map(function (name, i) {
      return { name: name, value: steps[i], shown: steps[i] + (i && steps[0] ? ' · ' + Math.round(100 * steps[i] / steps[0]) + '%' : '') };
    }));

    $('webNote').textContent = !stats ? (d.statsOld ? t('old') : '') : stats.analytics ? '' : t(stats.analytics_error === 'not_configured' ? 'not_configured' : 'failed');
    $('webCards').hidden = !web;
    if (web) {
      columns($('chVisits'), days, [{ name: t('visitors'), values: visits, cls: 's1' }]);
      bars($('chPages'), web.pages.map(function (r) { return { name: r.requestPath, value: r.pageviews }; }));
      bars($('chRefs'), web.referrers.map(function (r) { return { name: r.referrerHostname || t('direct'), value: r.visitors }; }));
    }
  }

  window.KohborDash = { render: render, key: key };
})();
