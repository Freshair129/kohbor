// Command center tab of admin.html: what needs attention, the state of each back-office part and the actions
// the server already supports. It reads only what the page has loaded; unknown is shown as "—".
window.KohborCommand = (function () {
  'use strict';
  var C = window.KohborCharts, L = C.L, el = C.el, num = C.num, HR = C.HR, DAY = C.DAY;
  var $ = function (id) { return document.getElementById(id); };
  var MARK = { bad: '✕', warn: '!', info: 'i', ok: '✓', off: '–', unk: '?' };

  function level(lv) { return { bad: L('มีปัญหา', 'Problem'), warn: L('ควรดู', 'Look'), info: L('แจ้งให้ทราบ', 'Note'), ok: L('ปกติ', 'OK'), off: L('ปิดอยู่', 'Off'), unk: L('ยังไม่ทราบ', 'Unknown') }[lv]; }
  function ago(now, ms) {
    var m = Math.round((now - ms) / 60e3);
    if (m < 1) return L('เมื่อครู่', 'just now');
    if (m < 60) return m + L(' นาทีที่แล้ว', ' min ago');
    if (m < 1440) return Math.round(m / 60) + L(' ชม.ที่แล้ว', ' h ago');
    return Math.round(m / 1440) + L(' วันที่แล้ว', ' days ago');
  }
  function button(b, small) { return el('button', { type: 'button', 'class': 'ad-btn ad-small' + (b.primary ? ' ad-primary' : ' ad-quiet'), text: b.label, title: b.why, disabled: !!b.off, onclick: b.go }); }
  function mark(lv) { return el('i', { 'class': 'st ' + lv, 'aria-hidden': 'true', text: MARK[lv] }); }

  // Everything derived from the loaded data, in one place.
  function facts(d, now) {
    var q = d.queue, f = { now: now };
    f.waiting = q.filter(function (x) { return !x.invited_at; });
    f.invitedNoGet = q.filter(function (x) { return x.invited_at && !(Number(x.downloads) > 0); });
    f.got = q.filter(function (x) { return Number(x.downloads) > 0; }).length;
    f.stale3 = f.invitedNoGet.filter(function (x) { return Date.parse(x.invited_at) < now - 3 * DAY; }).length;
    f.oldestWait = f.waiting.reduce(function (m, x) { return Math.min(m, Date.parse(x.joined_at)); }, now);
    f.join24 = q.filter(function (x) { return Date.parse(x.joined_at) > now - DAY; }).length;
    f.links = d.links.filter(function (l) { return !l.revoked; }).length;
    f.revoked = d.links.length - f.links;
    // A failed mail does not use the cap. The field is absent until 20261228000000_alpha_auto_invite_results.sql is applied.
    f.used24 = d.links.filter(function (l) { return l.label === 'auto-invite' && l.mail_result !== 'failed' && Date.parse(l.created_at) > now - DAY; }).length;
    var a = d.auto;
    f.auto = a ? { enabled: a.enabled === true, cap: Number(a.daily_cap) || 0, lastRun: a.last_run_at ? Date.parse(a.last_run_at) : null, sent: a.last_sent, failed: a.last_failed, error: a.last_error } : null;
    f.gotTimes = d.events ? d.events.map(function (e) { return Date.parse(e.at); }).filter(function (t) { return !isNaN(t); }).sort(function (x, y) { return x - y; }) : null;
    var t = d.tickets;
    if (t) {
      var open = t.filter(function (x) { return x.status !== 'closed'; });
      function count(s) { return t.filter(function (x) { return x.status === s; }).length; }
      f.tickets = {
        fresh: count('new'), doing: count('in_progress'), waiting: count('waiting_reporter'), ready: count('fix_ready'),
        severe: open.filter(function (x) { return x.severity === 'S1' || x.severity === 'S2'; }).length,
        stale: t.filter(function (x) { return x.status === 'waiting_reporter' && Date.parse(x.updated_at) < now - 14 * DAY; }).length,
        oldest: t.filter(function (x) { return x.status === 'new'; }).reduce(function (m, x) { return Math.min(m, Date.parse(x.created_at || x.updated_at)); }, now)
      };
    } else f.tickets = null;
    return f;
  }

  function attention(d, f) {
    var list = [], A = f.auto, T = f.tickets, w = f.waiting.length, act = d.actions;
    function add(lv, title, text, acts) { list.push({ lv: lv, title: title, text: text, acts: acts || [] }); }
    var toSettings = { label: L('ไปหน้าอีเมลและตั้งค่า', 'Open email and settings'), go: function () { act.go('settings'); } };
    var toTickets = function (label, filter, primary) { return { label: label, primary: primary, go: function () { act.go('tickets', filter); } }; };
    var toQueue = function (label) { return { label: label, go: function () { act.go('people'); } }; };
    if (!d.mailReady) add('bad', L('ยังส่งอีเมลเชิญไม่ได้', 'Invite mail cannot be sent'), L('ยังไม่ได้ตั้งค่า Gmail สำหรับส่งคำเชิญ', 'Gmail is not set up'), [toSettings]);
    if (A && A.enabled && (A.failed > 0 || A.error)) add('bad', L('คำเชิญอัตโนมัติรอบล่าสุดส่งไม่ผ่าน', 'The last automatic invite run had failures'), L('ไม่ผ่าน ', 'Failed ') + num(A.failed) + (A.error ? L(' · รหัส ', ' · code ') + A.error : ''), [{ label: L('ส่งอีเมลทดสอบ', 'Send a test mail'), go: act.testMail }, toQueue(L('ดูคิว', 'Open the queue'))]);
    if (A && (A.lastRun === null || f.now - A.lastRun > 15 * 60e3)) add('bad', L('งานคำเชิญอัตโนมัติไม่ได้รัน', 'The automatic invite job has not run'), (A.lastRun === null ? L('ยังไม่มีรอบที่บันทึกไว้', 'No run is recorded') : L('รอบล่าสุด ', 'Last run ') + ago(f.now, A.lastRun)) + L(' · ปกติรันทุก 5 นาที ให้ตรวจงานใน Supabase', ' · it runs every 5 minutes; check the job in Supabase'));
    if (T && T.severe) add('bad', L('ทิกเก็ต S1–S2 ยังเปิดอยู่ ', 'Open S1–S2 tickets: ') + T.severe, L('ควรดูก่อนเรื่องอื่น', 'Look at these first'), [toTickets(L('เปิดทิกเก็ต', 'Open tickets'), {}, true)]);
    if (w && A && !A.enabled && d.mailReady) add('warn', L('มีคนรอคิว ', 'People waiting: ') + num(w) + L(' คน และคำเชิญอัตโนมัติปิดอยู่', ', automatic invites are off'), L('คนที่รอนานที่สุดลงทะเบียน ', 'The longest wait began ') + ago(f.now, f.oldestWait), [{ label: L('ส่งคำเชิญ ', 'Invite ') + Math.min(20, w) + L(' คน', ''), primary: true, go: act.invite, off: d.busy }, { label: L('เปิดคำเชิญอัตโนมัติ', 'Turn on automatic invites'), go: function () { act.setAuto(true, A.cap); }, off: d.busy }]);
    if (A && A.enabled && A.cap && f.used24 >= A.cap) add('warn', L('คำเชิญอัตโนมัติถึงเพดาน ', 'Automatic invites reached the cap of ') + A.cap + L(' ใน 24 ชั่วโมงแล้ว', ' in 24 hours'), L('คนที่เหลือรอจนกว่าจะมีโควตาว่าง', 'The rest wait until there is room'));
    if (T && T.fresh) add('warn', L('ทิกเก็ตใหม่ยังไม่ได้ดู ', 'New tickets: ') + T.fresh, L('ใบที่เก่าที่สุดเข้ามา ', 'The oldest arrived ') + ago(f.now, T.oldest), [toTickets(L('เปิดทิกเก็ตใหม่', 'Open new tickets'), { status: 'new' })]);
    if (d.webError && d.webError !== 'loading') add('warn', d.webError === 'not_configured' ? L('สถิติเว็บยังไม่ได้เชื่อม', 'Site statistics are not connected') : L('เรียกสถิติเว็บไม่สำเร็จ', 'Site statistics failed to load'), d.webError === 'not_configured' ? L('ต้องตั้งค่าลับ VERCEL_ANALYTICS_TOKEN ที่ Supabase', 'Set the VERCEL_ANALYTICS_TOKEN secret in Supabase') : L('ตัวเลขผู้เข้าชมจึงแสดง “—”', 'Visitor figures show “—”'), [{ label: L('ลองเรียกใหม่', 'Try again'), go: act.refresh }]);
    if (f.stale3) add('info', L('เชิญเกิน 3 วันแล้วยังไม่ดาวน์โหลด ', 'Invited over 3 days ago, not downloaded: ') + num(f.stale3), L('อาจไม่เห็นอีเมล หรือยังไม่ว่างติดตั้ง', 'They may have missed the mail'), [toQueue(L('ดูคิว', 'Open the queue'))]);
    if (T && T.stale) add('info', L('ทิกเก็ตรอผู้แจ้งเกิน 14 วัน ', 'Waiting for the reporter over 14 days: ') + T.stale, L('ปิดด้วยเหตุผล “ไม่มีคำตอบ” ได้แล้ว', 'They can be closed as “no reply”'), [toTickets(L('เปิดทิกเก็ตที่รอผู้แจ้ง', 'Open those tickets'), { status: 'waiting_reporter' })]);
    return list;
  }

  function card(title, lv, lvText, rows, acts, source) {
    var dl = el('dl', { 'class': 'kv' });
    rows.forEach(function (r) { dl.appendChild(el('dt', { text: r[0] })); dl.appendChild(el('dd', null, [].concat(r[1]))); });
    return el('article', { 'class': 'ad-card cc-card' }, [el('h2', null, [el('span', { text: title }), el('span', { 'class': 'pill' }, [mark(lv), lvText || level(lv)])]), dl, el('div', { 'class': 'card-acts' }, acts.map(button)), el('p', { 'class': 'ad-smallprint' }, [L('ที่มา: ', 'Source: ') + source])]);
  }

  function cards(d, f) {
    var box = $('ccCards'), A = f.auto, T = f.tickets, w = f.waiting.length, act = d.actions, now = f.now, typed = $('ccCap');
    // A cap being typed survives a redraw.
    var capValue = typed && typed.dataset.dirty ? typed.value : A ? A.cap : '';
    box.textContent = '';
    var cap = el('input', { id: 'ccCap', type: 'number', min: 1, max: 400, inputmode: 'numeric', 'aria-label': L('เพดานคำเชิญอัตโนมัติต่อ 24 ชั่วโมง', 'Automatic invite cap per 24 hours'), disabled: !A });
    cap.value = capValue;
    if (typed && typed.dataset.dirty) cap.dataset.dirty = '1';
    cap.addEventListener('input', function () { cap.dataset.dirty = '1'; });
    var meter = el('i'); meter.style.width = A && A.cap ? Math.min(100, 100 * f.used24 / A.cap) + '%' : '0';
    box.appendChild(card(L('คำเชิญอัตโนมัติ', 'Automatic invites'), !A ? 'unk' : !A.enabled ? 'off' : A.failed > 0 ? 'bad' : 'ok', null, [
      [L('เพดานต่อ 24 ชม.', 'Cap per 24 h'), [cap]],
      [L('ใช้ไปใน 24 ชม.', 'Used in 24 h'), [num(f.used24) + (A ? ' / ' + num(A.cap) : ''), el('span', { 'class': 'meter' }, [meter])]],
      [L('รอบล่าสุด', 'Last run'), A && A.lastRun !== null ? C.fWhen(A.lastRun) + ' (' + ago(now, A.lastRun) + ')' : '—'],
      [L('ผลรอบล่าสุด', 'Result'), A && A.sent != null ? L('ส่ง ', 'sent ') + A.sent + L(' · ไม่ผ่าน ', ' · failed ') + num(A.failed) : '—'],
      [L('รหัสข้อผิดพลาด', 'Error code'), A ? A.error || L('ไม่มี', 'none') : '—']
    ], [
      A && A.enabled ? { label: L('ปิดคำเชิญอัตโนมัติ', 'Turn off'), off: d.busy, go: function () { act.setAuto(false, Number(cap.value)); } }
        : { label: L('เปิดคำเชิญอัตโนมัติ', 'Turn on'), primary: true, off: d.busy || !A || !d.mailReady, why: d.mailReady ? null : L('ต้องตั้งค่าอีเมลก่อน', 'Set up mail first'), go: function () { act.setAuto(true, Number(cap.value)); } },
      { label: L('บันทึกเพดาน', 'Save cap'), off: d.busy || !A, go: function () { delete cap.dataset.dirty; act.setAuto(A.enabled, Number(cap.value)); } }
    ], 'get_auto, set_auto'));

    box.appendChild(card(L('คิวและคำเชิญ', 'Queue and invites'), w && A && !A.enabled ? 'warn' : 'ok', w && A && !A.enabled ? L('มีคนรอ', 'People waiting') : null, [
      [L('รอคิว', 'Waiting'), num(w) + (w ? L(' · นานสุด ', ' · longest ') + ago(now, f.oldestWait) : '')],
      [L('เชิญแล้ว ยังไม่โหลด', 'Invited, not downloaded'), num(f.invitedNoGet.length)],
      [L('โหลดแล้ว', 'Downloaded'), num(f.got)],
      [L('ลงทะเบียนใน 24 ชม.', 'Sign-ups in 24 h'), num(f.join24)]
    ], [
      { label: w ? L('ส่งคำเชิญ ', 'Invite ') + Math.min(20, w) + L(' คนแรก', ' first') : L('ส่งคำเชิญ', 'Invite'), primary: true, off: d.busy || !w || !d.mailReady, why: !w ? L('ไม่มีคนรอคิว', 'Nobody is waiting') : !d.mailReady ? L('ต้องตั้งค่าอีเมลก่อน', 'Set up mail first') : null, go: act.invite },
      { label: L('เปิดหน้าคิว', 'Open the queue'), go: function () { act.go('people'); } }
    ], 'queue, invite (20)'));

    box.appendChild(card(L('อีเมลคำเชิญ', 'Invite mail'), d.mailReady ? 'ok' : 'bad', d.mailReady ? L('พร้อมส่ง', 'Ready') : L('ยังส่งไม่ได้', 'Not ready'), [
      ['Gmail', d.mailReady ? L('ตั้งค่าแล้ว', 'set up') : L('ยังไม่ได้ตั้งค่า', 'not set up')],
      [L('ส่งจาก', 'Sends from'), d.mailFrom || '—'],
      [L('ข้อความคำเชิญ', 'Template'), d.hasTemplate ? L('ตั้งไว้แล้ว', 'set') : '—']
    ], [
      { label: L('ส่งอีเมลทดสอบถึงตัวเอง', 'Send a test to myself'), off: d.busy || !d.mailReady, go: act.testMail },
      { label: L('แก้ข้อความคำเชิญ', 'Edit the template'), go: function () { act.go('settings'); } }
    ], 'queue, test_mail'));

    var last = f.gotTimes && f.gotTimes.length ? f.gotTimes[f.gotTimes.length - 1] : null;
    var passes = f.gotTimes && d.firstDownload ? num(C.cnt(f.gotTimes, now - DAY, now + 1)) : '—';
    box.appendChild(card(L('ด่านดาวน์โหลด', 'Download gate'), 'unk', L('ยังตรวจไฟล์ไม่ได้', 'File not checked'), [
      [L('ลิงก์ที่ยังใช้ได้', 'Live links'), num(f.links)],
      [L('ลิงก์ที่ยกเลิกแล้ว', 'Revoked links'), num(f.revoked)],
      [L('ผ่านด่านล่าสุด', 'Last pass'), last !== null ? C.fWhen(last) + ' (' + ago(now, last) + ')' : '—'],
      [L('ผ่านด่านใน 24 ชม.', 'Passes in 24 h'), passes],
      [L('ไฟล์ติดตั้งพร้อมให้โหลด', 'Installer available'), '—']
    ], [{ label: L('ดูดาวน์โหลดรายชั่วโมงของวันนี้', 'Today’s downloads by hour'), go: function () { act.overview({ range: 'today', measure: 'got', compare: false }); } }], 'queue, stats'));

    box.appendChild(card(L('ทิกเก็ต', 'Tickets'), !T ? 'unk' : T.severe ? 'bad' : T.fresh ? 'warn' : 'ok', !T ? null : T.severe ? L('มี S1–S2', 'S1–S2 open') : T.fresh ? L('มีใบใหม่', 'New ones') : null, [
      [L('ใหม่ ยังไม่ได้ดู', 'New'), T ? num(T.fresh) : '—'],
      [L('กำลังทำ', 'In progress'), T ? num(T.doing) : '—'],
      [L('รอผู้แจ้ง', 'Waiting for reporter'), T ? num(T.waiting) : '—'],
      [L('แก้แล้ว รอปล่อย', 'Fix ready'), T ? num(T.ready) : '—'],
      [L('S1–S2 ที่ยังเปิด', 'Open S1–S2'), T ? num(T.severe) : '—']
    ], [{ label: L('เปิดหน้าทิกเก็ต', 'Open tickets'), go: function () { act.go('tickets', {}); } }], 'support-admin list'));

    var web = d.webError ? (d.webError === 'not_configured' ? 'off' : d.webError === 'loading' ? 'unk' : 'bad') : d.web ? 'ok' : 'unk';
    box.appendChild(card(L('สถิติเว็บ (Vercel)', 'Site statistics (Vercel)'), web, web === 'ok' ? L('เชื่อมแล้ว', 'Connected') : null, [
      [L('การเชื่อมต่อ', 'Connection'), d.web ? L('ใช้ได้', 'working') : d.webError === 'not_configured' ? L('ยังไม่มีค่าลับ', 'secret missing') : '—'],
      [L('ความละเอียด', 'Detail'), L('รายวัน (วันแบบ UTC)', 'daily (UTC days)')]
    ], [{ label: L('ลองเรียกใหม่', 'Try again'), go: act.refresh }], 'stats'));
  }

  function table(node, heads, rows) {
    node.textContent = '';
    node.appendChild(el('thead', null, [el('tr', null, heads.map(function (h) { return el('th', { scope: 'col', text: h }); }))]));
    node.appendChild(el('tbody', null, rows.map(function (r) { return el('tr', null, r.map(function (c, i) { return el(i ? 'td' : 'th', { scope: i ? null : 'row' }, [].concat(c)); })); })));
  }

  function jobs(f) {
    var A = f.auto, daily = function (th, utc) { return L('ทุกวัน ', 'daily ') + th + ' (' + utc + ' UTC)'; };
    function job(title, id) { return [title, el('br'), el('code', { text: id })]; }
    table($('ccJobs'), [L('งาน', 'Job'), L('รอบ', 'Schedule'), L('รอบล่าสุด', 'Last run'), L('ผล', 'Result')], [
      [job(L('ส่งคำเชิญอัตโนมัติ', 'Automatic invites'), 'alpha-auto-invite'), L('ทุก 5 นาที', 'every 5 minutes'), A && A.lastRun !== null ? C.fWhen(A.lastRun) : '—', !A || A.sent == null ? '—' : !A.enabled ? L('ปิดอยู่ ไม่ส่ง', 'off') : L('ส่ง ', 'sent ') + A.sent + L(' · ไม่ผ่าน ', ' · failed ') + num(A.failed)],
      [job(L('ลบข้อมูลสุขภาพแอปที่เกินอายุ', 'Prune app health data'), 'measure-health-prune'), daily('10:23', '03:23'), '—', '—'],
      [job(L('ลบข้อมูลการใช้งานที่เกินอายุ', 'Prune usage data'), 'measure-usage-prune'), daily('10:33', '03:33'), '—', '—'],
      [job(L('ลบรายการอุปกรณ์ที่เก่าเกิน', 'Prune old devices'), 'kohbor-devices-prune'), daily('10:43', '03:43'), '—', '—'],
      [job(L('ลบทิกเก็ตและรูปที่เกินอายุ', 'Prune old tickets and images'), 'support-prune'), daily('10:43', '03:43'), '—', '—']
    ]);
  }

  function gaps() {
    var fn = L('แก้ฟังก์ชัน', 'function change'), db = L('แก้ฐานข้อมูล', 'database change'), own = L('รอเจ้าของตัดสินใจ', 'owner decision');
    table($('ccGaps'), [L('อยากดูหรือสั่งอะไร', 'Wanted'), L('ต้องทำ', 'Needs')], [
      [L('ผู้เข้าชมเว็บรายชั่วโมง', 'Site visitors by hour'), fn],
      [L('ตรวจว่าไฟล์ติดตั้งพร้อมให้โหลด', 'Check that the installer is available'), fn],
      [L('ยกเลิกลิงก์ดาวน์โหลดทีละลิงก์', 'Revoke one download link'), fn],
      [L('สั่งรันคำเชิญอัตโนมัติทันที', 'Run automatic invites now'), fn],
      [L('ผลของงานตามเวลาทุกงาน', 'Results of every scheduled job'), db + ' + ' + fn],
      [L('ดาวน์โหลดเสร็จจริง ไม่ใช่แค่ผ่านด่าน', 'Finished downloads, not gate passes'), db + ' + ' + fn],
      [L('ดาวน์โหลดแยกตามชนิดลิงก์', 'Downloads by kind of link'), db],
      [L('เวลาดาวน์โหลดด้วยรหัสเชิญรุ่นเก่า', 'Times of old invite-code downloads'), db],
      [L('ยอดดาวน์โหลดอัปเดตในแอปตามเวลา', 'In-app update downloads over time'), db + ' + ' + fn],
      [L('จำนวนบัญชีแยกตามประเทศ', 'Accounts by country'), fn],
      [L('จำนวนคำขอต่อชั่วโมงของแต่ละบริการ', 'Requests per hour per service'), db + ' · ' + own],
      [L('สรุปสุขภาพแอปจากเครื่องผู้ใช้', 'App health summary'), fn + ' · ' + own],
      [L('สถิติการใช้งานแอป', 'App usage statistics'), own]
    ]);
  }

  function render(d) {
    if (!d) return;
    var now = Date.now(), f = facts(d, now), list = attention(d, f);
    var urgent = list.filter(function (x) { return x.lv !== 'info'; }).length;
    $('ccBadge').hidden = !urgent; $('ccBadge').textContent = urgent;
    $('ccNowTh').textContent = C.fHM(now); $('ccNowUtc').textContent = new Date(now).toISOString().slice(11, 16);
    var ul = $('ccAtt'); ul.textContent = '';
    if (!list.length) ul.appendChild(el('li', null, [mark('ok'), el('div', null, [el('p', { 'class': 't', text: L('ไม่มีอะไรต้องทำตอนนี้', 'Nothing needs you right now') })])]));
    list.forEach(function (x) {
      ul.appendChild(el('li', null, [mark(x.lv), el('div', null, [el('p', { 'class': 't' }, [el('span', { 'class': 'lv', text: level(x.lv) }), x.title]), el('p', { 'class': 'd', text: x.text })]), el('div', { 'class': 'acts' }, x.acts.map(button))]));
    });
    cards(d, f); jobs(f); gaps();
    var lg = $('ccLog'); lg.textContent = '';
    if (!d.log.length) lg.appendChild(el('li', null, [el('time', { text: '—' }), el('span', { text: L('ยังไม่ได้สั่งอะไรในรอบนี้', 'No action taken on this page yet') })]));
    d.log.forEach(function (x) { lg.appendChild(el('li', null, [el('time', { text: C.fHM(x.at) }), el('span', { text: x.text() })])); });
  }

  // Signed out: nothing of the account stays on the page.
  function clear() { ['ccAtt', 'ccCards', 'ccJobs', 'ccGaps', 'ccLog'].forEach(function (id) { $(id).textContent = ''; }); $('ccBadge').hidden = true; }

  return { render: render, clear: clear };
})();
