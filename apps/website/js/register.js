// Alpha sign-up: Google sign-in through Supabase Auth (PKCE), then join the test queue.
// The access token stays in this page's memory only (queue, then the account step) and is never stored.
// No cookies, no tracking.
// Signing in again with the same account does not add a second entry: it shows the current place in the queue.
(function () {
  'use strict';
  var SB = 'https://wmmvawvfnwdfzxvumlfc.supabase.co';
  var KEY = 'sb_publishable_ReyVHSfs29Wzq_n49Pq_2A_y_A7qke9'; // publishable key, safe in a browser
  var VERIFIER = 'kohbor.pkce';
  var root = document.documentElement;
  root.classList.add('js');
  var $ = function (id) { return document.getElementById(id); };
  var store = {
    get: function (s, k) { try { return s.getItem(k); } catch (e) { return null; } },
    set: function (s, k, v) { try { s.setItem(k, v); } catch (e) { /* private mode */ } },
    del: function (s, k) { try { s.removeItem(k); } catch (e) { /* private mode */ } }
  };
  var lang = store.get(window.localStorage, 'kohbor.lang') === 'en' ? 'en' : 'th';

  var TEXT = {
    working: { th: 'กำลังลงทะเบียน…', en: 'Signing you up…' },
    redirect: { th: 'กำลังไปที่ Google…', en: 'Going to Google…' },
    cancelled: { th: 'ยังไม่ได้ลงทะเบียน การลงชื่อเข้าใช้ Google ถูกยกเลิกหรือไม่สำเร็จ กดลงทะเบียนเพื่อลองอีกครั้ง', en: 'Not signed up. Google sign-in was cancelled or failed. Press sign up to try again.' },
    expired: { th: 'การลงชื่อเข้าใช้หมดเวลา กดลงทะเบียนอีกครั้ง', en: 'The sign-in expired. Press sign up again.' },
    offline: { th: 'เครื่องนี้ไม่ได้ต่ออินเทอร์เน็ต ต่อแล้วลองอีกครั้ง', en: 'This device is not connected to the internet. Connect and try again.' },
    blocked: { th: 'เครือข่ายนี้ติดต่อระบบบัญชีเกาะเบาะไม่ได้ ลองเครือข่ายอื่น เช่น เน็ตมือถือ', en: 'This network does not reach the Kohbor account service. Try another network, such as your phone\'s.' },
    unavailable: { th: 'ระบบคิวไม่ตอบ ยังไม่ได้ลงทะเบียน ลองใหม่อีกครั้งในอีกสักครู่', en: 'The queue service did not answer, so you are not signed up yet. Try again in a moment.' },
    late: { th: 'ระบบคิวตอบช้าเกินไป กดลงทะเบียนอีกครั้งเพื่อดูผล ถ้าลงทะเบียนไปแล้ว ลำดับเดิมยังอยู่', en: 'The queue service is taking too long. Press sign up again to check. If you are already in the queue, you keep your place.' },
    nocrypto: { th: 'เบราว์เซอร์นี้ใช้ลงทะเบียนไม่ได้ ลองเบราว์เซอร์อื่น', en: 'This browser cannot sign up. Try another browser.' }
  };
  var ACCOUNT_TEXT = {
    saving: { th: 'กำลังบันทึก…', en: 'Saving…' },
    saved: { th: 'บันทึกแล้ว เปิดแอปเกาะเบาะแล้วเข้าสู่ระบบด้วยชื่อบัญชีและรหัสผ่านนี้', en: 'Saved. Open Kohbor and sign in with this name and password.' },
    bad_name: { th: 'ชื่อบัญชีใช้ได้เฉพาะ a-z 0-9 _ ยาว 3-20 ตัว และบางคำสงวนไว้', en: 'Use a-z, 0-9 or _, 3 to 20 characters. Some words are reserved.' },
    bad_password: { th: 'รหัสผ่านต้องยาวอย่างน้อย 10 ตัว และไม่ง่ายเกินไป', en: 'Use a password of at least 10 characters that is not easy to guess.' },
    mismatch: { th: 'รหัสผ่านสองช่องไม่ตรงกัน', en: 'The two passwords are not the same.' },
    taken: { th: 'ชื่อบัญชีนี้มีคนใช้แล้ว', en: 'That account name is taken.' },
    name_fixed: { th: 'เปลี่ยนชื่อบัญชีไม่ได้', en: 'The account name cannot be changed.' },
    too_many: { th: 'ลองบ่อยเกินไป รอสักครู่แล้วลองใหม่', en: 'Too many tries. Wait a while and try again.' },
    signin: { th: 'หมดเวลา โหลดหน้านี้ใหม่แล้วลงชื่อเข้าใช้ Google อีกครั้ง', en: 'This took too long. Reload the page and sign in with Google again.' },
    offline: { th: 'เครื่องนี้ไม่ได้ต่ออินเทอร์เน็ต ต่อแล้วลองอีกครั้ง', en: 'This device is not connected to the internet. Connect and try again.' },
    blocked: { th: 'เครือข่ายนี้ติดต่อระบบบัญชีเกาะเบาะไม่ได้ ลองเครือข่ายอื่น เช่น เน็ตมือถือ', en: 'This network does not reach the Kohbor account service. Try another network, such as your phone\'s.' },
    unavailable: { th: 'ระบบบัญชีไม่ตอบ ลองใหม่อีกครั้ง', en: 'The account service did not answer. Try again.' }
  };
  // A request that got no answer at all, unlike an answer that says no.
  function noAnswer() { throw new Error(navigator.onLine === false ? 'offline' : 'blocked'); }
  // Only a definite failure to connect stops the player. Any answer counts, so the reply is not read, and
  // a network that is still silent after 15 seconds may only be slow: go on to Google.
  function reachable() {
    return Promise.race([
      fetch(SB + '/auth/v1/health', { mode: 'no-cors', credentials: 'omit', cache: 'no-store' }).catch(noAnswer),
      new Promise(function (resolve) { setTimeout(resolve, 15000); })
    ]);
  }
  // Ends the wait for a service that never finishes its answer. The request itself may still arrive.
  function inTime(work, reason) {
    var timer;
    return Promise.race([
      work,
      new Promise(function (resolve, reject) { timer = setTimeout(function () { reject(new Error(reason)); }, 30000); })
    ]).then(function (v) { clearTimeout(timer); return v; }, function (e) { clearTimeout(timer); throw e; });
  }
  var accountShown = null, token = null, accountName = null;
  function accountSay(key) { accountShown = key; $('rgAccountMsg').textContent = key ? (ACCOUNT_TEXT[key] || ACCOUNT_TEXT.unavailable)[lang] : ''; }
  function accountCall(body) {
    return fetch(SB + '/functions/v1/kohbor-account', {
      method: 'POST',
      headers: { 'content-type': 'application/json', apikey: KEY, authorization: 'Bearer ' + token },
      body: JSON.stringify(body),
      credentials: 'omit'
    }).catch(noAnswer).then(function (r) {
      return r.json().catch(function () { return {}; }).then(function (w) {
        if (!r.ok) throw new Error(typeof w.error === 'string' ? w.error : 'unavailable');
        return w;
      });
    });
  }
  function renderAccount() {
    $('rgHave').hidden = !accountName;
    $('rgHaveName').textContent = accountName || '';
    $('rgNameField').hidden = !!accountName;
  }
  function openAccount() {
    // The queue ticket stands on its own: if the account service is not there, the step stays hidden.
    accountCall({ action: 'get' }).then(function (w) {
      accountName = typeof w.login === 'string' ? w.login : null;
      renderAccount();
      $('rgAccount').hidden = false;
    }).catch(function () { $('rgAccount').hidden = true; });
  }
  var saving = false;
  $('rgAccount').addEventListener('submit', function (e) {
    e.preventDefault();
    if (saving) return;
    var pass = $('rgPass').value;
    if (pass.length < 10) { accountSay('bad_password'); return; }
    if (pass !== $('rgPass2').value) { accountSay('mismatch'); return; }
    var body = { action: 'set', password: pass };
    if (!accountName) body.login = $('rgName').value.trim().toLowerCase();
    saving = true;
    $('rgSave').disabled = true;
    accountSay('saving');
    accountCall(body).then(function (w) {
      accountName = w.login;
      renderAccount();
      $('rgPass').value = ''; $('rgPass2').value = '';
      accountSay('saved');
    }).catch(function (err) { accountSay(err && err.message); })
      .then(function () { saving = false; $('rgSave').disabled = false; });
  });
  var shown = null;
  function say(key) { shown = key; $('rgMsg').textContent = key ? TEXT[key][lang] : ''; }

  var agree = $('rgAgree'), go = $('rgGoogle');
  var working = false, start = 0;
  function busy(on) {
    working = on;
    if (!on) agree.disabled = false;
    $('rgSpin').hidden = !on;
    go.disabled = on || !agree.checked;
    go.setAttribute('aria-busy', String(on));
  }

  var done = null; // { email, position, invited }
  function renderDone() {
    if (!done) return;
    $('rgEmail').textContent = done.email || (lang === 'th' ? 'อีเมล Google ของคุณ' : 'your Google email');
    $('rgNum').textContent = typeof done.position === 'number' ? String(done.position) : '—';
    $('rgNumRow').hidden = done.invited;
    $('rgStampWait').hidden = done.invited;
    $('rgStampOk').hidden = !done.invited;
    $('rgHeadWait').hidden = done.invited;
    $('rgHeadOk').hidden = !done.invited;
    $('rgTextWait').hidden = done.invited;
    $('rgTextOk').hidden = !done.invited;
    $('rgStart').hidden = true;
    $('rgDone').hidden = false;
  }

  function setLang(l) {
    lang = l; root.dataset.lang = l; root.lang = l; store.set(window.localStorage, 'kohbor.lang', l);
    Array.prototype.forEach.call(document.querySelectorAll('[data-set-lang]'), function (b) { b.setAttribute('aria-pressed', String(b.dataset.setLang === l)); });
    var title = document.body.getAttribute('data-title-' + l);
    if (title) document.title = title;
    if (shown) say(shown);
    if (accountShown) accountSay(accountShown);
    renderDone();
  }
  Array.prototype.forEach.call(document.querySelectorAll('[data-set-lang]'), function (b) { b.addEventListener('click', function () { setLang(b.dataset.setLang); }); });
  setLang(lang);

  function b64url(bytes) {
    var s = ''; for (var i = 0; i < bytes.length; i++) s += String.fromCharCode(bytes[i]);
    return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  }

  // The agreement can be taken back until the data is sent; that ends whatever is still waiting.
  agree.addEventListener('change', function () {
    if (working && !agree.checked) { start += 1; busy(false); say(null); }
    go.disabled = working || !agree.checked;
  });

  go.addEventListener('click', function () {
    if (working || !agree.checked) return;
    if (!window.crypto || !crypto.subtle) { say('nocrypto'); return; }
    var verifier = b64url(crypto.getRandomValues(new Uint8Array(48)));
    store.set(window.sessionStorage, VERIFIER, verifier);
    var mine = start += 1;
    busy(true);
    say('redirect');
    crypto.subtle.digest('SHA-256', new TextEncoder().encode(verifier)).then(function (d) {
      return reachable().then(function () { return d; });
    }).then(function (d) {
      if (mine !== start) return;
      var redirect = location.origin + location.pathname;
      location.assign(SB + '/auth/v1/authorize?provider=google' +
        '&redirect_to=' + encodeURIComponent(redirect) +
        '&code_challenge=' + b64url(new Uint8Array(d)) + '&code_challenge_method=s256');
    }).catch(function (e) {
      if (mine !== start) return;
      busy(false); say(e && (e.message === 'blocked' || e.message === 'offline') ? e.message : 'nocrypto');
    });
  });

  // A page restored from the back/forward cache after leaving for Google must not stay stuck on "Going to Google…".
  window.addEventListener('pageshow', function (e) { if (e.persisted && !done) { start += 1; busy(false); say(null); } });

  // Coming back from Google.
  var q = new URLSearchParams(location.search);
  var code = q.get('code');
  var failed = q.get('error') || q.get('error_description');
  if (code || failed || location.hash.indexOf('error') >= 0) history.replaceState(null, '', location.pathname);
  if (failed || (!code && location.hash.indexOf('error') >= 0)) { say('cancelled'); return; }
  if (!code) return;

  var verifier = store.get(window.sessionStorage, VERIFIER);
  store.del(window.sessionStorage, VERIFIER);
  if (!verifier) { say('expired'); return; }
  agree.checked = true;
  var joining = start += 1;
  busy(true);
  say('working');

  inTime(fetch(SB + '/auth/v1/token?grant_type=pkce', {
    method: 'POST',
    headers: { 'content-type': 'application/json', apikey: KEY },
    body: JSON.stringify({ auth_code: code, code_verifier: verifier }),
    credentials: 'omit'
  }).catch(noAnswer).then(function (res) {
    return res.json().catch(function () { return {}; }).then(function (s) {
      if (!res.ok || !s || typeof s.access_token !== 'string') throw new Error('signin');
      return s;
    });
  }), 'unavailable').then(function (s) {
    if (joining !== start) return;
    agree.disabled = true;
    var email = s.user && typeof s.user.email === 'string' ? s.user.email : null;
    // A late answer may follow a sign-up that did go through, so its message must not say it failed.
    return inTime(fetch(SB + '/functions/v1/alpha-waitlist', {
      method: 'POST',
      headers: { 'content-type': 'application/json', apikey: KEY, authorization: 'Bearer ' + s.access_token },
      body: '{}',
      credentials: 'omit'
    }).catch(noAnswer).then(function (r) {
      return r.json().catch(function () { return {}; }).then(function (w) {
        if (!r.ok) throw new Error(r.status === 401 ? 'signin' : 'unavailable');
        return w;
      });
    }), 'late').then(function (w) {
      done = { email: email, position: typeof w.queue_position === 'number' ? w.queue_position : null, invited: w.invited === true };
      say(null);
      busy(false);
      renderDone();
      $('rgDoneH').focus();
      token = s.access_token;
      openAccount();
    });
  }).catch(function (e) {
    if (joining !== start) return;
    busy(false);
    var why = e && e.message;
    say(why === 'signin' ? 'expired' : why === 'blocked' || why === 'offline' || why === 'late' ? why : 'unavailable');
  });
})();
