import { spawn } from "node:child_process";
import { access, mkdtemp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

const SIZES = [[1920, 1040], [1420, 760], [1280, 720], [960, 1032], [1080, 1880], [800, 600], [640, 480], [480, 400], [400, 720]];
const EXTRA_INFO_SIZE = [380, 360];
const EDGES = [
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
];
const args = process.argv.slice(2);
function option(name) { const i = args.indexOf(name); return i < 0 ? null : args[i + 1] ?? null; }
const baseUrl = option("--url");
if (!baseUrl || args.some((arg, i) => arg.startsWith("--") && !["--url", "--edge", "--out", "--shots"].includes(arg))) {
  console.error("Usage: node tests/fit/live-fit.mjs --url <base url> [--edge <path to msedge.exe>] [--out <report.json>] [--shots <dir>]");
  process.exit(2);
}
const targetUrl = new URL(baseUrl);
if (targetUrl.searchParams.get("mock") !== "1" || targetUrl.searchParams.get("live") !== "1") {
  console.error("Harness error: --url must include ?mock=1&live=1");
  process.exit(2);
}

const preferredEdge = option("--edge");
let edge = preferredEdge;
if (!edge) {
  for (const candidate of EDGES) {
    try { await access(candidate); edge = candidate; break; } catch { /* try the next standard install location */ }
  }
}
try { if (edge) await access(edge); } catch { edge = null; }
if (!edge) {
  console.error("Harness error: Microsoft Edge was not found in the standard Program Files locations; pass --edge.");
  process.exit(2);
}
const runDir = await mkdtemp(join(tmpdir(), "kohbor-live-fit-"));
const reportPath = option("--out") ?? join(runDir, "live-fit.report.json");
const shotsDir = option("--shots");
if (shotsDir) await mkdir(shotsDir, { recursive: true });
const profileDir = await mkdtemp(join(tmpdir(), "kohbor-edge-live-fit-"));
const runLog = [];
let child;
let socket;
let requestId = 0;
const pending = new Map();

function log(line) { runLog.push(line); console.log(line); }
function cdp(method, params = {}) {
  const id = ++requestId;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => { pending.delete(id); reject(new Error(`DevTools timeout: ${method}`)); }, 10_000);
    pending.set(id, { resolve, reject, timer, method });
    socket.send(JSON.stringify({ id, method, params }));
  });
}
function connect(wsUrl) {
  return new Promise((resolve, reject) => {
    socket = new WebSocket(wsUrl);
    socket.addEventListener("open", resolve, { once: true });
    socket.addEventListener("error", () => reject(new Error("Could not connect to Edge DevTools WebSocket")), { once: true });
    socket.addEventListener("message", event => {
      let message;
      try { message = JSON.parse(event.data); } catch { return; }
      if (!message.id) return;
      const item = pending.get(message.id);
      if (!item) return;
      pending.delete(message.id);
      clearTimeout(item.timer);
      if (message.error) item.reject(new Error(`${item.method}: ${message.error.message}`));
      else item.resolve(message.result ?? {});
    });
  });
}
async function evaluate(expression, awaitPromise = false) {
  const result = await cdp("Runtime.evaluate", { expression, returnByValue: true, awaitPromise });
  if (result.exceptionDetails) throw new Error(result.exceptionDetails.text ?? "Runtime.evaluate failed");
  return result.result?.value;
}
async function waitForLayout() {
  const end = Date.now() + 10_000;
  while (Date.now() < end) {
    await hideMockPanel();
    const measured = await evaluate(`(() => { const root=document.querySelector('main.deck-root'); const host=root?.querySelector('.deck-centered-host'); if(!root) return {root:false}; const layout=root.dataset.layout||host?.dataset.layout||null; const r=(host||root).getBoundingClientRect(); return {root:true,layout,measured:r.width>0&&r.height>0&&(layout==='field'||layout==='too_small')}; })()`);
    if (measured.measured) return measured.layout;
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  const exists = await evaluate(`!!document.querySelector('main.deck-root')`);
  if (!exists) throw new Error("No Live root appeared within 10 seconds");
  return null;
}

const reportExpression = `(() => {
 const root=document.querySelector('main.deck-root'),host=root?.querySelector('.deck-centered-host'); if(!root||!host) return {error:'Live root/host missing'};
 const rect=e=>{const r=e.getBoundingClientRect();return {x:r.x,y:r.y,left:r.left,top:r.top,right:r.right,bottom:r.bottom,width:r.width,height:r.height}};
 const scroll=e=>({selector:e.matches('.deck-centered-host')?'.deck-centered-host':e.matches('.deck-field-region')?'.deck-field-region[data-region="'+(e.dataset.region||'')+'"]':e.matches('[data-testid^="live-hero-card-"]')?'[data-testid="'+e.dataset.testid+'"]':e.tagName.toLowerCase(),scrollWidth:e.scrollWidth,clientWidth:e.clientWidth,scrollHeight:e.scrollHeight,clientHeight:e.clientHeight});
 const regions=[...host.querySelectorAll('.deck-field-region')], cards=[...host.querySelectorAll('[data-testid^="live-hero-card-"]')];
 const smallestText=roots=>{const found=[];for(const base of roots){const walker=document.createTreeWalker(base,NodeFilter.SHOW_TEXT);let n;while(n=walker.nextNode()){const text=n.nodeValue.trim();if(!text)continue;const p=n.parentElement;if(!p)continue;const s=getComputedStyle(p),range=document.createRange();range.selectNodeContents(n);const b=range.getBoundingClientRect();if(s.display==='none'||s.visibility==='hidden'||b.width===0||b.height===0)continue;found.push({fontSize:parseFloat(s.fontSize),tag:p.tagName.toLowerCase(),class:p.className?.toString?.()??'',text:text.replace(/\\s+/g,' ').slice(0,30)});}}return found.sort((a,b)=>a.fontSize-b.fontSize)[0]??null;};
 const popovers=[...host.querySelectorAll('[role="dialog"].lhc-popover')];
 const pageText=smallestText([host]),cardText=smallestText([...cards,...popovers]); const header=document.querySelector('.shell-page-header'),tools=header?.querySelector('.shell-page-head-tools');
 const toolChildren=[...(tools?.children??[])].filter(e=>getComputedStyle(e).display!=='none'); const tops=toolChildren.map(e=>e.getBoundingClientRect().top); const row=toolChildren.length>0&&tops.every(t=>Math.abs(t-tops[0])<=2);
 const headerHeight=header?.getBoundingClientRect().height??null;
 const overflow=[host,...regions,...cards].filter(e=>e.scrollWidth>e.clientWidth+1||e.scrollHeight>e.clientHeight+1).map(scroll);
 const hostRect=rect(host); const outside=cards.filter(c=>{const r=c.getBoundingClientRect();return r.left<hostRect.left-1||r.top<hostRect.top-1||r.right>hostRect.right+1||r.bottom>hostRect.bottom+1;});
 const placeholders=[...host.querySelectorAll('.lhc.is-unknown,[data-testid^="live-hero-card-"]')].filter(c=>c.classList.contains('is-unknown')||c.querySelector('.lhc-portrait.is-unknown,.lhc-unknown-hero,.lhc-placeholder')).length;
 return {layout:root.dataset.layout||host.dataset.layout||null,arrangement:host.dataset.arrangement??null,forms:[...new Set(cards.map(c=>c.dataset.cardForm??'full'))],host:hostRect,regions:regions.map(e=>({region:e.dataset.region,rect:rect(e)})),cardCount:cards.length,outsideHost:outside.length,overflow,smallestCardText:cardText,smallestPageText:pageText,headerHeight,headerToolsOneRow:row,unknownSlotPlaceholderCount:placeholders,cardRects:cards.map(rect)};
})()`;
function checkReport(data, { draft = false, tooSmall = false, infoOnly = false } = {}) {
  const assertions = [];
  const add = (name, pass, detail = "") => assertions.push({ name, pass: Boolean(pass), ...(detail ? { detail } : {}) });
  if (infoOnly) return assertions;
  if (tooSmall) { add('layout too_small', data.layout === 'too_small'); return assertions; }
  add('layout field', data.layout === 'field');
  add('ten card elements', data.cardCount === 10);
  add('all cards inside host', data.outsideHost === 0);
  add('host, regions and cards do not scroll', data.overflow.length === 0, data.overflow.map(x => x.selector).join(', '));
  add('card text at least 12px', data.smallestCardText?.fontSize >= 12, textSummary(data.smallestCardText));
  add('page text at least 12px', data.smallestPageText?.fontSize >= 12, textSummary(data.smallestPageText));
  add('header one row and at most 60px', data.headerHeight <= 60 && data.headerToolsOneRow);
  if (draft) add('seven unknown dashed placeholders', data.unknownSlotPlaceholderCount === 7, `found ${data.unknownSlotPlaceholderCount}`);
  return assertions;
}
function textSummary(item) { return item ? `${item.fontSize}px <${item.tag}>.${item.class.replace(/\s+/g, ".")} "${item.text}"` : "no visible text"; }
async function hideMockPanel() {
  await evaluate(`(() => {let s=document.getElementById('live-fit-hide-mock-panel');if(!s){s=document.createElement('style');s.id='live-fit-hide-mock-panel';document.head.append(s)}s.textContent='aside.mock-scenario-panel{display:none!important}';return true})()`);
}
async function openCase(width, height, roster, index) {
  await cdp("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
  const url = new URL(targetUrl);
  url.searchParams.set("roster", roster);
  await cdp("Page.navigate", { url: url.href });
  await hideMockPanel();
  await waitForLayout();
  await hideMockPanel();
  const data = await evaluate(reportExpression);
  if (data.error) throw new Error(data.error);
  data.window = { width, height };
  data.roster = roster;
  data.mockScenarioPanelHidden = true;
  const infoOnly = width === EXTRA_INFO_SIZE[0] && height === EXTRA_INFO_SIZE[1];
  data.assertions = checkReport(data, { draft: roster === "draft3", tooSmall: width === 340, infoOnly });
  if (shotsDir) {
    await hideMockPanel();
    const image = await cdp("Page.captureScreenshot", { format: "png", captureBeyondViewport: false });
    await writeFile(join(shotsDir, `${String(index).padStart(2, "0")}-${roster}-${width}x${height}.png`), Buffer.from(image.data, "base64"));
  }
  const failed = data.assertions.filter(x => !x.pass).map(x => x.name);
  log(`${roster} ${width}x${height}: ${infoOnly ? "INFO" : failed.length ? `FAIL ${failed.join("; ")}` : "PASS"}; panel hidden; card text ${textSummary(data.smallestCardText)}; page text ${textSummary(data.smallestPageText)}`);
  return data;
}

let exitCode = 0;
let cases = [];
try {
  child = spawn(edge, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profileDir}`, "--no-first-run", "about:blank"], { stdio: "ignore", windowsHide: true });
  let spawnError;
  child.once("error", error => { spawnError = error; });
  const portFile = join(profileDir, "DevToolsActivePort");
  let port;
  const portEnd = Date.now() + 10_000;
  while (Date.now() < portEnd) {
    if (spawnError) throw new Error(`Could not start Edge: ${spawnError.message}`);
    try { port = Number((await readFile(portFile, "utf8")).split(/\r?\n/)[0]); if (port) break; } catch { /* Edge is starting */ }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  if (!port) throw new Error("Timed out waiting for DevToolsActivePort");
  const page = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: "PUT" })).json();
  if (!page.webSocketDebuggerUrl) throw new Error("Edge did not expose a page target");
  await connect(page.webSocketDebuggerUrl);
  await cdp("Page.enable"); await cdp("Runtime.enable");
  const serverResponse = await fetch(targetUrl.origin, { signal: AbortSignal.timeout(5_000) });
  if (!serverResponse.ok) throw new Error(`Dev server returned HTTP ${serverResponse.status}`);
  let index = 0;
  for (const [w, h] of SIZES) cases.push(await openCase(w, h, "10", ++index));
  cases.push(await openCase(340, 300, "10", ++index));
  cases.push(await openCase(...EXTRA_INFO_SIZE, "10", ++index));
  for (const [w, h] of SIZES) cases.push(await openCase(w, h, "draft3", ++index));
  // Popover acceptance at 800x600: open first reduced card and ensure regions remain fixed.
  await cdp("Emulation.setDeviceMetricsOverride", { width: 800, height: 600, deviceScaleFactor: 1, mobile: false });
  const popUrl = new URL(targetUrl); popUrl.searchParams.set("roster", "10"); await cdp("Page.navigate", { url: popUrl.href }); await hideMockPanel(); await waitForLayout(); await hideMockPanel();
  const before = await evaluate(`JSON.stringify([...document.querySelectorAll('.deck-field-region')].map(e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height]}))`);
  const card = await evaluate(`(() => {const e=document.querySelector('[data-testid^="live-hero-card-"][data-card-form]');if(!e)return null;const r=e.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()`);
  if (card) {
    await cdp("Input.dispatchMouseEvent", { type: "mousePressed", x: card.x, y: card.y, button: "left", clickCount: 1 });
    await cdp("Input.dispatchMouseEvent", { type: "mouseReleased", x: card.x, y: card.y, button: "left", clickCount: 1 });
  }
  await hideMockPanel();
  const popReport = await evaluate(reportExpression);
  const popover = await evaluate(`(() => {const h=document.querySelector('.deck-centered-host'),p=h?.querySelector('[role="dialog"].lhc-popover');if(!h||!p)return false;const a=h.getBoundingClientRect(),b=p.getBoundingClientRect();return b.left>=a.left-1&&b.top>=a.top-1&&b.right<=a.right+1&&b.bottom<=a.bottom+1})()`);
  const after = await evaluate(`JSON.stringify([...document.querySelectorAll('.deck-field-region')].map(e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height]}))`);
  const regionsStable = before === after;
  const dialogPass = await evaluate(`!!document.querySelector('.deck-centered-host [role="dialog"].lhc-popover')`);
  const popAssertions = [
    { name: 'reduced card found', pass: Boolean(card) },
    { name: 'popover inside host rect', pass: Boolean(card) && popover },
    { name: 'popover does not move regions', pass: regionsStable },
    { name: 'card text at least 12px', pass: popReport.smallestCardText?.fontSize >= 12, detail: textSummary(popReport.smallestCardText) },
    { name: 'page text at least 12px', pass: popReport.smallestPageText?.fontSize >= 12, detail: textSummary(popReport.smallestPageText) },
  ];
  await cdp("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await cdp("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  popAssertions.push({ name: 'Escape closes popover', pass: !(await evaluate(`!!document.querySelector('.deck-centered-host [role="dialog"].lhc-popover')`)) });
  cases.push({ window: { width: 800, height: 600 }, roster: "10", mockScenarioPanelHidden: true, popoverReport: { layout: popReport.layout, arrangement: popReport.arrangement, smallestCardText: popReport.smallestCardText, smallestPageText: popReport.smallestPageText }, popoverAssertions: popAssertions, assertions: popAssertions });
  log(`popover 800x600: ${popAssertions.every(x => x.pass) && dialogPass ? "PASS" : "FAIL"}; panel hidden; card text ${textSummary(popReport.smallestCardText)}; page text ${textSummary(popReport.smallestPageText)}`);
} catch (error) {
  exitCode = 2;
  log(`HARNESS ERROR: ${error?.stack ?? error}`);
} finally {
  try { socket?.close(); } catch { /* already closed */ }
  for (const item of pending.values()) { clearTimeout(item.timer); item.reject(new Error("Edge closed")); }
  pending.clear();
  if (child?.pid && child.exitCode === null) {
    child.kill();
    await new Promise(resolve => { const timer = setTimeout(resolve, 3000); child.once("exit", () => { clearTimeout(timer); resolve(); }); });
  }
  await rm(profileDir, { recursive: true, force: true });
  const failedCases = cases.flatMap(c => (c.assertions ?? []).filter(a => !a.pass).map(a => ({
    case: `${c.roster} ${c.window.width}x${c.window.height}${c.popoverAssertions ? " popover" : ""}`,
    assertion: a.name,
    detail: a.detail ?? "",
  })));
  log(`cases: ${cases.length}, failed: ${failedCases.length}`);
  for (const failure of failedCases) log(`FAILED ${failure.case}: ${failure.assertion}${failure.detail ? ` — ${failure.detail}` : ""}`);
  if (failedCases.length && exitCode !== 2) exitCode = 1;
  await mkdir(dirname(reportPath), { recursive: true });
  await writeFile(reportPath, JSON.stringify({ evidenceClass: "synthetic", baseUrl, edge, cases, exitCode }, null, 2));
  await writeFile(join(runDir, "live-fit.run.log"), `${runLog.join("\n")}\n`);
}
process.exitCode = exitCode;
