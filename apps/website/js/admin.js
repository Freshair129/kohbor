// Queue admin: Google sign-in through Supabase Auth (PKCE), then the alpha-admin function.
// A sign-in is kept in this browser for four hours, so a reload does not ask again; "Sign out" removes it.
// Only accounts listed in public.alpha_admins get any data back. No cookies, no tracking.
(function () {
  'use strict';
  var SB = 'https://wmmvawvfnwdfzxvumlfc.supabase.co';
  var KEY = 'sb_publishable_ReyVHSfs29Wzq_n49Pq_2A_y_A7qke9'; // publishable key, safe in a browser
  var VERIFIER = 'kohbor.admin.pkce';
  var SESSION = 'kohbor.admin.session';
  var KEEP_MS = 4 * 60 * 60 * 1000;
  var root = document.documentElement;
  var $ = function (id) { return document.getElementById(id); };
  var store = {
    get: function (s, k) { try { return s.getItem(k); } catch (e) { return null; } },
    set: function (s, k, v) { try { s.setItem(k, v); } catch (e) { /* private mode */ } },
    del: function (s, k) { try { s.removeItem(k); } catch (e) { /* private mode */ } }
  };
  var lang = store.get(window.localStorage, 'kohbor.lang') === 'en' ? 'en' : 'th';
  var T = {
    redirect: ['กำลังไปที่ Google…', 'Going to Google…'],
    loading: ['กำลังโหลด…', 'Loading…'],
    cancelled: ['เข้าสู่ระบบไม่สำเร็จ ลองใหม่อีกครั้ง', 'Sign-in failed. Try again.'],
    expired: ['หมดเวลาเข้าสู่ระบบ กดเข้าสู่ระบบอีกครั้ง', 'Your sign-in expired. Sign in again.'],
    forbidden: ['บัญชีนี้ไม่ใช่ผู้ดูแล', 'This account is not an admin.'],
    unavailable: ['ระบบไม่ตอบ ลองใหม่อีกครั้ง', 'The service did not answer. Try again.'],
    nocrypto: ['เบราว์เซอร์นี้ใช้ไม่ได้ ลองเบราว์เซอร์อื่น', 'This browser cannot sign in. Try another one.'],
    none: ['ไม่มีใครรอคิวอยู่', 'Nobody is waiting.'],
    copied: ['คัดลอกอีเมล {n} คนแล้ว วางในช่อง BCC ได้เลย', 'Copied {n} emails. Paste them into BCC.'],
    copyfail: ['คัดลอกอัตโนมัติไม่ได้ เลือกข้อความในช่องด้านล่างแล้วคัดลอกเอง', 'Could not copy. Select the text below and copy it.'],
    marked: ['บันทึกแล้ว: เชิญ {n} คน', 'Saved: {n} invited.'],
    invited: ['เชิญแล้ว', 'Invited'],
    waiting: ['รอคิว', 'Waiting'],
    doInvite: ['เชิญแล้ว', 'Mark invited'],
    undo: ['กลับเข้าคิว', 'Back to queue'],
    sendOne: ['ส่งคำเชิญ', 'Send invite'],
    resend: ['ส่งลิงก์ใหม่', 'Send new link'],
    confirmSend: ['ส่งอีเมลเชิญพร้อมลิงก์ดาวน์โหลดให้ {n} คน จาก Gmail ที่ตั้งไว้?', 'Email {n} people their own download link from the configured Gmail?'],
    confirmAuto: ['เปิดคำเชิญอัตโนมัติ? ระบบจะส่งอีเมลเชิญคนในคิวเองทุก 5 นาที ไม่เกิน {n} คนต่อ 24 ชั่วโมง', 'Turn on automatic invites? Up to {n} people per 24 hours will be emailed without asking.'],
    confirmResend: ['ส่งลิงก์ใหม่ให้คนนี้? ลิงก์เก่าของเขาจะใช้ไม่ได้อีก', 'Send this person a new link? Their old link will stop working.'],
    sending: ['กำลังส่ง… {n} คน', 'Sending… {n} left'],
    sentAll: ['ส่งคำเชิญแล้ว {n} คน', 'Sent {n} invites.'],
    sentSome: ['ส่งแล้ว {n} คน บางคนส่งไม่สำเร็จ (ยังอยู่ในคิว ลองใหม่ได้)', 'Sent {n}. Some could not be sent and stay in the queue; try again.'],
    mail_not_configured: ['ยังไม่ได้ตั้งค่า Gmail', 'Gmail is not set up.'],
    mail_login: ['Gmail ไม่ยอมให้เข้าสู่ระบบ ตรวจ App Password ใน Supabase Secrets', 'Gmail refused the sign-in. Check the App Password in Supabase Secrets.'],
    mail_failed: ['ส่งอีเมลไม่สำเร็จ ลองใหม่อีกครั้ง', 'Sending failed. Try again.'],
    bad_request: ['ข้อมูลไม่ถูกต้อง', 'That was not accepted.'],
    tplSaved: ['บันทึกเทมเพลตแล้ว', 'Template saved.'],
    tplNeedsLink: ['เนื้อหาต้องมี {link}', 'The body must contain {link}.'],
    testSent: ['ส่งอีเมลทดสอบแล้ว ดูในกล่องจดหมายของคุณ', 'Test sent. Check your inbox.'],
    autoSaved: ['บันทึกการตั้งค่าคำเชิญอัตโนมัติแล้ว', 'Automatic invite settings saved.'],
    autoBadCap: ['จำนวนต้องอยู่ระหว่าง 1 ถึง 400', 'The daily cap must be between 1 and 400.'],
    autoNever: ['ยังไม่มีการทำงาน', 'No run yet'],
    byHand: ['บันทึกเอง', 'By hand'],
    notRecorded: ['ไม่ได้บันทึก', 'Not recorded'],
    downloadsShort: ['ดาวน์โหลด', 'Downloads']
  };
  function t(k, n) { return T[k][lang === 'th' ? 0 : 1].replace('{n}', String(n)); }
  var shown = null;
  function say(k) { shown = k; $('adMsg').textContent = k ? t(k) : ''; }

  var session = null, renewing = null, token = null, queue = [], links = [], batch = [], batchNote = null, mailReady = false, mailFrom = '', busy = false, autoBusy = false;
  var notes = {};
  // Download times (all of them), site statistics (for the range in view), tickets and the invite job.
  var events = null, firstDownload = null, web = null, webError = 'loading', statsOld = false, webSeq = 0;
  var auto = null, tickets = null, hasTemplate = false, actionLog = [];

  function setLang(l) {
    lang = l; window.KohborCharts.setLang(l); root.dataset.lang = l; root.lang = l; store.set(window.localStorage, 'kohbor.lang', l);
    Array.prototype.forEach.call(document.querySelectorAll('[data-set-lang]'), function (b) { b.setAttribute('aria-pressed', String(b.dataset.setLang === l)); });
    if (shown) say(shown);
    if (batchNote) $('adBatchMsg').textContent = t(batchNote[0], batchNote[1]);
    Object.keys(notes).forEach(function (id) { if (notes[id]) $(id).textContent = t(notes[id][0], notes[id][1]); });
    render();
    showUntil();
    preview();
    window.KohborTickets.setLang(l);
  }
  Array.prototype.forEach.call(document.querySelectorAll('[data-set-lang]'), function (b) { b.addEventListener('click', function () { setLang(b.dataset.setLang); }); });

  function b64url(bytes) {
    var s = ''; for (var i = 0; i < bytes.length; i++) s += String.fromCharCode(bytes[i]);
    return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  }
  function fmt(iso) {
    var d = new Date(iso); if (isNaN(d)) return '';
    return d.toLocaleString(lang === 'th' ? 'th-TH' : 'en-GB', { dateStyle: 'medium', timeStyle: 'short' });
  }
  function note(k, n) { batchNote = k ? [k, n] : null; $('adBatchMsg').textContent = k ? t(k, n) : ''; }

  function readSession() {
    try {
      var s = JSON.parse(store.get(window.localStorage, SESSION));
      return s && s.until > Date.now() && typeof s.refresh === 'string' ? s : null;
    } catch (e) { return null; }
  }
  function keep(answer, until) {
    session = { access: answer.access_token, refresh: answer.refresh_token, expires: Date.now() + (Number(answer.expires_in) || 3600) * 1000, until: until };
    token = session.access;
    store.set(window.localStorage, SESSION, JSON.stringify(session));
  }
  function authPost(path, body, bearer) {
    var headers = { 'content-type': 'application/json', apikey: KEY };
    if (bearer) headers.authorization = 'Bearer ' + bearer;
    return fetch(SB + '/auth/v1/' + path, { method: 'POST', headers: headers, body: JSON.stringify(body), credentials: 'omit' });
  }
  // A usable access token, renewed when it is near its end. Another tab may have renewed it first.
  function fresh() {
    if (!session || session.until <= Date.now()) return Promise.reject(new Error('expired'));
    var other = readSession();
    if (other && other.expires > session.expires) { session = other; token = other.access; }
    if (session.expires - Date.now() > 60000) return Promise.resolve();
    if (renewing) return renewing;
    renewing = authPost('token?grant_type=refresh_token', { refresh_token: session.refresh }).then(function (res) {
      return res.json().catch(function () { return {}; }).then(function (s) {
        if (!res.ok || typeof s.access_token !== 'string') throw new Error(res.status >= 500 ? 'unavailable' : 'expired');
        keep(s, session.until);
      });
    }, function () { throw new Error('unavailable'); }).then(function () { renewing = null; }, function (e) { renewing = null; throw e; });
    return renewing;
  }

  function signedOut(k) {
    session = null; store.del(window.localStorage, SESSION);
    window.KohborTickets.clear();
    window.KohborCommand.clear();
    events = null; firstDownload = null; web = null; webError = 'loading'; auto = null; tickets = null; actionLog = []; queue = []; links = []; webSeq++;
    token = null; $('adPanel').hidden = true; $('adSignin').hidden = false; $('adGoogle').disabled = false; say(k);
  }

  function call(body, fn) {
    return fresh().then(function () { return send(body, fn || 'alpha-admin'); });
  }
  function send(body, fn) {
    return fetch(SB + '/functions/v1/' + fn, {
      method: 'POST',
      headers: { 'content-type': 'application/json', apikey: KEY, authorization: 'Bearer ' + token },
      body: JSON.stringify(body),
      credentials: 'omit'
    }).then(function (r) {
      return r.json().catch(function () { return {}; }).then(function (b) {
        if (r.ok) return b;
        var known = { mail_not_configured: 1, mail_login: 1, mail_failed: 1, bad_request: 1, not_found: 1, conflict: 1 };
        var error = new Error(r.status === 401 ? 'expired' : r.status === 403 ? 'forbidden' : known[b && b.error] ? b.error : 'unavailable');
        error.reason = b && b.reason;
        throw error;
      });
    }, function () { throw new Error('unavailable'); });
  }
  function fail(e) {
    var k = e && e.message;
    if (k === 'expired' || k === 'forbidden') signedOut(k); else say('unavailable');
  }
  // A status line under one section, kept across language switches.
  function noteIn(id, k, n) { notes[id] = k ? [k, n] : null; $(id).textContent = k ? t(k, n) : ''; }
  function failIn(id) {
    return function (e) {
      var k = e && e.message;
      if (k === 'expired' || k === 'forbidden') { signedOut(k); return; }
      noteIn(id, T[k] ? k : 'unavailable');
    };
  }

  // The same three fields the server fills in; any other {…} goes out exactly as typed.
  function preview() {
    var sample = { name: lang === 'th' ? 'สมชาย ใจดี' : 'Alex Sample', email: 'tester@example.com', link: 'https://kohbor-site-prototype.vercel.app/get.html#' + (lang === 'th' ? 'ลิงก์เฉพาะคน' : 'personal-link') };
    var subject = $('adSubject').value, body = $('adBody').value, unknown = [];
    function fill(text) { return text.replace(/\{(name|email|link)\}/g, function (_, k) { return sample[k]; }); }
    ((subject + ' ' + body).match(/\{[^{}]*\}/g) || []).forEach(function (m) {
      if (!/^\{(name|email|link)\}$/.test(m) && unknown.indexOf(m) < 0) unknown.push(m);
    });
    $('adPvSubject').textContent = fill(subject);
    $('adPvBody').textContent = fill(body);
    $('adPvFrom').textContent = mailFrom ? 'เกาะเบาะ Kohbor <' + mailFrom + '>' : '—';
    $('adTplWarn').hidden = !unknown.length;
    $('adTplWarn').textContent = unknown.length ? (lang === 'th' ? 'ระบบไม่รู้จัก จะถูกส่งไปทั้งอย่างนั้น: ' : 'Not recognised, will be sent as typed: ') + unknown.join(' ') : '';
    Array.prototype.forEach.call(document.querySelectorAll('.ad-sender'), function (p) {
      p.hidden = !mailFrom; p.querySelector('b').textContent = mailFrom;
    });
  }
  ['adSubject', 'adBody'].forEach(function (id) { $(id).addEventListener('input', preview); });

  function load() {
    say('loading');
    return call({ action: 'queue' }).then(function (b) {
      queue = Array.isArray(b.queue) ? b.queue : [];
      links = Array.isArray(b.links) ? b.links : [];
      mailReady = b.mail_ready === true;
      mailFrom = typeof b.mail_from === 'string' ? b.mail_from : '';
      if (b.template && !$('adSubject').dataset.loaded) {
        $('adSubject').value = b.template.subject || '';
        $('adBody').value = b.template.body || '';
        $('adSubject').dataset.loaded = '1';
      }
      hasTemplate = !!(b.template && b.template.subject && b.template.body);
      preview();
      $('adSignin').hidden = true; $('adPanel').hidden = false;
      showUntil();
      say(null); render(); loadStats(); loadEvents(); loadTicketSummary();
      return call({ action: 'get_auto' }).then(function (settings) {
        renderAuto(settings.auto_invite);
        render();
      });
    }).catch(fail);
  }

  function renderAuto(settings) {
    if (!settings) return;
    auto = settings;
    $('adAutoEnabled').checked = settings.enabled === true;
    $('adAutoCap').value = String(Number(settings.daily_cap) || 20);
    $('adAutoLastRun').textContent = settings.last_run_at ? fmt(settings.last_run_at) : t('autoNever');
    $('adAutoSent').textContent = settings.last_sent == null ? '—' : String(settings.last_sent);
    $('adAutoFailed').textContent = settings.last_failed == null ? '—' : String(settings.last_failed);
    $('adAutoError').textContent = settings.last_error || '—';
  }

  function render() {
    if (!token) return;
    var waiting = queue.filter(function (q) { return !q.invited_at; });
    $('adMailSetup').hidden = mailReady;
    $('adSend').disabled = !mailReady || busy || !waiting.length;
    $('adTest').disabled = !mailReady || busy;
    $('adAutoEnabled').disabled = autoBusy;
    $('adAutoCap').disabled = autoBusy;
    $('adAutoSave').disabled = autoBusy;
    window.KohborDash.render({ queue: queue, links: links, events: events, firstDownload: firstDownload, web: web, webError: webError, statsOld: statsOld });
    renderCommand();
    var body = $('adRows'); body.textContent = '';
    var shownRows = queue.filter(matches);
    $('fCount').textContent = shownRows.length + ' / ' + queue.length;
    // Senders are numbered in the order they were first used, over the whole queue, so a filter does not renumber them.
    var senders = [];
    queue.filter(function (q) { return q.sent_from; })
      .sort(function (x, y) { return Date.parse(x.invited_at || x.joined_at) - Date.parse(y.invited_at || y.joined_at); })
      .forEach(function (q) { if (senders.indexOf(q.sent_from) < 0) senders.push(q.sent_from); });
    function label(address) { return 'Mail ' + ('0' + (senders.indexOf(address) + 1)).slice(-2); }
    $('fSenders').textContent = senders.map(function (a) { return label(a) + ' = ' + a; }).join(' · ');
    function node(tag, cls, text) { var e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; }
    function when(iso) {
      var d = new Date(iso); if (!iso || isNaN(d)) return null;
      var opt = { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' };
      if (d.getFullYear() !== new Date().getFullYear()) opt.year = '2-digit';
      var e = node('time', null, d.toLocaleString(lang === 'th' ? 'th-TH' : 'en-GB', opt));
      e.dateTime = iso; e.title = fmt(iso);
      return e;
    }
    function sender(q) {
      if (!q.invited_at) return null;
      if (q.sent_from) {
        var e = node('span', 'ad-from', label(q.sent_from)), full = (lang === 'th' ? 'ส่งจาก ' : 'Sent from ') + q.sent_from;
        e.title = full; e.appendChild(node('span', 'ad-sr', ' (' + full + ')'));
        return e;
      }
      // An older server does not say whether a mail link exists; show nothing rather than guess.
      if (q.mailed == null) return null;
      return node('span', 'ad-muted', q.mailed ? t('notRecorded') : t('byHand'));
    }
    shownRows.forEach(function (q) {
      var tr = document.createElement('tr');
      function cell(cls, content) {
        var td = node('td', cls);
        if (content != null) td.appendChild(typeof content === 'string' ? document.createTextNode(content) : content);
        tr.appendChild(td); return td;
      }
      // Second lines, shown when the screen is too narrow for their own columns.
      function sub(td, parts) {
        var line = node('span', 'ad-sub');
        parts.filter(Boolean).forEach(function (p, i) { if (i) line.appendChild(document.createTextNode(' · ')); line.appendChild(typeof p === 'string' ? document.createTextNode(p) : p); });
        td.appendChild(line);
      }
      cell('num c-no', String(q.queue_no));
      var mail = cell('email c-email', node('span', 'ad-cut', q.email || '—'));
      mail.title = q.email || ''; sub(mail, [q.name, when(q.joined_at)]);
      cell('c-name', q.name || '—').title = q.name || '';
      cell('num c-joined', when(q.joined_at));
      var st = cell('c-status', node('span', 'ad-pill' + (q.invited_at ? ' on' : ''), q.invited_at ? t('invited') : t('waiting')));
      if (q.invited_at) sub(st, [when(q.invited_at), sender(q)]);
      cell('num c-inv', when(q.invited_at));
      cell('c-from', sender(q));
      var dl = cell('num c-dl', String(Number(q.downloads) || 0)); dl.dataset.label = t('downloadsShort');
      var acts = node('div', 'ad-acts'); cell('c-act', acts);
      if (mailReady && q.email) {
        var s1 = node('button', 'ad-btn ad-small', q.invited_at ? t('resend') : t('sendOne'));
        s1.type = 'button'; s1.disabled = busy;
        s1.addEventListener('click', function () {
          if (q.invited_at && !window.confirm(t('confirmResend'))) return;
          sendInvites([q.user_id]);
        });
        acts.appendChild(s1);
      }
      var b = node('button', 'ad-btn ad-quiet ad-small', q.invited_at ? t('undo') : t('doInvite'));
      b.type = 'button';
      b.addEventListener('click', function () { setInvited([q.user_id], !q.invited_at, b); });
      acts.appendChild(b);
      body.appendChild(tr);
    });
    $('adEmpty').hidden = queue.length > 0;
  }

  function matches(q) {
    var status = $('fStatus').value, day = $('fDate').value, text = $('fText').value.trim().toLowerCase();
    var got = Number(q.downloads) > 0;
    if (status === 'waiting' && (q.invited_at || got)) return false;
    if (status === 'invited' && (!q.invited_at || got)) return false;
    if (status === 'got' && !got) return false;
    if (day && window.KohborDash.key(q.joined_at) !== day && !(q.invited_at && window.KohborDash.key(q.invited_at) === day)) return false;
    return !text || ((q.email || '') + ' ' + (q.name || '')).toLowerCase().indexOf(text) >= 0;
  }

  // Site statistics for the range in view. An older server answers bad_request; the rest of the page still works.
  function loadStats() {
    var seq = ++webSeq;
    web = null; webError = 'loading'; render();
    return call({ action: 'stats', since: window.KohborDash.webSince().toISOString() }).then(function (b) {
      if (seq !== webSeq) return;
      web = b.analytics || null; webError = web ? null : b.analytics_error || 'failed'; statsOld = false; render();
    }, function (e) {
      var k = e && e.message;
      if (k === 'expired' || k === 'forbidden') { signedOut(k); return; }
      if (seq !== webSeq) return;
      web = null; webError = 'failed'; statsOld = true; render();
    });
  }
  // Every download time the server has (the log began on 2026-12-23). The lifetime total minus these is the
  // number with no time, so none may be cut off.
  function loadEvents() {
    return call({ action: 'stats', since: '2026-01-01T00:00:00.000Z' }).then(function (b) {
      events = Array.isArray(b.downloads) ? b.downloads : []; firstDownload = b.first_download || null; render();
    }, function (e) {
      var k = e && e.message;
      if (k === 'expired' || k === 'forbidden') { signedOut(k); return; }
      events = null; firstDownload = null; render();
    });
  }
  // Counts for the command center. A failure leaves them unknown and the rest of the page as it is.
  function loadTicketSummary() {
    return call({ action: 'list' }, 'support-admin').then(function (b) {
      tickets = Array.isArray(b.tickets) ? b.tickets : null; render();
    }, function () { tickets = null; render(); });
  }

  function renderCommand() {
    window.KohborCommand.render({
      queue: queue, links: links, auto: auto, events: events, firstDownload: firstDownload, web: web, webError: webError,
      mailReady: mailReady, mailFrom: mailFrom, hasTemplate: hasTemplate, tickets: tickets, log: actionLog, busy: busy || autoBusy,
      actions: actions
    });
  }
  function record(th, en) { actionLog.unshift({ at: Date.now(), text: function () { return lang === 'th' ? th : en; } }); }
  function commandNote(k, n) { noteIn('ccMsg', k, n); }
  var actions = {
    setAuto: function (enabled, cap) {
      if (!Number.isInteger(cap) || cap < 1 || cap > 400) { commandNote('autoBadCap'); return; }
      var turningOn = enabled && !(auto && auto.enabled);
      if (turningOn && !window.confirm(t('confirmAuto', cap))) return;
      autoBusy = true; render();
      call({ action: 'set_auto', enabled: enabled, daily_cap: cap }).then(function (b) {
        renderAuto(b.auto_invite);
        record('ตั้งคำเชิญอัตโนมัติ: ' + (enabled ? 'เปิด' : 'ปิด') + ' เพดาน ' + cap, 'Automatic invites: ' + (enabled ? 'on' : 'off') + ', cap ' + cap);
        commandNote('autoSaved');
      }, failIn('ccMsg')).then(function () { autoBusy = false; render(); });
    },
    invite: function () {
      var ids = queue.filter(function (q) { return !q.invited_at && q.email; }).slice(0, 20).map(function (q) { return q.user_id; });
      if (!ids.length) { commandNote('none'); return; }
      if (!window.confirm(t('confirmSend', ids.length))) return;
      sendInvites(ids, 'ccMsg', function (sent, failedCount) { record('ส่งคำเชิญ ' + sent + ' คน' + (failedCount ? ' (ส่งไม่สำเร็จบางคน)' : ''), 'Sent ' + sent + ' invites' + (failedCount ? ' (some failed)' : '')); });
    },
    testMail: function () {
      call({ action: 'test_mail' }).then(function () { record('ส่งอีเมลทดสอบถึงตัวเอง', 'Sent a test mail'); commandNote('testSent'); render(); }, failIn('ccMsg'));
    },
    refresh: function () { commandNote(null); load(); },
    go: function (tab, filter) {
      if (tab === 'tickets') {
        ['tkStatus', 'tkDomain', 'tkType', 'tkSeverity'].forEach(function (id) { $(id).value = ''; });
        $('tkUnassigned').checked = false;
        if (filter && filter.status) $('tkStatus').value = filter.status;
      }
      document.querySelector('[data-tab="' + tab + '"]').click(); window.scrollTo(0, 0);
    },
    overview: function (patch) { actions.go('overview'); window.KohborDash.show(patch); }
  };

  function press(selector, attr, value) {
    Array.prototype.forEach.call(document.querySelectorAll(selector), function (b) { b.setAttribute('aria-pressed', String(b.getAttribute(attr) === value)); });
  }
  Array.prototype.forEach.call(document.querySelectorAll('[data-tab]'), function (b) {
    b.addEventListener('click', function () {
      var tab = b.getAttribute('data-tab'); press('[data-tab]', 'data-tab', tab);
      document.querySelector('.ad-main').dataset.tab = tab;
      Array.prototype.forEach.call(document.querySelectorAll('[data-pane]'), function (p) { p.hidden = p.getAttribute('data-pane') !== tab; });
      render();
      if (tab === 'tickets') window.KohborTickets.load();
    });
  });
  ['fStatus', 'fDate', 'fText'].forEach(function (id) { $(id).addEventListener('input', render); });

  function setInvited(ids, invited, btn) {
    if (btn) btn.disabled = true;
    return call({ action: 'set_invited', users: ids, invited: invited }).then(function (b) {
      var rows = Array.isArray(b.changed) ? b.changed : [];
      var changed = {};
      rows.forEach(function (c) { changed[c.user_id] = c.invited_at; });
      queue.forEach(function (q) { if (Object.prototype.hasOwnProperty.call(changed, q.user_id)) q.invited_at = changed[q.user_id]; });
      render();
      return rows.length;
    }).catch(function (e) { if (btn) btn.disabled = false; fail(e); return -1; });
  }

  $('adCopy').addEventListener('click', function () {
    var n = Math.max(1, Math.min(500, parseInt($('adCount').value, 10) || 0));
    var pick = queue.filter(function (q) { return !q.invited_at && q.email; }).slice(0, n);
    var box = $('adEmails');
    if (!pick.length) { batch = []; $('adMark').disabled = true; box.hidden = true; note('none'); return; }
    batch = pick.map(function (q) { return q.user_id; });
    var text = pick.map(function (q) { return q.email; }).join(', ');
    box.value = text; box.hidden = false;
    $('adMark').disabled = false;
    var copyFail = function () { box.focus(); box.select(); note('copyfail'); };
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(function () { note('copied', pick.length); }, copyFail);
    } else { copyFail(); }
  });

  $('adMark').addEventListener('click', function () {
    if (!batch.length) return;
    var btn = $('adMark');
    setInvited(batch, true, btn).then(function (n) {
      if (n < 0) return;
      batch = []; btn.disabled = true; $('adEmails').hidden = true; note('marked', n);
    });
  });

  // Send in groups of 20 (the function's limit per request), one group after another.
  function sendInvites(ids, noteId, done) {
    var out = noteId || 'adSendMsg';
    if (busy || !ids.length) return;
    busy = true; render();
    var sent = 0, failed = 0, rest = ids.slice();
    function next() {
      if (!rest.length) return Promise.resolve();
      var group = rest.splice(0, 20);
      noteIn(out, 'sending', rest.length + group.length);
      return call({ action: 'invite', users: group }).then(function (b) {
        var changed = {};
        (b.changed || []).forEach(function (c) { changed[c.user_id] = c.invited_at; });
        queue.forEach(function (q) { if (Object.prototype.hasOwnProperty.call(changed, q.user_id)) q.invited_at = changed[q.user_id]; });
        sent += (b.sent || []).length; failed += (b.failed || []).length;
        render();
        if ((b.failed || []).length) { failed += rest.length; rest = []; return; }
        return next();
      });
    }
    next().then(function () {
      noteIn(out, failed ? 'sentSome' : 'sentAll', sent);
      if (done) done(sent, failed);
    }, failIn(out)).then(function () { busy = false; load(); });
  }

  $('adSend').addEventListener('click', function () {
    var n = Math.max(1, Math.min(200, parseInt($('adSendCount').value, 10) || 0));
    var ids = queue.filter(function (q) { return !q.invited_at && q.email; }).slice(0, n).map(function (q) { return q.user_id; });
    if (!ids.length) { noteIn('adSendMsg', 'none'); return; }
    if (!window.confirm(t('confirmSend', ids.length))) return;
    sendInvites(ids);
  });

  $('adSaveTpl').addEventListener('click', function () {
    var subject = $('adSubject').value.trim(), body = $('adBody').value;
    if (body.indexOf('{link}') < 0) { noteIn('adTplMsg', 'tplNeedsLink'); return; }
    var btn = $('adSaveTpl'); btn.disabled = true;
    call({ action: 'set_template', subject: subject, body: body }).then(function () { noteIn('adTplMsg', 'tplSaved'); }, failIn('adTplMsg'))
      .then(function () { btn.disabled = false; });
  });

  $('adTest').addEventListener('click', function () {
    var subject = $('adSubject').value.trim(), body = $('adBody').value;
    if (body.indexOf('{link}') < 0) { noteIn('adTplMsg', 'tplNeedsLink'); return; }
    var btn = $('adTest'); btn.disabled = true;
    // Save first, so the test shows exactly what is on screen.
    call({ action: 'set_template', subject: subject, body: body }).then(function () { return call({ action: 'test_mail' }); }).then(function () { noteIn('adTplMsg', 'testSent'); }, failIn('adTplMsg'))
      .then(function () { btn.disabled = !mailReady; });
  });

  $('adRefresh').addEventListener('click', function () { load(); if (document.querySelector('.ad-main').dataset.tab === 'tickets') window.KohborTickets.load(); });

  window.KohborDash.init({ onRange: function () { if (token) loadStats(); } });
  window.KohborTickets.init({ call: function (body) { return call(body, 'support-admin'); }, signedOut: signedOut, lang: lang });

  $('adAutoSave').addEventListener('click', function () {
    var cap = Number($('adAutoCap').value);
    if (!Number.isInteger(cap) || cap < 1 || cap > 400) { noteIn('adAutoMsg', 'autoBadCap'); return; }
    autoBusy = true; render();
    call({ action: 'set_auto', enabled: $('adAutoEnabled').checked, daily_cap: cap })
      .then(function (b) { renderAuto(b.auto_invite); noteIn('adAutoMsg', 'autoSaved'); }, failIn('adAutoMsg'))
      .then(function () { autoBusy = false; render(); });
  });

  function showUntil() {
    if (!session) return;
    var time = new Date(session.until).toLocaleTimeString(lang === 'th' ? 'th-TH' : 'en-GB', { hour: '2-digit', minute: '2-digit' });
    $('adUntil').textContent = time;
  }
  $('adSignout').addEventListener('click', function () {
    var bearer = token;
    signedOut(null);
    if (bearer) authPost('logout?scope=local', {}, bearer).catch(function () { /* the stored copy is already gone */ });
  });
  // Four hours after the sign-in the page closes itself, also when left open.
  setInterval(function () { if (session && session.until <= Date.now()) signedOut('expired'); }, 30000);

  $('adGoogle').addEventListener('click', function () {
    if (!window.crypto || !crypto.subtle) { say('nocrypto'); return; }
    var verifier = b64url(crypto.getRandomValues(new Uint8Array(48)));
    store.set(window.sessionStorage, VERIFIER, verifier);
    $('adGoogle').disabled = true; say('redirect');
    crypto.subtle.digest('SHA-256', new TextEncoder().encode(verifier)).then(function (d) {
      location.assign(SB + '/auth/v1/authorize?provider=google' +
        '&redirect_to=' + encodeURIComponent(location.origin + location.pathname) +
        '&code_challenge=' + b64url(new Uint8Array(d)) + '&code_challenge_method=s256');
    }).catch(function () { $('adGoogle').disabled = false; say('nocrypto'); });
  });

  setLang(lang);
  // Times, waits and the job warning move on while the tab is open.
  setInterval(function () { if (token) renderCommand(); }, 60000);

  // Coming back from Google.
  var q = new URLSearchParams(location.search);
  var code = q.get('code');
  var failed = q.get('error') || q.get('error_description');
  if (code || failed || location.hash.indexOf('error') >= 0) history.replaceState(null, '', location.pathname);
  if (failed || (!code && location.hash.indexOf('error') >= 0)) { say('cancelled'); return; }
  if (!code) {
    session = readSession();
    if (session) { token = session.access; $('adGoogle').disabled = true; say('loading'); load(); }
    return;
  }
  var verifier = store.get(window.sessionStorage, VERIFIER);
  store.del(window.sessionStorage, VERIFIER);
  if (!verifier) { say('expired'); return; }
  $('adGoogle').disabled = true; say('loading');
  fetch(SB + '/auth/v1/token?grant_type=pkce', {
    method: 'POST',
    headers: { 'content-type': 'application/json', apikey: KEY },
    body: JSON.stringify({ auth_code: code, code_verifier: verifier }),
    credentials: 'omit'
  }).then(function (res) {
    return res.json().catch(function () { return {}; }).then(function (s) {
      if (!res.ok || !s || typeof s.access_token !== 'string') throw new Error('expired');
      keep(s, Date.now() + KEEP_MS);
      return load();
    });
  }).catch(function (e) { signedOut(e && e.message === 'expired' ? 'expired' : 'unavailable'); });
})();
