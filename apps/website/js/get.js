// Shared download link: /get.html#<link key>. The key is in the fragment, so it never reaches a server log;
// it is sent only to the download function, which answers with a short-lived installer link.
(function () {
  'use strict';
  var ENDPOINT = 'https://wmmvawvfnwdfzxvumlfc.supabase.co/functions/v1/alpha-download';
  var root = document.documentElement;
  root.classList.add('js');
  var $ = function (id) { return document.getElementById(id); };
  var msg = $('dlMsg');
  var go = $('dlGo');
  var lang = 'th';
  try { lang = localStorage.getItem('kohbor.lang') === 'en' ? 'en' : 'th'; } catch (e) { /* private mode */ }
  var TEXT = {
    invalid: { th: 'ลิงก์นี้ใช้ไม่ได้แล้ว อาจถูกแทนด้วยลิงก์ใหม่ในอีเมลฉบับล่าสุดจากเรา ถ้าไม่มี ให้ตอบกลับอีเมลเชิญเพื่อขอลิงก์ใหม่', en: 'This link no longer works. A newer email from us may hold a new link; if not, reply to your invitation email to ask for one.' },
    not_ready: { th: 'ตอนนี้ยังไม่มีไฟล์ให้ดาวน์โหลด ลองใหม่อีกครั้งภายหลัง ลิงก์ของคุณยังใช้ได้', en: 'There is no file to download right now. Try again later; your link still works.' },
    unavailable: { th: 'ระบบดาวน์โหลดไม่ตอบ ลองกดอีกครั้ง ลิงก์ของคุณยังใช้ได้', en: 'The download service did not answer. Press again; your link still works.' },
    starting: { th: 'กำลังเริ่มดาวน์โหลด…', en: 'Starting the download…' }
  };
  var shown = null;
  function say(k) { shown = k; msg.textContent = k ? TEXT[k][lang] : ''; }
  function busy(on) { $('dlSpin').hidden = !on; go.disabled = on; go.setAttribute('aria-busy', String(on)); }
  function setLang(l) {
    lang = l; root.dataset.lang = l; root.lang = l;
    try { localStorage.setItem('kohbor.lang', l); } catch (e) { /* private mode */ }
    Array.prototype.forEach.call(document.querySelectorAll('[data-set-lang]'), function (b) { b.setAttribute('aria-pressed', String(b.dataset.setLang === l)); });
    var title = document.body.getAttribute('data-title-' + l);
    if (title) document.title = title;
    if (shown) say(shown);
  }
  Array.prototype.forEach.call(document.querySelectorAll('[data-set-lang]'), function (b) { b.addEventListener('click', function () { setLang(b.dataset.setLang); }); });
  setLang(lang);

  var link = location.hash.replace(/^#/, '');
  if (!/^[A-Za-z0-9_-]{32,64}$/.test(link)) {
    $('dlReady').hidden = true;
    $('dlNoLink').hidden = false;
    return;
  }

  go.addEventListener('click', function () {
    busy(true);
    say(null);
    $('dlAgain').hidden = true;
    fetch(ENDPOINT, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ link: link }),
      credentials: 'omit',
      referrerPolicy: 'no-referrer'
    }).then(function (res) {
      return res.json().catch(function () { return {}; }).then(function (body) {
        if (res.ok && body && typeof body.url === 'string' && body.url.indexOf('https://') === 0) {
          say('starting');
          $('dlLinkTh').href = body.url;
          $('dlLinkEn').href = body.url;
          $('dlAgain').hidden = false;
          window.location.assign(body.url);
          setTimeout(function () { busy(false); }, 4000);
          return;
        }
        busy(false);
        var err = body && body.error;
        say(err === 'invalid' ? 'invalid' : err === 'not_ready' ? 'not_ready' : 'unavailable');
      });
    }).catch(function () { busy(false); say('unavailable'); });
  });
})();
