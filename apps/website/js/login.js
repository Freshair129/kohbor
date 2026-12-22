// Sign-in page opened by the desktop app. The password goes to the kohbor-login function; this page
// gets a one-time code that only the app can use, and hands it to the app on this PC (127.0.0.1).
// Nothing is stored. No cookies, no tracking.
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
    open: 'เปิดหน้านี้จากแอปเกาะเบาะ กดปุ่ม Login with Kohbor · Open this page from the Kohbor app.',
    wait: 'กำลังตรวจ… · Checking…',
    bad_credentials: 'ชื่อบัญชีหรือรหัสผ่านไม่ถูกต้อง · The account name or password is not right.',
    too_many: 'ลองบ่อยเกินไป รอสักครู่ · Too many tries. Wait a while.',
    unavailable: 'ระบบบัญชีไม่ตอบ ลองใหม่ · The account service did not answer. Try again.'
  };
  function say(key) { $('lgMsg').textContent = TEXT[key] || TEXT.unavailable; }
  if (!fromApp) { say('open'); $('lgGo').disabled = true; }
  var busy = false;
  $('lgForm').addEventListener('submit', function (e) {
    e.preventDefault();
    var login = $('lgName').value.trim().toLowerCase(), password = $('lgPass').value;
    if (!fromApp || busy || !login || !password) return;
    busy = true; $('lgGo').disabled = true; say('wait');
    $('lgPass').value = '';
    fetch(SB + '/functions/v1/kohbor-login', {
      method: 'POST',
      headers: { 'content-type': 'application/json', apikey: KEY },
      body: JSON.stringify({ login: login, password: password, challenge: challenge }),
      credentials: 'omit'
    }).then(function (r) {
      return r.json().catch(function () { return {}; }).then(function (w) {
        if (!r.ok || typeof w.code !== 'string') throw new Error(w.error || 'unavailable');
        location.assign('http://127.0.0.1:' + port + '/callback?s=' + state + '&code=' + encodeURIComponent(w.code));
      });
    }).catch(function (err) {
      busy = false; $('lgGo').disabled = false; say(err && err.message);
    });
  });
})();
