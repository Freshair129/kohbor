// Vercel Web Analytics: page views and visitors, no cookies. The dashboard page does not load it.
// Only campaign tags stay in the address that is sent. get.html carries the personal download key
// after "#", and sign-in pages get one-time codes after "?"; neither may leave the browser.
window.va = window.va || function () { (window.vaq = window.vaq || []).push(arguments); };
window.va('beforeSend', function (event) {
  var url = new URL(event.url), keep = new URLSearchParams();
  url.searchParams.forEach(function (v, k) { if (k.indexOf('utm_') === 0) keep.append(k, v); });
  url.search = keep.toString();
  url.hash = '';
  event.url = url.toString();
  return event;
});
