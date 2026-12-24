// Support tickets tab of the queue admin page, backed by the support-admin function. admin.js owns the sign-in
// and calls init, load, setLang and clear. Everything a reporter wrote goes in with textContent: no HTML, no
// Markdown, no links.
window.KohborTickets = (function () {
  'use strict';
  var $ = function (id) { return document.getElementById(id); };
  var LABELS = {
    status: { new: ['ใหม่', 'New'], triaged: ['รอคิวแก้', 'Triaged'], in_progress: ['กำลังทำ', 'In progress'], waiting_reporter: ['รอผู้แจ้ง', 'Waiting for reporter'], fix_ready: ['แก้แล้ว รอปล่อย', 'Fix ready'], closed: ['ปิดแล้ว', 'Closed'] },
    reason: { fixed: ['แก้แล้ว', 'Fixed'], answered: ['ตอบแล้ว', 'Answered'], declined: ['ไม่ทำ', 'Declined'], duplicate: ['ซ้ำ', 'Duplicate'], cannot_reproduce: ['ทำซ้ำไม่ได้', 'Cannot reproduce'], no_reply: ['ไม่มีคำตอบ', 'No reply'] },
    type: { bug: ['แจ้งบั๊ก', 'Bug'], suggestion: ['ข้อเสนอแนะ', 'Suggestion'], help: ['ขอความช่วยเหลือ', 'Help'] },
    rule: {
      bad_transition: ['เปลี่ยนสถานะแบบนี้ไม่ได้', 'That status change is not allowed.'],
      need_domain: ['ต้องเลือกโดเมนก่อน', 'Choose a domain first.'],
      need_close_reason: ['ต้องเลือกเหตุผลที่ปิด', 'Choose a close reason.'],
      not_closed: ['เหตุผลและเลขซ้ำใช้ได้เมื่อปิดเท่านั้น', 'Reason and duplicate apply only to a closed ticket.'],
      need_fixed_in: ['ต้องระบุเวอร์ชันที่แก้', 'Fill in the version that has the fix.'],
      need_public_reply: ['ปฏิเสธต้องตอบผู้แจ้งก่อน', 'Declining needs a public reply first.'],
      too_early: ['ปิดแบบไม่มีคำตอบได้หลังรอผู้แจ้ง 14 วัน', '"No reply" needs 14 days of waiting for the reporter.'],
      no_severity: ['ข้อเสนอแนะไม่มีความรุนแรง', 'A suggestion has no severity.'],
      bad_assignee: ['ผู้รับต้องเป็นผู้ดูแล', 'The assignee must be an admin.'],
      bad_duplicate: ['เลขทิกเก็ตต้นฉบับไม่ถูกต้อง', 'The original ticket number is not valid.']
    }
  };
  var TEXT = {
    loading: ['กำลังโหลด…', 'Loading…'], empty: ['ไม่มีทิกเก็ต', 'No tickets.'], saved: ['บันทึกแล้ว', 'Saved.'], sent: ['ส่งแล้ว', 'Sent.'],
    nothing: ['ไม่มีอะไรเปลี่ยน', 'Nothing changed.'], not_found: ['ไม่พบทิกเก็ต', 'Ticket not found.'], bad_request: ['ข้อมูลไม่ถูกต้อง', 'That was not accepted.'],
    conflict: ['ทำไม่ได้ในตอนนี้', 'Not possible now.'], unavailable: ['ระบบไม่ตอบ ลองใหม่อีกครั้ง', 'The service did not answer. Try again.'],
    all: ['ทั้งหมด', 'All'], none: ['—', '—'], unassigned: ['ยังไม่มีผู้รับ', 'Unassigned'], noDomain: ['รอคัดแยก', 'Needs triage'],
    noDiag: ['ไม่ได้แนบ', 'Not attached'], noImages: ['ไม่มีภาพ', 'No images'], image: ['ดูภาพ', 'Show image'], pub: ['ถึงผู้แจ้ง', 'Public reply'],
    internal: ['บันทึกภายใน (ผู้แจ้งไม่เห็น)', 'Internal note (hidden from the reporter)'], reporter: ['ผู้แจ้ง', 'Reporter'], staff: ['ผู้ดูแล', 'Staff'],
    confirmDelete: ['ลบ {n} พร้อมข้อความและภาพทั้งหมด? กู้คืนไม่ได้', 'Delete {n} with all its messages and images? This cannot be undone.'],
    confirmDeleteUser: ['ลบทุกทิกเก็ตของ {n}? กู้คืนไม่ได้', 'Delete every ticket of {n}? This cannot be undone.']
  };
  var NEXT = { new: ['triaged', 'waiting_reporter', 'closed'], triaged: ['in_progress', 'waiting_reporter', 'closed'], in_progress: ['fix_ready', 'waiting_reporter', 'triaged', 'closed'], waiting_reporter: ['triaged', 'closed'], fix_ready: ['in_progress', 'closed'], closed: [] };
  var DOMAINS = ['account', 'banner-lab', 'commerce', 'events-audio', 'governance', 'host-core', 'local-voice', 'online-services', 'packs', 'release-ops', 'ui-overlay', 'vision-risk'];

  var api = null, lang = 'th', rows = null, open = null, listSeq = 0, openSeq = 0, msg = null, editMsg = null;

  function pick(pair) { return pair[lang === 'th' ? 0 : 1]; }
  function t(key, n) { return pick(TEXT[key]).replace('{n}', String(n)); }
  function label(group, value) { return LABELS[group][value] ? pick(LABELS[group][value]) : String(value || '—'); }
  function node(tag, cls, text) { var e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; }
  function fmt(iso) { var d = new Date(iso); return !iso || isNaN(d) ? '—' : d.toLocaleString(lang === 'th' ? 'th-TH' : 'en-GB', { dateStyle: 'medium', timeStyle: 'short' }); }
  function options(id, list, value) {
    var s = $(id); s.textContent = '';
    list.forEach(function (o) { var e = node('option', null, o[1]); e.value = o[0]; s.appendChild(e); });
    s.value = value == null ? '' : value;
  }
  function choices(group, values, first) { return (first ? [first] : []).concat(values.map(function (v) { return [v, group ? label(group, v) : v]; })); }
  function say(key) { msg = key; $('tkMsg').textContent = key ? t(key) : ''; }
  function sayEdit(key, rule) { editMsg = key ? [key, rule] : null; $('tkEditMsg').textContent = !key ? '' : rule ? label('rule', rule) : t(key); }
  function fail(e, edit) {
    var k = e && e.message;
    if (k === 'expired' || k === 'forbidden') { api.signedOut(k); return; }
    k = TEXT[k] ? k : 'unavailable';
    if (edit) sayEdit(k, e && e.reason); else say(k);
  }

  function filterOptions() {
    options('tkStatus', choices('status', Object.keys(LABELS.status), ['', t('all')]), $('tkStatus').value);
    options('tkType', choices('type', Object.keys(LABELS.type), ['', t('all')]), $('tkType').value);
    options('tkDomain', choices(null, DOMAINS, ['', t('all')]).concat([['none', t('noDomain')]]), $('tkDomain').value);
    options('tkSeverity', choices(null, ['S1', 'S2', 'S3', 'S4'], ['', t('all')]), $('tkSeverity').value);
  }

  function renderList() {
    var body = $('tkRows'); body.textContent = '';
    if (!rows) { $('tkCount').textContent = ''; return; }
    $('tkCount').textContent = String(rows.length);
    rows.forEach(function (r) {
      var tr = node('tr');
      if (open && open.ticket.ticket_no === r.ticket_no) tr.setAttribute('aria-current', 'true');
      var b = node('button', 'ad-btn ad-quiet ad-small', r.ticket_no); b.type = 'button';
      b.addEventListener('click', function () { show(r.ticket_no, true); });
      var first = node('td', 't-no'); first.appendChild(b); tr.appendChild(first);
      var title = node('td', null, (r.restricted ? '🔒 ' : '') + label('type', r.type) + ' · ' + r.title); title.title = r.title; tr.appendChild(title);
      tr.appendChild(node('td', 't-status', label('status', r.status) + (r.close_reason ? ' · ' + label('reason', r.close_reason) : '')));
      tr.appendChild(node('td', 't-domain', r.domain || t('noDomain')));
      tr.appendChild(node('td', 't-sev', r.severity || '—'));
      tr.appendChild(node('td', 't-who', r.assignee_email || t('unassigned')));
      tr.appendChild(node('td', 't-at', fmt(r.updated_at)));
      body.appendChild(tr);
    });
  }

  function load() {
    var seq = ++listSeq;
    var body = { action: 'list' };
    [['status', 'tkStatus'], ['domain', 'tkDomain'], ['type', 'tkType'], ['severity', 'tkSeverity']].forEach(function (f) { if ($(f[1]).value) body[f[0]] = $(f[1]).value; });
    if ($('tkUnassigned').checked) body.unassigned = true;
    say('loading');
    api.call(body).then(function (b) {
      if (seq !== listSeq) return;
      rows = Array.isArray(b.tickets) ? b.tickets : [];
      renderList(); say(rows.length ? null : 'empty');
    }).catch(function (e) { if (seq === listSeq) { rows = null; renderList(); fail(e); } });
  }

  function forget() {
    openSeq++; open = null;
    ['tkTitle', 'tkBody', 'tkDiag', 'tkMeta', 'tkThread', 'tkEvents', 'tkImageButtons', 'tkImages'].forEach(function (id) { $(id).textContent = ''; });
    $('tkReply').value = ''; $('tkNote').value = ''; sayEdit(null); $('tkDetail').hidden = true;
  }

  function show(no, scroll) {
    if (!open || open.ticket.ticket_no !== no) forget();
    var seq = ++openSeq;
    api.call({ action: 'get', ticket_no: no }).then(function (b) {
      if (seq !== openSeq) return;
      open = b; renderDetail(); renderList();
      if (scroll) $('tkDetail').scrollIntoView({ block: 'start' });
    }).catch(function (e) { if (seq === openSeq) fail(e); });
  }

  function renderDetail() {
    if (!open) return;
    var k = open.ticket;
    $('tkDetail').hidden = false;
    $('tkTitle').textContent = k.ticket_no + ' · ' + k.title;
    $('tkBody').textContent = k.body;
    var meta = $('tkMeta'); meta.textContent = '';
    [[['ผู้แจ้ง', 'Reporter'], k.reporter_email || '—'], [['ประเภท', 'Type'], label('type', k.type)], [['เรื่อง', 'Area'], k.area],
      [['เวอร์ชันแอป', 'App version'], k.app_version], [['ภาษา', 'Language'], k.locale], [['เลขอ้างอิง', 'Reference'], k.report_ref],
      [['แจ้งเมื่อ', 'Created'], fmt(k.created_at)], [['ปิดเมื่อ', 'Closed'], fmt(k.closed_at)]].forEach(function (m) {
      var d = node('div'); d.appendChild(node('dt', null, pick(m[0]))); d.appendChild(node('dd', null, m[1])); meta.appendChild(d);
    });
    $('tkDiag').textContent = open.diagnostics ? JSON.stringify(open.diagnostics, null, 2) : t('noDiag');

    var buttons = $('tkImageButtons'); buttons.textContent = '';
    if (!(open.images || []).length) buttons.appendChild(node('span', 'ad-muted', t('noImages')));
    (open.images || []).forEach(function (img) {
      var b = node('button', 'ad-btn ad-quiet ad-small', t('image') + ' ' + img.position); b.type = 'button';
      b.addEventListener('click', function () { showImage(img.position, b); });
      buttons.appendChild(b);
    });

    var thread = $('tkThread'); thread.textContent = '';
    (open.messages || []).forEach(function (m) {
      var internal = m.visibility === 'internal';
      var li = node('li', internal ? 'internal' : 'public');
      li.appendChild(node('small', null, (m.author === 'reporter' ? t('reporter') : t('staff') + ' · ' + (internal ? t('internal') : t('pub'))) + ' · ' + fmt(m.at)));
      li.appendChild(node('p', null, m.body));
      thread.appendChild(li);
    });

    var events = $('tkEvents'); events.textContent = '';
    (open.events || []).forEach(function (e) { events.appendChild(node('li', null, fmt(e.at) + ' · ' + e.kind + ': ' + (e.from == null ? '—' : e.from) + ' → ' + (e.to == null ? '—' : e.to))); });

    options('tkfStatus', choices('status', [k.status].concat(NEXT[k.status] || [])), k.status);
    options('tkfReason', choices('reason', Object.keys(LABELS.reason), ['', t('none')]), k.close_reason);
    options('tkfDomain', choices(null, open.domains || DOMAINS, ['', t('noDomain')]), k.domain);
    options('tkfSeverity', choices(null, ['S1', 'S2', 'S3', 'S4'], ['', t('none')]), k.severity);
    $('tkfSeverity').disabled = k.type === 'suggestion';
    options('tkfPriority', choices(null, ['P0', 'P1', 'P2', 'P3'], ['', t('none')]), k.priority);
    options('tkfAssignee', [['', t('unassigned')]].concat((open.admins || []).map(function (a) { return [a.id, a.email || a.id]; })), k.assignee);
    $('tkfFixedIn').value = k.fixed_in || '';
    $('tkfDuplicate').value = k.duplicate_of || '';
    $('tkfRestricted').checked = k.restricted === true;
  }

  // Fetched and shown as a data: URL: the page's policy allows no other image source, and no link is made.
  function showImage(position, button) {
    var seq = openSeq, no = open.ticket.ticket_no;
    button.disabled = true;
    api.call({ action: 'image', ticket_no: no, position: position }).then(function (b) {
      return fetch(b.url, { credentials: 'omit' }).then(function (r) {
        if (!r.ok) throw new Error('unavailable');
        return r.blob();
      });
    }).then(function (blob) {
      return new Promise(function (resolve, reject) {
        if (blob.type !== 'image/png' && blob.type !== 'image/jpeg') { reject(new Error('unavailable')); return; }
        var reader = new FileReader();
        reader.onload = function () { resolve(reader.result); };
        reader.onerror = function () { reject(new Error('unavailable')); };
        reader.readAsDataURL(blob);
      });
    }).then(function (url) {
      if (seq !== openSeq) return;
      var img = node('img'); img.alt = t('image') + ' ' + position; img.src = url;
      $('tkImages').appendChild(img);
    }).catch(function (e) { if (seq === openSeq) { button.disabled = false; fail(e, true); } });
  }

  // Only what differs from the loaded ticket is sent.
  function changes() {
    var k = open.ticket, patch = {};
    [['status', 'tkfStatus', 'status'], ['close_reason', 'tkfReason', 'close_reason'], ['domain', 'tkfDomain', 'domain'],
      ['severity', 'tkfSeverity', 'severity'], ['priority', 'tkfPriority', 'priority'], ['assignee', 'tkfAssignee', 'assignee'],
      ['fixed_in', 'tkfFixedIn', 'fixed_in'], ['duplicate_of', 'tkfDuplicate', 'duplicate_of']].forEach(function (f) {
      var value = $(f[1]).value.trim() || null;
      if (value !== (k[f[2]] == null ? null : k[f[2]])) patch[f[0]] = value;
    });
    if ($('tkfRestricted').checked !== (k.restricted === true)) patch.restricted = $('tkfRestricted').checked;
    return patch;
  }

  function act(button, body, done) {
    var no = open.ticket.ticket_no, seq = openSeq;
    button.disabled = true; sayEdit(null);
    if (body.action !== 'delete_user') body.ticket_no = no;
    api.call(body).then(function () { if (seq === openSeq) done(no); }, function (e) { if (seq === openSeq) fail(e, true); })
      .then(function () { button.disabled = false; });
  }

  function reply(button, box, visibility, ok) {
    var body = $(box).value;
    if (!open || !body.trim()) return;
    act(button, { action: 'reply', body: body, visibility: visibility }, function (no) { $(box).value = ''; sayEdit(ok); show(no); load(); });
  }

  function wire() {
    ['tkStatus', 'tkDomain', 'tkType', 'tkSeverity', 'tkUnassigned'].forEach(function (id) { $(id).addEventListener('change', load); });
    $('tkSave').addEventListener('click', function () {
      if (!open) return;
      var patch = changes();
      if (!Object.keys(patch).length) { sayEdit('nothing'); return; }
      patch.action = 'update';
      act($('tkSave'), patch, function (no) { sayEdit('saved'); show(no); load(); });
    });
    $('tkReplySend').addEventListener('click', function () { reply($('tkReplySend'), 'tkReply', 'public', 'sent'); });
    $('tkNoteSave').addEventListener('click', function () { reply($('tkNoteSave'), 'tkNote', 'internal', 'saved'); });
    $('tkDelete').addEventListener('click', function () {
      if (!open || !window.confirm(t('confirmDelete', open.ticket.ticket_no))) return;
      act($('tkDelete'), { action: 'delete' }, function () { forget(); load(); });
    });
    $('tkDeleteUser').addEventListener('click', function () {
      if (!open || !window.confirm(t('confirmDeleteUser', open.ticket.reporter_email || open.ticket.reporter))) return;
      act($('tkDeleteUser'), { action: 'delete_user', user: open.ticket.reporter }, function () { forget(); load(); });
    });
  }

  return {
    init: function (hooks) { api = hooks; lang = hooks.lang; wire(); filterOptions(); },
    load: load,
    // Before init (admin.js sets the language first) there is nothing to redraw.
    setLang: function (l) {
      lang = l;
      if (!api) return;
      filterOptions(); renderList(); $('tkMsg').textContent = msg ? t(msg) : '';
      if (editMsg) sayEdit(editMsg[0], editMsg[1]);
      // Redrawing refills the form; unsaved choices are kept by leaving it alone when there are any.
      if (open && !Object.keys(changes()).length) renderDetail();
    },
    // Signed out: nothing of a ticket stays on the page.
    clear: function () { listSeq++; rows = null; if (api) { forget(); renderList(); say(null); } }
  };
})();
