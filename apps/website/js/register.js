// Alpha sign-up: Google sign-in through Supabase Auth (PKCE), then join the test queue.
// The access token stays in memory for one request and is never stored. No cookies, no tracking.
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
    unavailable: { th: 'ระบบคิวไม่ตอบ ยังไม่ได้ลงทะเบียน ลองใหม่อีกครั้งในอีกสักครู่', en: 'The queue service did not answer, so you are not signed up yet. Try again in a moment.' },
    nocrypto: { th: 'เบราว์เซอร์นี้ใช้ลงทะเบียนไม่ได้ ลองเบราว์เซอร์อื่น', en: 'This browser cannot sign up. Try another browser.' }
  };
  var shown = null;
  function say(key) { shown = key; $('rgMsg').textContent = key ? TEXT[key][lang] : ''; }

  var agree = $('rgAgree'), go = $('rgGoogle');
  function busy(on) {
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
    renderDone();
  }
  Array.prototype.forEach.call(document.querySelectorAll('[data-set-lang]'), function (b) { b.addEventListener('click', function () { setLang(b.dataset.setLang); }); });
  setLang(lang);

  function b64url(bytes) {
    var s = ''; for (var i = 0; i < bytes.length; i++) s += String.fromCharCode(bytes[i]);
    return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  }

  agree.addEventListener('change', function () { go.disabled = !agree.checked; });

  go.addEventListener('click', function () {
    if (!agree.checked) return;
    if (!window.crypto || !crypto.subtle) { say('nocrypto'); return; }
    var verifier = b64url(crypto.getRandomValues(new Uint8Array(48)));
    store.set(window.sessionStorage, VERIFIER, verifier);
    busy(true);
    say('redirect');
    crypto.subtle.digest('SHA-256', new TextEncoder().encode(verifier)).then(function (d) {
      var redirect = location.origin + location.pathname;
      location.assign(SB + '/auth/v1/authorize?provider=google' +
        '&redirect_to=' + encodeURIComponent(redirect) +
        '&code_challenge=' + b64url(new Uint8Array(d)) + '&code_challenge_method=s256');
    }).catch(function () { busy(false); say('nocrypto'); });
  });

  // A page restored from the back/forward cache after leaving for Google must not stay stuck on "Going to Google…".
  window.addEventListener('pageshow', function (e) { if (e.persisted && !done) { busy(false); say(null); } });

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
  busy(true);
  say('working');

  fetch(SB + '/auth/v1/token?grant_type=pkce', {
    method: 'POST',
    headers: { 'content-type': 'application/json', apikey: KEY },
    body: JSON.stringify({ auth_code: code, code_verifier: verifier }),
    credentials: 'omit'
  }).then(function (res) {
    return res.json().catch(function () { return {}; }).then(function (s) {
      if (!res.ok || !s || typeof s.access_token !== 'string') throw new Error('signin');
      var email = s.user && typeof s.user.email === 'string' ? s.user.email : null;
      return fetch(SB + '/functions/v1/alpha-waitlist', {
        method: 'POST',
        headers: { 'content-type': 'application/json', apikey: KEY, authorization: 'Bearer ' + s.access_token },
        body: '{}',
        credentials: 'omit'
      }).then(function (r) {
        return r.json().catch(function () { return {}; }).then(function (w) {
          if (!r.ok) throw new Error(r.status === 401 ? 'signin' : 'unavailable');
          done = { email: email, position: typeof w.queue_position === 'number' ? w.queue_position : null, invited: w.invited === true };
          say(null);
          busy(false);
          renderDone();
          $('rgDoneH').focus();
        });
      });
    });
  }).catch(function (e) { busy(false); say(e && e.message === 'signin' ? 'expired' : 'unavailable'); });
})();
