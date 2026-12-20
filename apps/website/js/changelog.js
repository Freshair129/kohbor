// Language switch for the What's new page. Kept in a file so the site can forbid inline scripts.
(function () {
  var root = document.documentElement, lang = 'th';
  try { if (window.localStorage.getItem('kohbor.lang') === 'en') lang = 'en'; } catch (e) {}
  function setLang(l) {
    lang = l; root.dataset.lang = l; root.lang = l;
    try { window.localStorage.setItem('kohbor.lang', l); } catch (e) {}
    Array.prototype.forEach.call(document.querySelectorAll('[data-set-lang]'), function (b) { b.setAttribute('aria-pressed', String(b.dataset.setLang === l)); });
  }
  Array.prototype.forEach.call(document.querySelectorAll('[data-set-lang]'), function (b) { b.addEventListener('click', function () { setLang(b.dataset.setLang); }); });
  setLang(lang);
})();
