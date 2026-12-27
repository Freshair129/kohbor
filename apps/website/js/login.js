// Sign-in page opened by the desktop app. The password goes to the kohbor-login function; this page
// gets a one-time code that only the app can use, and hands it to the app on this PC (127.0.0.1).
// Only the chosen language is stored (localStorage). No cookies, no tracking.
(function () {
  'use strict';
  var SB = 'https://wmmvawvfnwdfzxvumlfc.supabase.co';
  var KEY = 'sb_publishable_ReyVHSfs29Wzq_n49Pq_2A_y_A7qke9'; // publishable key, safe in a browser
  var $ = function (id) { return document.getElementById(id); };
  var q = new URLSearchParams(location.search);
  var port = q.get('port') || '', state = q.get('state') || '', challenge = q.get('challenge') || '';
  var TOKEN = /^[A-Za-z0-9_-]{43}$/;
  // The address the code goes to is built here from a number only; the link cannot choose a host.
  var fromApp = /^[0-9]{4,5}$/.test(port) && +port >= 1024 && +port <= 65535 && TOKEN.test(state) && TOKEN.test(challenge);
  var TEXT = {
    open: { th: 'เปิดหน้านี้จากแอปเกาะเบาะ โดยกดปุ่ม Login with Kohbor', en: 'Open this page from the Kohbor app, with its Login with Kohbor button.' },
    wait: { th: 'กำลังตรวจ…', en: 'Checking…' },
    bad_credentials: { th: 'ชื่อบัญชีหรือรหัสผ่านไม่ถูกต้อง', en: 'The account name or password is not right.' },
    too_many: { th: 'ลองบ่อยเกินไป รอสักครู่', en: 'Too many tries. Wait a while.' },
    offline: { th: 'เครื่องนี้ไม่ได้ต่ออินเทอร์เน็ต ต่อแล้วลองอีกครั้ง', en: 'This device is not connected to the internet. Connect and try again.' },
    blocked: { th: 'เครือข่ายนี้ติดต่อระบบบัญชีเกาะเบาะไม่ได้ ลองเครือข่ายอื่น เช่น เน็ตมือถือ', en: 'This network does not reach the Kohbor account service. Try another network, such as your phone\'s.' },
    unavailable: { th: 'ระบบบัญชีไม่ตอบ ลองใหม่', en: 'The account service did not answer. Try again.' }
  };
  // The language: what the app asked for (?lang=), else what was last chosen on this site, else Thai.
  var root = document.documentElement;
  var lang = q.get('lang');
  if (lang !== 'th' && lang !== 'en') {
    try { lang = localStorage.getItem('kohbor.lang') === 'en' ? 'en' : 'th'; } catch (e) { lang = 'th'; }
  }
  var shown = null;
  function say(key) {
    shown = key;
    $('lgMsg').textContent = key ? (TEXT[key] || TEXT.unavailable)[lang] : '';
  }
  function setLang(l) {
    lang = l; root.dataset.lang = l; root.lang = l;
    try { localStorage.setItem('kohbor.lang', l); } catch (e) { /* private mode */ }
    Array.prototype.forEach.call(document.querySelectorAll('[data-set-lang]'), function (b) { b.setAttribute('aria-pressed', String(b.dataset.setLang === l)); });
    var title = document.body.getAttribute('data-title-' + l);
    if (title) document.title = title;
    say(shown);
  }
  Array.prototype.forEach.call(document.querySelectorAll('[data-set-lang]'), function (b) { b.addEventListener('click', function () { setLang(b.dataset.setLang); }); });
  setLang(lang);
  if (!fromApp) { say('open'); $('lgGo').disabled = true; }
  // Ends the wait for a service that never finishes its answer; an answer after that is not used.
  function inTime(work) {
    var timer;
    return Promise.race([
      work,
      new Promise(function (resolve, reject) { timer = setTimeout(function () { reject(new Error('unavailable')); }, 30000); })
    ]).then(function (v) { clearTimeout(timer); return v; }, function (e) { clearTimeout(timer); throw e; });
  }
  var busy = false;
  $('lgForm').addEventListener('submit', function (e) {
    e.preventDefault();
    var login = $('lgName').value.trim().toLowerCase(), password = $('lgPass').value;
    if (!fromApp || busy || !login || !password) return;
    busy = true; $('lgGo').disabled = true; say('wait');
    $('lgPass').value = '';
    inTime(fetch(SB + '/functions/v1/kohbor-login', {
      method: 'POST',
      headers: { 'content-type': 'application/json', apikey: KEY },
      body: JSON.stringify({ login: login, password: password, challenge: challenge }),
      credentials: 'omit'
    }).catch(function () {
      // No answer at all, unlike an answer that says no.
      throw new Error(navigator.onLine === false ? 'offline' : 'blocked');
    }).then(function (r) {
      return r.json().catch(function () { return {}; }).then(function (w) {
        if (!r.ok || typeof w.code !== 'string') throw new Error(w.error || 'unavailable');
        return w.code;
      });
    })).then(function (code) {
      location.assign('http://127.0.0.1:' + port + '/callback?s=' + state + '&code=' + encodeURIComponent(code));
    }).catch(function (err) {
      busy = false; $('lgGo').disabled = false; say(err && err.message);
    });
  });
})();
