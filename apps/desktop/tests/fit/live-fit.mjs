import { spawn } from "node:child_process";
import { access, mkdtemp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

const SIZES = [[1920, 1040], [1420, 760], [1280, 720], [960, 1032], [1080, 1880], [800, 600], [640, 480], [480, 400], [400, 720]];
const EXTRA_INFO_SIZES = [[380, 360], [1000, 600]];
const DRAFT_FIELD_SIZES = new Set(["1920x1040", "1420x760", "1280x720", "960x1032", "1080x1880", "800x600"]);
const DRAFT_INFO = "draft below its 280x420 centre floor: outside this change";
const EDGES = [
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
];
const args = process.argv.slice(2);
function option(name) { const i = args.indexOf(name); return i < 0 ? null : args[i + 1] ?? null; }
const baseUrl = option("--url");
if (!baseUrl || args.some((arg, i) => arg.startsWith("--") && !["--url", "--edge", "--out", "--shots", "--revision"].includes(arg))) {
  console.error("Usage: node tests/fit/live-fit.mjs --url <base url> [--edge <path to msedge.exe>] [--out <report.json>] [--shots <dir>] [--revision <git revision>]");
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
const revision = option("--revision");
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
 const smallestText=roots=>{const found=[];for(const base of roots){const walker=document.createTreeWalker(base,NodeFilter.SHOW_TEXT);let n;while(n=walker.nextNode()){const text=n.nodeValue.trim();if(!text)continue;const p=n.parentElement;if(!p)continue;const s=getComputedStyle(p),range=document.createRange();range.selectNodeContents(n);const b=range.getBoundingClientRect();if(s.display==='none'||s.visibility==='hidden'||b.width===0||b.height===0)continue;const tag=p.tagName.toLowerCase(),classes=p.className?.toString?.()??'',shortText=text.replace(/\\s+/g,' ').slice(0,30);found.push({fontSize:parseFloat(s.fontSize),tag,class:classes,text:shortText,elementDescription:'<'+tag+(classes?' class="'+classes+'"':'')+'>'+shortText+'</'+tag+'>'});}}return found.sort((a,b)=>a.fontSize-b.fontSize)[0]??null;};
 const popovers=[...host.querySelectorAll('[role="dialog"].lhc-popover')];
 const smallestPageFont=smallestText([host]),smallestCardFont=smallestText([...cards,...popovers]); const header=document.querySelector('header.shell-page-header'),tools=header?.querySelector('.shell-page-head-tools'),title=header?.querySelector('.shell-page-title');
 const headerRect=header?.getBoundingClientRect(),headerHeight=headerRect?.height??null,center=headerRect?headerRect.top+headerRect.height/2:null;
 const describe=e=>{const c=e.className?.toString?.()??'';return '<'+e.tagName.toLowerCase()+(c?' class="'+c+'"':'')+(e.id?' id="'+e.id+'"':'')+'>'};
 const headerElements=[...(title?[title]:[]),...(tools?[...tools.children]:[])].map(e=>({element:describe(e),rect:e.getBoundingClientRect()}));
 const headerOffending=[];
 if(!header||headerHeight===null||headerHeight>60)headerOffending.push('header height '+headerHeight+'px (limit 60px)');
 for(const item of headerElements)if(center<item.rect.top||center>item.rect.bottom)headerOffending.push(item.element+' misses header centre line');
 for(let i=0;i<headerElements.length;i++)for(let j=i+1;j<headerElements.length;j++){const a=headerElements[i],b=headerElements[j],overlap=Math.min(a.rect.right,b.rect.right)-Math.max(a.rect.left,b.rect.left);if(overlap>1)headerOffending.push(a.element+' overlaps '+b.element+' horizontally by '+overlap.toFixed(1)+'px');}
 const overflow=[host,...regions,...cards].filter(e=>e.scrollWidth>e.clientWidth+1||e.scrollHeight>e.clientHeight+1).map(scroll);
 const hostRect=rect(host); const outside=cards.filter(c=>{const r=c.getBoundingClientRect();return r.left<hostRect.left-1||r.top<hostRect.top-1||r.right>hostRect.right+1||r.bottom>hostRect.bottom+1;});
 const placeholders=[...host.querySelectorAll('.lhc.is-unknown,[data-testid^="live-hero-card-"]')].filter(c=>c.classList.contains('is-unknown')||c.querySelector('.lhc-portrait.is-unknown,.lhc-unknown-hero,.lhc-placeholder')).length;
 return {layout:root.dataset.layout||host.dataset.layout||null,arrangement:host.dataset.arrangement??null,cardForms:[...new Set(cards.map(c=>c.dataset.cardForm??'full'))],host:hostRect,regions:regions.map(e=>({region:e.dataset.region,rect:rect(e)})),cardCount:cards.length,outsideHost:outside.length,overflow,smallestCardFont,smallestPageFont,headerHeight,headerOneRow:headerOffending.length===0,headerOffending,unknownSlotPlaceholderCount:placeholders,cardRects:cards.map(e=>({testId:e.dataset.testid,...rect(e)}))};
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
  add('card text at least 12px', data.smallestCardFont?.fontSize >= 12, textSummary(data.smallestCardFont));
  add('page text at least 12px', data.smallestPageFont?.fontSize >= 12, textSummary(data.smallestPageFont));
  add('header one row and at most 60px', data.headerOneRow, `header ${data.headerHeight}px; ${data.headerOffending.length ? `offending: ${data.headerOffending.join('; ')}` : 'no offending element'}`);
  if (draft) add('seven unknown dashed placeholders', data.unknownSlotPlaceholderCount === 7, `found ${data.unknownSlotPlaceholderCount}`);
  return assertions;
}
function textSummary(item) { return item ? `${item.fontSize}px ${item.elementDescription}` : "no visible text"; }
async function hideMockPanel() {
  await evaluate(`(() => {let s=document.getElementById('live-fit-hide-mock-panel');if(!s){s=document.createElement('style');s.id='live-fit-hide-mock-panel';document.head.append(s)}s.textContent='aside.mock-scenario-panel{display:none!important}';return true})()`);
}
async function captureShot(filename, required = false) {
  if (!shotsDir && !required) return null;
  await hideMockPanel();
  const image = await cdp("Page.captureScreenshot", { format: "png", captureBeyondViewport: false });
  const outputDir = shotsDir ?? join(runDir, "screenshots");
  await mkdir(outputDir, { recursive: true });
  const path = join(outputDir, filename);
  await writeFile(path, Buffer.from(image.data, "base64"));
  return path;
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
  const key = `${width}x${height}`;
  const draftSmallInfo = roster === "draft3" && !DRAFT_FIELD_SIZES.has(key);
  const infoOnly = (roster === "10" && EXTRA_INFO_SIZES.some(([w, h]) => w === width && h === height)) || draftSmallInfo;
  if (draftSmallInfo) data.info = DRAFT_INFO;
  else if (infoOnly) data.info = width === 1000 ? "informational row-form case" : "informational fit-check size";
  data.assertions = checkReport(data, { draft: roster === "draft3", tooSmall: width === 340, infoOnly });
  const requiredShot = roster === "10" && width === 1000 && height === 600;
  const screenshot = await captureShot(`${String(index).padStart(2, "0")}-${roster}-${width}x${height}.png`, requiredShot);
  if (screenshot) data.screenshot = screenshot;
  const failed = data.assertions.filter(x => !x.pass).map(x => x.name);
  const headerIssue = data.headerOffending.length ? `; offending: ${data.headerOffending.join('; ')}` : "";
  log(`${roster} ${width}x${height}: ${infoOnly ? "INFO" : failed.length ? `FAIL ${failed.join("; ")}` : "PASS"}; panel hidden; layout ${data.layout}; forms ${data.cardForms.join(",") || "none"}; arrangement ${data.arrangement ?? "none"}; header ${data.headerHeight}px${headerIssue}; card text ${textSummary(data.smallestCardFont)}; page text ${textSummary(data.smallestPageFont)}${data.info ? `; ${data.info}` : ""}`);
  return data;
}

async function openPopoverCase(width, height, index) {
  await cdp("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
  const url = new URL(targetUrl);
  url.searchParams.set("roster", "10");
  await cdp("Page.navigate", { url: url.href });
  await waitForLayout();
  await hideMockPanel();
  const before = await evaluate(`JSON.stringify([...document.querySelectorAll('.deck-field-region [data-testid^="live-hero-card-"]')].map(e=>{const r=e.getBoundingClientRect();return {testId:e.dataset.testid,left:r.left,top:r.top,right:r.right,bottom:r.bottom,width:r.width,height:r.height}}))`);
  const selected = await evaluate(`(() => {const e=document.querySelector('[data-testid^="live-hero-card-"][data-card-form]');if(!e)return null;const r=e.getBoundingClientRect();return {testId:e.dataset.testid,form:e.dataset.cardForm,x:r.x+r.width/2,y:r.y+r.height/2}})()`);
  if (selected) {
    await cdp("Input.dispatchMouseEvent", { type: "mousePressed", x: selected.x, y: selected.y, button: "left", clickCount: 1 });
    await cdp("Input.dispatchMouseEvent", { type: "mouseReleased", x: selected.x, y: selected.y, button: "left", clickCount: 1 });
  }
  let dialogExists = false;
  const dialogDeadline = Date.now() + 3_000;
  while (selected && !dialogExists && Date.now() < dialogDeadline) {
    await hideMockPanel();
    dialogExists = await evaluate(`!!document.querySelector('.deck-centered-host [role="dialog"].lhc-popover')`);
    if (!dialogExists) await new Promise(resolve => setTimeout(resolve, 50));
  }
  await hideMockPanel();
  const openReport = await evaluate(reportExpression);
  const popoverGeometry = await evaluate(`(() => {const h=document.querySelector('.deck-centered-host'),p=h?.querySelector('[role="dialog"].lhc-popover');if(!h||!p)return {exists:false,inside:false,rect:null};const a=h.getBoundingClientRect(),b=p.getBoundingClientRect();return {exists:true,inside:b.left>=a.left-1&&b.top>=a.top-1&&b.right<=a.right+1&&b.bottom<=a.bottom+1,rect:{left:b.left,top:b.top,right:b.right,bottom:b.bottom,width:b.width,height:b.height}}})()`);
  const after = await evaluate(`JSON.stringify([...document.querySelectorAll('.deck-field-region [data-testid^="live-hero-card-"]')].map(e=>{const r=e.getBoundingClientRect();return {testId:e.dataset.testid,left:r.left,top:r.top,right:r.right,bottom:r.bottom,width:r.width,height:r.height}}))`);
  const screenshot = dialogExists ? await captureShot(`popover-${width}x${height}.png`, true) : null;
  const assertions = [
    { name: "reduced card found", pass: Boolean(selected) },
    ...(width === 480 ? [{ name: "portrait card form", pass: selected?.form === "portrait", detail: selected?.form ?? "no reduced card" }] : []),
    { name: "popover rect inside host rect", pass: dialogExists && popoverGeometry.inside },
    { name: "card rects unchanged", pass: before === after },
    { name: "card text at least 12px", pass: openReport.smallestCardFont?.fontSize >= 12, detail: textSummary(openReport.smallestCardFont) },
    { name: "page text at least 12px", pass: openReport.smallestPageFont?.fontSize >= 12, detail: textSummary(openReport.smallestPageFont) },
  ];
  await cdp("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await cdp("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  const afterEscape = await evaluate(`({open:!!document.querySelector('.deck-centered-host [role="dialog"].lhc-popover'),focus:document.activeElement?.dataset?.testid??null})`);
  assertions.push({ name: "Escape closes popover", pass: !afterEscape.open });
  assertions.push({ name: "focus returns to opened card", pass: Boolean(selected) && afterEscape.focus === selected.testId, detail: `expected ${selected?.testId ?? "no card"}, got ${afterEscape.focus ?? "no focus test id"}` });
  const data = {
    window: { width, height }, roster: "10", layout: openReport.layout, cardForms: openReport.cardForms,
    arrangement: openReport.arrangement, host: openReport.host, headerHeight: openReport.headerHeight,
    headerOffending: openReport.headerOffending, smallestCardFont: openReport.smallestCardFont,
    smallestPageFont: openReport.smallestPageFont, mockScenarioPanelHidden: true,
    selectedCard: selected ? { testId: selected.testId, form: selected.form } : null,
    cardRectsBefore: JSON.parse(before), cardRectsAfter: JSON.parse(after), popoverRect: popoverGeometry.rect,
    popoverScreenshot: screenshot, assertions,
  };
  const failed = assertions.filter(a => !a.pass).map(a => a.name);
  log(`roster=10 popover ${width}x${height}: ${failed.length ? `FAIL ${failed.join("; ")}` : "PASS"}; panel hidden; header ${data.headerHeight}px${data.headerOffending.length ? `; offending: ${data.headerOffending.join("; ")}` : ""}; card text ${textSummary(data.smallestCardFont)}; page text ${textSummary(data.smallestPageFont)}`);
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
  for (const [w, h] of EXTRA_INFO_SIZES) cases.push(await openCase(w, h, "10", ++index));
  for (const [w, h] of SIZES) cases.push(await openCase(w, h, "draft3", ++index));
  for (const [w, h] of [[800, 600], [480, 400]]) cases.push(await openPopoverCase(w, h, ++index));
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
  await writeFile(reportPath, JSON.stringify({ evidenceClass: "synthetic browser fit check (dev mock, fixture heroes)", revision, baseUrl, edge, cases, exitCode }, null, 2));
  await writeFile(join(runDir, "live-fit.run.log"), `${runLog.join("\n")}\n`);
}
process.exitCode = exitCode;
