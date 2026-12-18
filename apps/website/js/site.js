// Kohbor landing page. A classic script with no imports and no network requests.
// Everything on the page is readable without it: the script adds the language switch,
// turns the seven match stops into tabs, rotates the hero speech bubble and marks the current section.
(function () {
  'use strict';
  var root = document.documentElement;
  root.classList.add('js');

  function all(sel, scope) { return Array.prototype.slice.call((scope || document).querySelectorAll(sel)); }
  var store = {
    get: function (k) { try { return window.localStorage.getItem(k); } catch (e) { return null; } },
    set: function (k, v) { try { window.localStorage.setItem(k, v); } catch (e) { /* private mode */ } }
  };
  var calm = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  // ── language ──
  var lang = store.get('kohbor.lang') === 'en' ? 'en' : 'th';
  var meta = document.querySelector('meta[name="description"]');
  function setLang(l) {
    lang = l; root.dataset.lang = l; root.lang = l; store.set('kohbor.lang', l);
    all('[data-set-lang]').forEach(function (b) { b.setAttribute('aria-pressed', String(b.dataset.setLang === l)); });
    var body = document.body;
    var title = body.getAttribute('data-title-' + l);
    var desc = body.getAttribute('data-desc-' + l);
    if (title) document.title = title;
    if (desc && meta) meta.setAttribute('content', desc);
    labelStops();
  }
  all('[data-set-lang]').forEach(function (b) { b.addEventListener('click', function () { setLang(b.dataset.setLang); }); });

  // ── match clock: seven stops become tabs ──
  var rail = document.getElementById('clockRail');
  var stops = all('#clock .stop');
  var tabs = [];
  function stopLabel(stop) {
    var when = stop.querySelector('.stop-when .' + lang);
    if (!when) return '';
    var time = when.querySelector('.mono');
    return (time ? time.textContent : when.textContent).trim();
  }
  function labelStops() {
    tabs.forEach(function (tab, i) {
      tab.textContent = stopLabel(stops[i]);
      var when = stops[i].querySelector('.stop-when .' + lang);
      tab.setAttribute('aria-label', when ? when.textContent.replace(/\s+/g, ' ').trim() : '');
    });
  }
  function selectStop(i, focus) {
    tabs.forEach(function (tab, n) {
      var on = n === i;
      tab.setAttribute('aria-selected', String(on));
      tab.tabIndex = on ? 0 : -1;
      stops[n].hidden = !on;
    });
    if (focus) tabs[i].focus();
  }
  if (rail && stops.length) {
    stops.forEach(function (stop, i) {
      var tab = document.createElement('button');
      tab.type = 'button';
      tab.className = 'clock-stop mono';
      tab.id = 'tab-' + stop.id;
      tab.setAttribute('role', 'tab');
      tab.setAttribute('aria-controls', stop.id);
      stop.setAttribute('role', 'tabpanel');
      stop.setAttribute('aria-labelledby', tab.id);
      tab.addEventListener('click', function () { selectStop(i, false); });
      tab.addEventListener('keydown', function (e) {
        var to = e.key === 'ArrowRight' ? i + 1 : e.key === 'ArrowLeft' ? i - 1 : e.key === 'Home' ? 0 : e.key === 'End' ? stops.length - 1 : null;
        if (to === null) return;
        e.preventDefault();
        selectStop((to + stops.length) % stops.length, true);
      });
      rail.appendChild(tab);
      tabs.push(tab);
    });
    selectStop(1, false);
  }

  setLang(lang);

  // ── hero bubble: the friend says one line at a time ──
  var says = all('#heroBubble .say');
  if (says.length > 1 && !calm) {
    var at = 0;
    var timer = null;
    var next = function () {
      says[at].classList.remove('is-on');
      at = (at + 1) % says.length;
      says[at].classList.add('is-on');
    };
    var start = function () { if (!timer) timer = window.setInterval(next, 3600); };
    var stop = function () { if (timer) { window.clearInterval(timer); timer = null; } };
    document.addEventListener('visibilitychange', function () { if (document.hidden) stop(); else start(); });
    if ('IntersectionObserver' in window) {
      new IntersectionObserver(function (entries) { if (entries[0].isIntersecting) start(); else stop(); }).observe(document.getElementById('heroBubble'));
    } else {
      start();
    }
  }

  // ── film: plays while it is on screen, stops when it is not ──
  // The file is about 10 MB, so nothing is fetched until the film is in view (or the visitor presses play).
  var film = document.getElementById('film');
  var video = document.getElementById('filmVideo');
  if (film && video && typeof video.play === 'function') {
    var toggle = document.getElementById('filmToggle');
    var clock = document.getElementById('filmTime');
    var parts = all('.film-part', film);
    var jumps = all('.film-at', film);
    var saver = !!(navigator.connection && navigator.connection.saveData);
    var auto = !calm && !saver;   // reduced motion or data saver: the visitor starts it
    var held = !auto;             // true while the visitor has it stopped
    var inView = false;
    var frame = 0;

    video.controls = false;       // the page's own button replaces the browser's bar
    video.tabIndex = -1;
    toggle.hidden = false; clock.hidden = false;
    jumps.forEach(function (b) { b.hidden = false; });

    var showTime = function () {
      var t = video.currentTime || 0;
      clock.textContent = (t < 10 ? '0' : '') + t.toFixed(1) + ' / 20.0';
      parts.forEach(function (part, i) {
        var from = Number(jumps[i].getAttribute('data-film-at'));
        var to = i + 1 < jumps.length ? Number(jumps[i + 1].getAttribute('data-film-at')) : 18.9;
        part.classList.toggle('is-now', t >= from && t < to);
      });
    };
    var tick = function () { showTime(); frame = window.requestAnimationFrame(tick); };
    var play = function () {
      var p = video.play();
      if (p && p.catch) p.catch(function () { /* blocked or no file: the events below set the state */ });
    };
    var sync = function () { if (inView && !held && !document.hidden) play(); else if (!video.paused) video.pause(); };

    video.addEventListener('play', function () {
      film.classList.add('is-playing');
      window.cancelAnimationFrame(frame); frame = window.requestAnimationFrame(tick);
    });
    video.addEventListener('pause', function () {
      film.classList.remove('is-playing');
      window.cancelAnimationFrame(frame); showTime();
    });
    video.addEventListener('seeked', showTime);

    toggle.addEventListener('click', function () {
      held = !video.paused;
      if (held) video.pause(); else play();
    });
    jumps.forEach(function (b) {
      b.addEventListener('click', function () {
        var at = Number(b.getAttribute('data-film-at'));
        var go = function () { video.currentTime = at; };
        if (video.readyState > 0) go(); else video.addEventListener('loadedmetadata', go, { once: true });
        held = false; play();
      });
    });

    // No film file (it is not kept in git): leave the still picture and take the controls away.
    var still = function () { window.cancelAnimationFrame(frame); film.classList.remove('is-playing'); film.classList.add('is-still'); };
    var sources = all('source', video);
    video.addEventListener('error', still);
    // sources are tried in order; an error on the last one means none could be played
    if (sources.length) sources[sources.length - 1].addEventListener('error', still);

    document.addEventListener('visibilitychange', sync);
    if ('IntersectionObserver' in window) {
      new IntersectionObserver(function (entries) { inView = entries[0].isIntersecting; sync(); }, { threshold: 0.5 })
        .observe(document.getElementById('filmFrame'));
    }
  }

  // ── header: mark the section being read ──
  var links = all('.top-nav a[href^="#"]');
  var targets = links.map(function (a) { return document.getElementById(a.getAttribute('href').slice(1)); });
  if ('IntersectionObserver' in window && targets.every(Boolean)) {
    var seen = {};
    var mark = function () {
      var current = null;
      targets.forEach(function (t) { if (seen[t.id]) current = t.id; });
      links.forEach(function (a) {
        if (a.getAttribute('href') === '#' + current) a.setAttribute('aria-current', 'true'); else a.removeAttribute('aria-current');
      });
    };
    var watch = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) { seen[e.target.id] = e.isIntersecting; });
      mark();
    }, { rootMargin: '-45% 0px -50% 0px' });
    targets.forEach(function (t) { watch.observe(t); });
  }
})();
