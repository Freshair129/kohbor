// Overview tab of admin.html: range and bucket filter, stat tiles, time chart and time-of-day card.
// Draws only what it is given. All buckets use Thai time (UTC+7); site visit days come from Vercel in UTC.
// A download here is a link that passed the gate (alpha_download_events), not a finished download.
window.KohborDash = (function () {
  'use strict';
  var C = window.KohborCharts, L = C.L, el = C.el, num = C.num, HR = C.HR, DAY = C.DAY;
  var $ = function (id) { return document.getElementById(id); };
  var COLORS = { visit: '#338ced', join: '#338ced', inv: '#e66624', got: '#00a888' };
  var view = { range: 'd7', bucket: 'day', measure: 'got', compare: false, timeTable: false, hodMode: 'sum', hodTable: false, day: null };
  var data = null, hooks = { onRange: function () {} }, now = Date.now(), S = null;

  function name(k) { return { visit: L('ผู้เข้าชมเว็บ', 'Site visitors'), join: L('ลงทะเบียน', 'Sign-ups'), inv: L('เชิญแล้ว', 'Invited'), got: L('ดาวน์โหลด', 'Downloads') }[k]; }
  function unit(k) { return k === 'got' ? L('ครั้ง', 'times') : L('คน', 'people'); }
  function hodTitle(k) { return { visit: L('คนเข้าเว็บช่วงไหนของวัน', 'When people visit'), join: L('คนลงทะเบียนช่วงไหนของวัน', 'When people sign up'), inv: L('คำเชิญออกไปช่วงไหนของวัน', 'When invites go out'), got: L('ดาวน์โหลดเกิดช่วงไหนของวัน', 'When downloads happen') }[k]; }

  function times(list) { return list.map(function (v) { return Date.parse(v); }).filter(function (v) { return !isNaN(v); }).sort(function (a, b) { return a - b; }); }
  function prepare() {
    var q = data.queue, events = data.events;
    var s = { q: q, join: times(q.map(function (x) { return x.joined_at; })), inv: times(q.map(function (x) { return x.invited_at; })), got: times((events || []).map(function (e) { return e.at; })) };
    var lifetime = data.links.reduce(function (sum, l) { return sum + (Number(l.downloads) || 0); }, 0);
    s.lifetime = lifetime;
    s.gotLoaded = !!events;
    s.logAt = data.firstDownload ? Date.parse(data.firstDownload) : null;
    s.untimed = Math.max(0, lifetime - s.got.length); // counted on a link, with no time recorded
    s.web = null; s.webFirst = null;
    if (data.web && Array.isArray(data.web.daily)) {
      s.web = {};
      data.web.daily.forEach(function (r) {
        var k = String(r.timestamp).slice(0, 10);
        s.web[k] = r;
        if (s.webFirst === null || k < s.webFirst) s.webFirst = k;
      });
    }
    return s;
  }

  function rangeOf() {
    var d0 = C.dayStart(now), id = view.range, from, to, single = false, first;
    if (id === 'h24') { to = C.hourStart(now) + HR; from = to - 24 * HR; single = true; }
    else if (id === 'today') { from = d0; to = d0 + DAY; single = true; }
    else if (id === 'yest') { from = d0 - DAY; to = d0; single = true; }
    else if (id === 'day') { from = view.day; to = from + DAY; single = true; }
    else if (id === 'd7') { from = d0 - 6 * DAY; to = d0 + DAY; }
    else if (id === 'd30') { from = d0 - 29 * DAY; to = d0 + DAY; }
    else {
      first = S && S.join.length ? C.dayStart(S.join[0]) : d0 - 6 * DAY;
      from = Math.min(Math.max(first, d0 - 89 * DAY), d0 - 6 * DAY); to = d0 + DAY;
    }
    return { from: from, to: to, single: single, len: to - from };
  }
  function rangeLabel(R) {
    var span = C.fDay(R.from) + ' – ' + C.fDay(R.to - 1);
    switch (view.range) {
      case 'h24': return L('24 ชั่วโมงล่าสุด', 'last 24 hours');
      case 'today': return L('วันนี้ ', 'today ') + C.fDowDay(R.from);
      case 'yest': return L('เมื่อวาน ', 'yesterday ') + C.fDowDay(R.from);
      case 'day': return C.fDowDay(R.from);
      case 'd7': return L('7 วัน (', '7 days (') + span + ')';
      case 'd30': return L('30 วัน (', '30 days (') + span + ')';
      default: return L('ทั้งหมด (', 'all (') + span + ')';
    }
  }
  function allowed() { return view.range === 'd7' ? ['day', 'hour'] : view.range === 'd30' || view.range === 'all' ? ['day'] : ['hour']; }

  // One bucket of one measure. v is null when the number is not known.
  function point(k, st, size) {
    var en = st + size, o = { v: null, st: 'ok' };
    if (k === 'visit') {
      if (st > now) { o.st = 'future'; return o; }
      var day = C.dateKey(st);
      if (size === HR || !S.web || S.webFirst === null || day < S.webFirst) { o.st = 'unknown'; return o; }
      o.v = S.web[day] ? Number(S.web[day].visitors) || 0 : 0;
      if (en > now) o.st = 'live';
      return o;
    }
    if (st > now) { o.st = 'future'; return o; }
    if (k === 'got') {
      if (!S.gotLoaded) { o.st = 'unknown'; return o; }
      if (S.logAt === null) { if (S.untimed > 0) { o.st = 'unknown'; return o; } o.v = 0; }
      else if (en <= S.logAt) { o.st = 'unknown'; return o; }
      else { o.v = C.cnt(S.got, st, en); if (st < S.logAt) o.st = 'partial'; }
    } else o.v = C.cnt(S[k], st, en);
    if (en > now && o.st === 'ok') o.st = 'live';
    return o;
  }
  function total(k, a, b) {
    if (b <= a) return { v: 0 };
    if (k === 'visit') {
      // Daily figures only: a window that is not whole days has no honest number here.
      if (!S.web || view.range === 'h24') return { v: null };
      var v = 0, views = 0, t, found = false;
      for (t = C.dayStart(a); t < b; t += DAY) {
        var day = C.dateKey(t), row = S.web[day];
        if (S.webFirst !== null && day >= S.webFirst) found = true;
        if (row) { v += Number(row.visitors) || 0; views += Number(row.pageviews) || 0; }
      }
      return found ? { v: v, pv: views } : { v: null };
    }
    if (k === 'got') {
      if (!S.gotLoaded) return { v: null };
      if (S.logAt === null) return { v: S.untimed > 0 ? null : 0 };
      if (b <= S.logAt) return { v: null };
      return { v: C.cnt(S.got, Math.max(a, S.logAt), b), part: a < S.logAt };
    }
    return { v: C.cnt(S[k], a, b) };
  }
  function webMsg() {
    if (!data.web && data.webError === 'loading') return L('กำลังโหลดสถิติเว็บ…', 'Loading site statistics…');
    if (data.statsOld) return L('ฝั่งเซิร์ฟเวอร์ยังไม่อัปเดต จึงยังไม่มีสถิติเว็บ', 'The server is not updated yet, so site statistics are missing');
    if (data.webError === 'not_configured') return L('ยังไม่ได้เชื่อมสถิติเว็บ: ต้องตั้งค่า VERCEL_ANALYTICS_TOKEN ใน Supabase Secrets', 'Site statistics are not connected: set VERCEL_ANALYTICS_TOKEN in Supabase Secrets');
    return L('ดึงสถิติเว็บจาก Vercel ไม่สำเร็จ', 'Could not read site statistics from Vercel');
  }

  function renderFilters(R) {
    var a = allowed();
    Array.prototype.forEach.call($('fRange').querySelectorAll('[data-range]'), function (b) { b.setAttribute('aria-pressed', String(b.getAttribute('data-range') === view.range)); });
    $('lblDay').className = 'ad-date' + (view.range === 'day' ? ' on' : '');
    $('fDay').max = C.dateKey(now); $('fDay').min = C.dateKey(now - 89 * DAY);
    Array.prototype.forEach.call($('fBucket').querySelectorAll('[data-bucket]'), function (b) {
      var id = b.getAttribute('data-bucket'), ok = a.indexOf(id) >= 0;
      b.setAttribute('aria-pressed', String(id === view.bucket)); b.disabled = !ok;
      b.title = ok ? '' : id === 'hour' ? L('รายชั่วโมงใช้ได้กับช่วงไม่เกิน 7 วัน', 'Hourly works for 7 days or less') : L('ช่วงวันเดียวแบ่งรายชั่วโมงเสมอ', 'One day is always split by hour');
    });
    var p = L('กำลังดู ', 'Showing ') + rangeLabel(R) + (R.to > now ? L(' ถึงตอนนี้ ', ' up to ') + C.fHM(now) : '') + ' · ' + (view.bucket === 'hour' ? L('แบ่งรายชั่วโมง', 'by hour') : L('แบ่งรายวัน', 'by day')) + L(' · ทุกเวลาเป็นเวลาไทย', ' · all times are Thai time');
    $('rangeText').textContent = p;
  }

  function renderTiles(R) {
    var a = R.from, b = Math.min(R.to, now);
    ['visit', 'join', 'inv', 'got'].forEach(function (k) {
      var cur = total(k, a, b), prev = view.range === 'all' || k === 'visit' ? null : total(k, a - R.len, b - R.len), big = num(cur.v), sub;
      var before = view.range === 'today' ? L('เมื่อวานถึง ', 'yesterday to ') + C.fHM(now) + ': ' : L('ช่วงก่อนหน้า: ', 'period before: ');
      if (k === 'visit') {
        sub = cur.v === null ? (view.range === 'h24' && S.web ? L('สถิติเว็บมีแค่รายวัน', 'Site statistics are daily only') : webMsg())
          : L('รวมรายวัน คนเดิมอาจนับซ้ำ', 'Daily figures added; one person may count twice') + (cur.pv ? ' · ' + L('เปิดหน้า ', 'page views ') + num(cur.pv) : '');
      } else if (k === 'got' && view.range === 'all') {
        big = num(S.lifetime); sub = S.gotLoaded ? L('มีเวลาบันทึก ', 'with a time ') + num(S.got.length) + L(' · ไม่มีเวลา ', ' · without ') + num(S.untimed) : L('สะสมทั้งหมด', 'all time');
      } else if (k === 'got' && cur.v === null) sub = L('ยังไม่ได้บันทึกเวลาในช่วงนี้', 'No time recorded in this period');
      else if (k === 'got' && cur.part) sub = L('นับตั้งแต่เริ่มบันทึก ', 'counted from ') + C.fWhen(S.logAt);
      else if (!prev) sub = L('ตั้งแต่คนแรกในคิว', 'since the first sign-up');
      else sub = before + (prev.v === null || prev.part ? '—' : num(prev.v));
      var id = { visit: 'kpiVisit', join: 'kpiJoin', inv: 'kpiInv', got: 'kpiGot' }[k];
      $(id).textContent = big; $(id + 'Sub').textContent = sub;
      $(id).parentNode.setAttribute('aria-pressed', String(!view.compare && view.measure === k));
    });
  }

  function bucketMeta(st, hour, n, i, k) {
    var p = C.parts(st);
    if (hour) return { label: C.p2(p.h), sub: i === 0 || p.h === 0 ? C.fDay(st) : '', tip: C.fDowDay(st) + ' · ' + C.fSpan(p.h), foot: L('เวลาไทย (', 'Thai time (') + C.fUtcSpan(p.h) + ')' };
    return { label: n <= 10 ? C.dow(p.dow) + ' ' + p.d : String(p.d), sub: i === 0 || p.d === 1 ? C.month(p.m) : '', tip: C.fDowDay(st),
      foot: k === 'visit' ? L('วันแบบ UTC: 07:00 ถึง 07:00 ของวันถัดไป เวลาไทย', 'A UTC day: 07:00 to 07:00 Thai time') : L('วันแบบเวลาไทย 00:00–24:00', 'A Thai day, 00:00–24:00') };
  }

  function renderTime(R) {
    var hour = view.bucket === 'hour', heatMode = hour && !R.single, cmp = view.compare && !heatMode;
    var size = hour ? HR : DAY, starts = [], t, box = $('chTime'), keys = cmp ? ['join', 'inv', 'got'] : [view.measure], k0 = keys[0];
    for (t = R.from; t < R.to; t += size) starts.push(t);
    $('timeTitle').textContent = (cmp ? L('ลงทะเบียน เชิญ ดาวน์โหลด', 'Sign-ups, invites, downloads') : name(k0)) + ' · ' + (hour ? L('รายชั่วโมง', 'by hour') : L('รายวัน', 'by day'));
    $('btnCompare').setAttribute('aria-pressed', String(cmp)); $('btnCompare').disabled = heatMode;
    $('btnTimeTable').setAttribute('aria-pressed', String(view.timeTable));
    var lg = $('timeLegend'); lg.textContent = '';
    if (cmp) keys.forEach(function (k) { var i = el('i'); i.style.background = COLORS[k]; lg.appendChild(el('li', null, [i, name(k)])); });
    var note;
    if (k0 === 'visit' && !cmp) note = L('จาก Vercel Web Analytics · วันของสถิติเว็บเป็นวันแบบ UTC (07:00 ถึง 07:00 เวลาไทย) จึงไม่ตรงกับวันของอีกสามตัว', 'From Vercel Web Analytics · its days are UTC days (07:00 to 07:00 Thai time), unlike the other three');
    else if (cmp || k0 === 'got') note = L('ดาวน์โหลดนับตอนลิงก์ผ่านด่านบนเว็บ ยังไม่ใช่ดาวน์โหลดเสร็จ', 'A download is counted when a link passes the gate, not when the file has arrived') +
      (S.logAt !== null ? L(' · เริ่มบันทึกเวลา ', ' · times recorded from ') + C.fWhen(S.logAt) + (S.untimed ? L(' ก่อนหน้านั้น ', ', ') + num(S.untimed) + L(' ครั้งรู้แค่ยอดรวม', ' earlier ones have only a total') : '') : '') +
      L(' · รหัสเชิญรุ่นเก่าและอัปเดตในแอปไม่มีเวลาบันทึก', ' · old invite codes and in-app updates have no times');
    else note = L('จากเวลาลงทะเบียนและเวลาเชิญของแต่ละคนในคิว', 'From each queue entry’s sign-up and invite times');
    $('timeNote').textContent = note;
    if (!cmp && k0 === 'visit' && hour) { C.emptyBox(box, L('ผู้เข้าชมเว็บยังดูรายชั่วโมงไม่ได้', 'Site visitors cannot be split by hour yet'), L('ต้องแก้ฟังก์ชันฝั่งเซิร์ฟเวอร์ให้ขอข้อมูลรายชั่วโมงจาก Vercel', 'The server function has to ask Vercel for hourly figures'), []); return; }
    if (!cmp && k0 === 'visit' && !S.web) { C.emptyBox(box, L('ยังดูผู้เข้าชมเว็บไม่ได้', 'Site visitors are not available'), webMsg(), []); return; }
    var ser = keys.map(function (k) { return { key: k, name: name(k), color: COLORS[k], unit: unit(k), pts: starts.map(function (st) { return point(k, st, size); }) }; });
    if (ser.every(function (s) { return s.pts.every(function (p) { return p.v === null; }); })) {
      C.emptyBox(box, k0 === 'got' ? L('ช่วงนี้ไม่มีเวลาดาวน์โหลด', 'No download times for this period') : L('ช่วงนี้ไม่มีข้อมูล', 'No data for this period'),
        k0 === 'got' && !S.gotLoaded ? L('โหลดข้อมูลดาวน์โหลดไม่สำเร็จ ลองกดโหลดใหม่', 'Download data did not load; press Refresh') : L('จึงไม่วาดเป็นศูนย์', 'so nothing is drawn as zero'), []);
      return;
    }
    if (!ser.some(function (s) { return s.pts.some(function (p) { return p.v > 0; }); })) {
      C.emptyBox(box, L('ช่วงนี้ยังไม่มี', 'Nothing yet: ') + (cmp ? L('ความเคลื่อนไหว', 'activity') : name(k0)), '', view.range === 'd30' || view.range === 'all' ? [] : [{ label: L('ดู 30 วัน', 'Show 30 days'), go: function () { setRange('d30'); } }]);
      return;
    }
    if (view.timeTable) {
      if (heatMode) {
        var heads = [L('วัน', 'Day')], rows = [], d, hh, row;
        for (hh = 0; hh < 24; hh++) heads.push(C.p2(hh));
        for (d = 0; d < starts.length / 24; d++) { row = [C.fDowDay(starts[d * 24])]; for (hh = 0; hh < 24; hh++) row.push(num(ser[0].pts[d * 24 + hh].v)); rows.push(row); }
        C.table(box, heads, rows);
      } else C.table(box, [hour ? L('ชั่วโมง', 'Hour') : L('วัน', 'Day')].concat(ser.map(function (s) { return s.name; })), starts.map(function (st, i) { return [hour ? C.fDay(st) + ' ' + C.fSpan(C.parts(st).h) : C.fDowDay(st)].concat(ser.map(function (s) { return s.pts[i].v === null ? (s.pts[i].st === 'future' ? '' : '—') : num(s.pts[i].v); })); }));
      return;
    }
    if (heatMode) {
      var hrows = [];
      for (var di = 0; di < starts.length / 24; di++) (function (di) {
        var st0 = starts[di * 24], p = C.parts(st0);
        hrows.push({ label: C.fDowDay(st0), short: C.dow(p.dow) + ' ' + p.d, cells: ser[0].pts.slice(di * 24, di * 24 + 24).map(function (pt, h) { return { v: pt.v, st: pt.st, tip: C.fDowDay(st0) + ' · ' + C.fSpan(h), foot: L('เวลาไทย (', 'Thai time (') + C.fUtcSpan(h) + ')' }; }) });
      })(di);
      C.heat(box, { label: name(k0) + L('รายชั่วโมง แถวละวัน', ' by hour, one row per day'), name: name(k0), unit: unit(k0), key: k0, rows: hrows });
      return;
    }
    if (ser.some(function (s) { return s.pts.some(function (p) { return p.v === null && p.st === 'unknown'; }); })) lg.appendChild(el('li', null, [el('i', { 'class': 'cell unk' }), L('ลายเส้น = ไม่ทราบ (ไม่ใช่ศูนย์)', 'Hatched = not known (not zero)')]));
    C.columns(box, { label: $('timeTitle').textContent, series: ser, hourTicks: hour, now: now, nowAt: hour && R.to > now && R.from < now ? (now - R.from) / R.len : null,
      buckets: starts.map(function (st, i) { return bucketMeta(st, hour, starts.length, i, cmp ? null : k0); }) });
  }

  function renderHod(R) {
    var k = view.compare ? 'got' : view.measure, box = $('chHod'), facts = $('hodFacts'), a = R.from, b = Math.min(R.to, now), i, t;
    $('hodTitle').textContent = hodTitle(k);
    facts.textContent = ''; $('hodNote').textContent = '';
    $('hodTools').hidden = R.single;
    function none(title, text, buttons) { C.emptyBox(box, title, text, buttons || []); }
    if (R.single) { none(L('ช่วงที่เลือกเป็นวันเดียว', 'One day is selected'), L('กราฟรายชั่วโมงด้านบนบอกแล้วว่าวันนั้นเกิดกี่โมง ถ้าอยากรู้ว่าปกติเกิดช่วงไหน ให้เลือกช่วงยาวขึ้น', 'The hourly chart above shows that day. For the usual pattern, pick a longer range.'), [{ label: L('ดู 7 วัน', 'Show 7 days'), go: function () { setRange('d7'); } }, { label: L('ดู 30 วัน', 'Show 30 days'), go: function () { setRange('d30'); } }]); return; }
    if (k === 'visit') { none(L('ผู้เข้าชมเว็บยังดูรายชั่วโมงไม่ได้', 'Site visitors cannot be split by hour yet'), L('เลือกตัวเลขอื่นด้านบน', 'Pick another figure above')); return; }
    if (k === 'got') {
      if (!S.gotLoaded) { none(L('ยังโหลดข้อมูลดาวน์โหลดไม่ได้', 'Download data is not loaded'), L('ลองกดโหลดใหม่', 'Press Refresh')); return; }
      if (S.logAt === null) { none(L('ยังไม่มีดาวน์โหลดที่มีเวลาบันทึก', 'No download has a recorded time yet'), S.untimed ? L('มีดาวน์โหลด ', '') + num(S.untimed) + L(' ครั้งที่รู้แค่ยอดรวม', ' downloads have only a total') : L('เมื่อมีคนกดลิงก์ดาวน์โหลด เวลาจะแสดงที่นี่', 'Times appear here once a link is used')); return; }
      a = Math.max(a, S.logAt);
    }
    var hod = [], grid = [], n = 0;
    for (i = 0; i < 24; i++) hod.push(0);
    for (i = 0; i < 7; i++) { grid.push([]); for (t = 0; t < 24; t++) grid[i].push(0); }
    if (a < b) S[k].slice(C.lb(S[k], a), C.lb(S[k], b)).forEach(function (x) { var p = C.parts(x); hod[p.h]++; grid[p.dow][p.h]++; n++; });
    if (!n) { none(L('ช่วงนี้ยังไม่มี', 'Nothing yet: ') + name(k), L('เมื่อมีข้อมูล การ์ดนี้จะบอกว่าช่วงไหนของวันคึกคักที่สุด', 'The busiest time of day appears here once there is data')); return; }
    var pk = 0, best = 0, bestV = -1;
    for (i = 1; i < 24; i++) if (hod[i] > hod[pk]) pk = i;
    for (i = 0; i < 24; i++) { var w3 = hod[i] + hod[(i + 1) % 24] + hod[(i + 2) % 24]; if (w3 > bestV) { bestV = w3; best = i; } }
    var days = Math.round((b - a) / DAY * 10) / 10;
    function fact(label, big, small) { facts.appendChild(el('div', { 'class': 'fact' }, [el('span', { text: label }), el('b', { text: big }), el('small', { text: small })])); }
    fact(L('ชั่วโมงที่มากที่สุด', 'Busiest hour'), C.fSpan(pk), num(hod[pk]) + ' ' + unit(k) + ' · ' + C.pct(hod[pk], n));
    fact(L('3 ชั่วโมงติดกันที่มากที่สุด', 'Busiest three hours'), C.p2(best) + ':00–' + C.p2((best + 3) % 24) + ':00', num(bestV) + ' ' + unit(k) + ' · ' + C.pct(bestV, n));
    fact(L('นับจาก', 'Counted from'), num(n) + ' ' + unit(k), L('ใน ', 'in ') + days + L(' วัน', ' days'));
    $('hodNote').textContent = L('เวลาไทย', 'Thai time') + (k === 'got' ? L(' · นับเฉพาะดาวน์โหลดที่มีเวลาบันทึก', ' · only downloads with a recorded time') : '') + (n < 30 ? L(' · ข้อมูลยังน้อย แบบแผนอาจเปลี่ยนเมื่อมีข้อมูลมากขึ้น', ' · little data so far; the pattern may change') : '');
    var dowOk = R.to - C.dayStart(a) >= 7 * DAY, mode = view.hodMode === 'dow' && dowOk ? 'dow' : 'sum';
    Array.prototype.forEach.call($('hodTools').querySelectorAll('[data-hod]'), function (bt) { bt.setAttribute('aria-pressed', String(bt.getAttribute('data-hod') === mode)); if (bt.getAttribute('data-hod') === 'dow') bt.disabled = !dowOk; });
    $('btnHodTable').setAttribute('aria-pressed', String(view.hodTable));
    var order = [1, 2, 3, 4, 5, 6, 0];
    var full = [L('อาทิตย์', 'Sunday'), L('จันทร์', 'Monday'), L('อังคาร', 'Tuesday'), L('พุธ', 'Wednesday'), L('พฤหัสบดี', 'Thursday'), L('ศุกร์', 'Friday'), L('เสาร์', 'Saturday')];
    if (view.hodTable) {
      if (mode === 'dow') C.table(box, [L('วัน', 'Day')].concat(hod.map(function (_, h) { return C.p2(h); })), order.map(function (d) { return [full[d]].concat(grid[d].map(num)); }));
      else C.table(box, [L('ชั่วโมง (เวลาไทย)', 'Hour (Thai time)'), name(k), L('สัดส่วน', 'Share')], hod.map(function (v, h) { return [C.fSpan(h), num(v), C.pct(v, n)]; }));
      return;
    }
    if (mode === 'dow') C.heat(box, { label: hodTitle(k), name: name(k), unit: unit(k), key: k, rows: order.map(function (d) { return { label: full[d], short: C.dow(d), cells: grid[d].map(function (v, h) { return { v: v, st: 'ok', tip: full[d] + ' · ' + C.fSpan(h), foot: L('เวลาไทย · รวมทุกสัปดาห์ในช่วงนี้', 'Thai time · all weeks in the range') }; }) }; }) });
    else C.columns(box, { label: hodTitle(k), peak: true, hourTicks: true, now: now, series: [{ key: k, name: name(k), color: COLORS[k], unit: unit(k), pts: hod.map(function (v) { return { v: v, st: 'ok' }; }) }],
      buckets: hod.map(function (v, h) { return { label: C.p2(h), sub: '', tip: C.fSpan(h) + L(' เวลาไทย', ' Thai time'), foot: C.pct(v, n) + ' · ' + C.fUtcSpan(h) }; }) });
  }

  function empty(box) { box.textContent = ''; box.appendChild(el('p', { 'class': 'ad-empty', text: L('ยังไม่มีข้อมูลในช่วงนี้', 'No data in this period') })); }
  function donut(box, list) {
    var sum = list.reduce(function (s, p) { return s + p.value; }, 0);
    if (!sum) { empty(box); return; }
    function svg(tag, attrs) { var e = document.createElementNS('http://www.w3.org/2000/svg', tag); for (var a in attrs) e.setAttribute(a, attrs[a]); return e; }
    var s = svg('svg', { viewBox: '0 0 120 120', role: 'img', 'class': 'ad-donut' }), R = 46, len0 = 2 * Math.PI * R, at = 0;
    var gap = list.filter(function (p) { return p.value; }).length > 1 ? 2 : 0;
    list.forEach(function (p) {
      if (!p.value) return;
      var len = len0 * p.value / sum, c = svg('circle', { cx: 60, cy: 60, r: R, 'class': p.cls, fill: 'none', 'stroke-width': 18, 'stroke-dasharray': Math.max(1, len - gap) + ' ' + (len0 - Math.max(1, len - gap)), 'stroke-dashoffset': -at, transform: 'rotate(-90 60 60)' });
      var title = svg('title', {}); title.textContent = p.name + ': ' + p.value; c.appendChild(title);
      s.appendChild(c); at += len;
    });
    var n = svg('text', { x: 60, y: 62, 'text-anchor': 'middle', 'class': 'big' }); n.textContent = sum; s.appendChild(n);
    var u = svg('text', { x: 60, y: 76, 'text-anchor': 'middle' }); u.textContent = L('คน', 'people'); s.appendChild(u);
    var ul = el('ul', { 'class': 'ad-legend ad-legend-col' });
    list.forEach(function (p) { ul.appendChild(el('li', null, [el('i', { 'class': p.cls }), el('span', { text: p.name }), el('b', { text: p.value + ' · ' + C.pct(p.value, sum) })])); });
    box.textContent = ''; box.appendChild(s); box.appendChild(ul);
  }

  function renderOld(R) {
    var q = S.q, a = R.from, b = Math.min(R.to, now);
    function got(x) { return Number(x.downloads) > 0; }
    donut($('chStatus'), [
      { name: L('รอคิว', 'Waiting'), value: q.filter(function (x) { return !x.invited_at && !got(x); }).length, cls: 's2' },
      { name: L('เชิญแล้ว ยังไม่โหลด', 'Invited, not downloaded'), value: q.filter(function (x) { return x.invited_at && !got(x); }).length, cls: 's1' },
      { name: L('โหลดแล้ว', 'Downloaded'), value: q.filter(got).length, cls: 's3' }
    ]);
    // The funnel follows one group of people: those who signed up in the period.
    var group = view.range === 'all' ? q : q.filter(function (x) { var j = Date.parse(x.joined_at); return j >= a && j < b; });
    var steps = [group.length, group.filter(function (x) { return x.invited_at; }).length, group.filter(got).length];
    C.bars($('chFunnel'), [name('join'), name('inv'), L('โหลดแล้ว', 'Downloaded')].map(function (nm, i) { return { name: nm, value: steps[i], shown: steps[i] + (i && steps[0] ? ' · ' + C.pct(steps[i], steps[0]) : '') }; }));
    var web = data.web;
    $('webNote').textContent = web ? L('หน้าที่เปิดและที่มา: นับจากต้นช่วงที่เลือกถึงตอนนี้', 'Pages and referrers: from the start of the range until now') : webMsg();
    $('webCards').hidden = !web;
    if (web) {
      C.bars($('chPages'), (web.pages || []).map(function (r) { return { name: r.requestPath, value: r.pageviews }; }));
      C.bars($('chRefs'), (web.referrers || []).map(function (r) { return { name: r.referrerHostname || L('เข้าตรง / ไม่ทราบที่มา', 'Direct or unknown'), value: r.visitors }; }));
    }
  }

  function draw() {
    if (!data || $('adPanel').hidden || $('paneOverview').hidden) return;
    now = Date.now(); C.tipHide();
    S = prepare();
    var R = rangeOf();
    renderFilters(R); renderTiles(R); renderTime(R); renderHod(R); renderOld(R);
  }

  function setView(patch) {
    var before = view.range + view.day;
    // A new range starts by day (one day is split by hour below), unless the caller says otherwise.
    if (patch.range && !patch.bucket) view.bucket = 'day';
    Object.keys(patch).forEach(function (k) { view[k] = patch[k]; });
    var a = allowed(); if (a.indexOf(view.bucket) < 0) view.bucket = a[0];
    if (view.range + view.day !== before) hooks.onRange();
    draw();
  }
  function setRange(id) { setView({ range: id }); }

  // The first day of the range, as the date Vercel should count from.
  function webSince() { now = Date.now(); return new Date(C.dateKey(rangeOf().from) + 'T00:00:00Z'); }

  function init(h) {
    hooks = h;
    $('fRange').addEventListener('click', function (e) { var b = e.target.closest('[data-range]'); if (b) setRange(b.getAttribute('data-range')); });
    $('fDay').addEventListener('change', function () { var p = this.value.split('-'); if (p.length === 3) setView({ day: Date.UTC(+p[0], +p[1] - 1, +p[2]) - C.TZ, range: 'day' }); });
    $('fBucket').addEventListener('click', function (e) { var b = e.target.closest('[data-bucket]'); if (b && !b.disabled) setView({ bucket: b.getAttribute('data-bucket') }); });
    Array.prototype.forEach.call(document.querySelectorAll('[data-measure]'), function (b) { b.addEventListener('click', function () { setView({ measure: b.getAttribute('data-measure'), compare: false }); }); });
    $('btnCompare').addEventListener('click', function () { setView({ compare: !view.compare, measure: view.measure === 'visit' ? 'got' : view.measure }); });
    $('btnTimeTable').addEventListener('click', function () { setView({ timeTable: !view.timeTable }); });
    $('btnHodTable').addEventListener('click', function () { setView({ hodTable: !view.hodTable }); });
    $('hodTools').addEventListener('click', function (e) { var b = e.target.closest('[data-hod]'); if (b && !b.disabled) setView({ hodMode: b.getAttribute('data-hod') }); });
    var timer; window.addEventListener('resize', function () { clearTimeout(timer); timer = setTimeout(draw, 120); });
  }

  // The queue tab's date filter compares days in the browser's zone, as before.
  function key(d) { d = new Date(d); return d.getFullYear() + '-' + C.p2(d.getMonth() + 1) + '-' + C.p2(d.getDate()); }

  return { init: init, render: function (d) { data = d; draw(); }, show: setView, webSince: webSince, key: key };
})();
