// Local preview server for the Kohbor website. No dependencies.
//   node serve.mjs [port] [--mock]
// Serves this folder on 127.0.0.1 only, with byte ranges (video seeking needs them).
// POST /__save/<name> writes a rendered film file into assets/film/ (used by studio.html, local only).
//
// --mock: for trying the sign-up and download pages without touching the live service.
//   The pages' scripts are served with the Supabase address replaced by this server, and the routes under
//   /__mock/ stand in for Google sign-in, the waitlist and the download function. Nothing leaves this machine.
//   Choose what the stand-ins answer by opening /__mock/set?waitlist=queued|invited|down|signin
//   &download=ok|invalid|not_ready|down&auth=ok|cancel   (any subset; the answer shows the current state).
//   The deployed site never runs this file (.vercelignore), and the files on disk are not changed.
import { createServer } from 'node:http';
import { createReadStream, createWriteStream, readFileSync, statSync, mkdirSync } from 'node:fs';
import { extname, join, normalize, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(fileURLToPath(new URL('.', import.meta.url)));
const ARGS = process.argv.slice(2);
const MOCK = ARGS.includes('--mock');
const PORT = Number(ARGS.find((a) => /^\d+$/.test(a)) || 4173);
const TYPES = {
  '.html': 'text/html; charset=utf-8', '.css': 'text/css; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8',
  '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.webp': 'image/webp',
  '.mp4': 'video/mp4', '.webm': 'video/webm', '.md': 'text/markdown; charset=utf-8', '.txt': 'text/plain; charset=utf-8',
};
const SAVE_OK = /^(kohbor-film\.(mp4|webm)|poster\.jpg|still-\d\d\.jpg)$/;

const LIVE = 'https://wmmvawvfnwdfzxvumlfc.supabase.co';

// The response headers the deployed site sends (vercel.json), so a page that works here works there.
const HEADER_RULES = (() => {
  try {
    const rules = JSON.parse(readFileSync(join(ROOT, 'vercel.json'), 'utf8')).headers || [];
    return rules.map((r) => ({ match: new RegExp('^' + r.source + '$'), headers: r.headers }));
  } catch { return []; }
})();
function siteHeaders(pathname) {
  const out = {};
  for (const rule of HEADER_RULES) {
    if (!rule.match.test(pathname)) continue;
    for (const h of rule.headers) {
      // With --mock the pages talk to this server instead of the live service.
      out[h.key.toLowerCase()] = MOCK ? h.value.split(LIVE).join("'self'") : h.value;
    }
  }
  delete out['cache-control']; // local preview never caches
  return out;
}
const MOCKED_SCRIPTS = new Set(['/js/register.js', '/js/get.js', '/js/login.js']);
const mock = { waitlist: 'queued', download: 'ok', auth: 'ok' };
const MOCK_CHOICES = { waitlist: ['queued', 'invited', 'down', 'signin'], download: ['ok', 'invalid', 'not_ready', 'down'], auth: ['ok', 'cancel'] };

function json(res, status, body) {
  res.writeHead(status, { 'content-type': 'application/json', 'cache-control': 'no-store' }).end(JSON.stringify(body));
}

function handleMock(req, res, url) {
  const path = url.pathname.slice('/__mock'.length);
  const origin = `http://${req.headers.host}`;
  if (path === '/set') {
    for (const key of Object.keys(MOCK_CHOICES)) {
      const want = url.searchParams.get(key);
      if (want && MOCK_CHOICES[key].includes(want)) mock[key] = want;
    }
    return json(res, 200, { mock, choices: MOCK_CHOICES });
  }
  if (path === '/auth/v1/authorize') {
    const back = url.searchParams.get('redirect_to') || '';
    if (!back.startsWith(origin + '/')) { res.writeHead(400).end('redirect_to must point at this server'); return; }
    const to = back + (mock.auth === 'cancel' ? '?error=access_denied' : '?code=mock-code');
    res.writeHead(302, { location: to }).end();
    return;
  }
  if (req.method !== 'POST') { res.writeHead(405).end(); return; }
  let sent = '';
  req.on('data', (chunk) => { if (sent.length < 2000) sent += chunk; });
  req.on('end', () => {
    if (path === '/auth/v1/token') return json(res, 200, { access_token: 'mock-token', user: { email: 'tester@example.com' } });
    if (path === '/functions/v1/alpha-waitlist') {
      if (mock.waitlist === 'down') return json(res, 503, { error: 'unavailable' });
      if (mock.waitlist === 'signin') return json(res, 401, { error: 'signin' });
      return json(res, 200, { queue_position: mock.waitlist === 'invited' ? null : 12, joined_at: '2026-12-16T09:30:00Z', invited: mock.waitlist === 'invited' });
    }
    if (path === '/functions/v1/kohbor-login') return json(res, 401, { error: 'bad_credentials' });
    if (path === '/functions/v1/kohbor-account') {
      // "get" answers no name yet; "set" answers the name sent, so both states of the page can be seen.
      let body = {};
      try { body = JSON.parse(sent); } catch { /* answer as "get" */ }
      return json(res, 200, { login: body.action === 'set' ? body.login || 'tester_01' : null });
    }
    if (path === '/functions/v1/alpha-download') {
      if (mock.download === 'down') return json(res, 503, { error: 'unavailable' });
      if (mock.download === 'not_ready') return json(res, 503, { error: 'not_ready' });
      if (mock.download === 'invalid') return json(res, 403, { error: 'invalid' });
      return json(res, 200, { url: `${origin}/__mock/installer/Kohbor_mock_x64-setup.exe` });
    }
    res.writeHead(404).end();
  });
}

createServer((req, res) => {
  const url = new URL(req.url, 'http://x');
  if (MOCK && url.pathname.startsWith('/__mock/installer/')) {
    res.writeHead(200, { 'content-type': 'application/octet-stream', 'content-disposition': 'attachment; filename="Kohbor_mock_x64-setup.exe.txt"' })
      .end('This is not an installer. It is the stand-in file of the local preview server (--mock).\n');
    return;
  }
  if (MOCK && url.pathname.startsWith('/__mock/')) { handleMock(req, res, url); return; }
  if (req.method === 'POST' && url.pathname.startsWith('/__save/')) {
    const name = url.pathname.slice('/__save/'.length);
    if (!SAVE_OK.test(name)) { res.writeHead(400).end('name not allowed'); return; }
    mkdirSync(join(ROOT, 'assets', 'film'), { recursive: true });
    const out = createWriteStream(join(ROOT, 'assets', 'film', name));
    let bytes = 0;
    req.on('data', (c) => { bytes += c.length; });
    req.pipe(out);
    out.on('finish', () => { res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ name, bytes })); console.log(`saved ${name} ${bytes} bytes`); });
    out.on('error', (e) => res.writeHead(500).end(String(e)));
    return;
  }
  if (req.method !== 'GET' && req.method !== 'HEAD') { res.writeHead(405).end(); return; }
  let rel = decodeURIComponent(url.pathname);
  if (rel.endsWith('/')) rel += 'index.html';
  const file = normalize(join(ROOT, rel));
  if (file !== ROOT && !file.startsWith(ROOT + sep)) { res.writeHead(403).end(); return; }
  let st;
  try { st = statSync(file); if (!st.isFile()) throw new Error('not a file'); } catch { res.writeHead(404, { 'content-type': 'text/plain' }).end('not found'); return; }
  const head = { ...siteHeaders(url.pathname), 'content-type': TYPES[extname(file).toLowerCase()] || 'application/octet-stream', 'accept-ranges': 'bytes', 'cache-control': 'no-store' };
  if (MOCK && MOCKED_SCRIPTS.has(url.pathname)) {
    // Point the page at the stand-ins. The download page accepts only https links, so that check is relaxed here too.
    const body = readFileSync(file, 'utf8').split(LIVE).join(`http://${req.headers.host}/__mock`).split("'https://'").join("'http://'");
    const { 'accept-ranges': _ranges, ...mockHead } = head;
    res.writeHead(200, mockHead).end(req.method === 'HEAD' ? undefined : body);
    return;
  }
  const range = /^bytes=(\d*)-(\d*)$/.exec(req.headers.range || '');
  if (range && (range[1] || range[2])) {
    const start = range[1] ? Number(range[1]) : Math.max(0, st.size - Number(range[2]));
    const end = range[1] && range[2] ? Math.min(Number(range[2]), st.size - 1) : st.size - 1;
    if (start > end || start >= st.size) { res.writeHead(416, { 'content-range': `bytes */${st.size}` }).end(); return; }
    res.writeHead(206, { ...head, 'content-range': `bytes ${start}-${end}/${st.size}`, 'content-length': end - start + 1 });
    if (req.method === 'HEAD') { res.end(); return; }
    createReadStream(file, { start, end }).pipe(res);
    return;
  }
  res.writeHead(200, { ...head, 'content-length': st.size });
  if (req.method === 'HEAD') { res.end(); return; }
  createReadStream(file).pipe(res);
}).listen(PORT, '127.0.0.1', () => console.log(`Kohbor website: http://127.0.0.1:${PORT}/${MOCK ? '  (mock sign-up and download: nothing leaves this machine)' : ''}`));
