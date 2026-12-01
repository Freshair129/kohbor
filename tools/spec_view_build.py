#!/usr/bin/env python3
"""Build docs/data/spec-view.html: the offline view of the data specification.

One self-contained HTML file (no network, no external script or font). It embeds
contracts/event-catalog.json and the files in docs/data, so it opens from disk
with a double click. The files stay the source; this page is a generated view.

  python -I -B tools/spec_view_build.py            write docs/data/spec-view.html
  python -I -B tools/spec_view_build.py --check    exit 1 if the page is out of date
"""
from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs" / "data" / "spec-view.html"
SOURCES = [
    ("events", "contracts/event-catalog.json"),
    ("detection", "docs/data/event-detection.json"),
    ("blocks", "docs/data/gsi-blocks.json"),
    ("binfields", "docs/data/gsi-binary-fields.json"),
    ("readpaths", "docs/data/gsi-read-paths.json"),
    ("captured", "docs/data/gsi-captured-paths.json"),
    ("findings", "docs/data/capture-findings.json"),
]


def load() -> tuple[dict, list[dict]]:
    data: dict = {}
    meta: list[dict] = []
    for key, rel in SOURCES:
        raw = (ROOT / rel).read_bytes()
        data[key] = json.loads(raw.decode("utf-8"))
        meta.append({"file": rel, "sha256": hashlib.sha256(raw).hexdigest()})
    return data, meta


def build() -> str:
    data, meta = load()
    payload = json.dumps({"data": data, "meta": meta}, ensure_ascii=False, separators=(",", ":"))
    payload = payload.replace("<", "\\u003c").replace("\u2028", "\\u2028").replace("\u2029", "\\u2029")
    return TEMPLATE.replace("__PAYLOAD__", payload)


def main(argv: list[str]) -> int:
    html = build()
    if "--check" in argv:
        current = OUT.read_text(encoding="utf-8") if OUT.exists() else ""
        if current != html:
            print("spec_view_build: docs/data/spec-view.html is out of date; run tools/spec_view_build.py")
            return 1
        print("spec_view_build: spec-view.html is up to date")
        return 0
    OUT.write_text(html, encoding="utf-8", newline="\n")
    print(f"spec_view_build: wrote {OUT.relative_to(ROOT)} ({len(html):,} bytes)")
    return 0


TEMPLATE = r"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Kohbor Data Spec</title>
<style>
:root{--bg:#ffffff;--fg:#1c2430;--muted:#5b6675;--panel:#f3f5f8;--line:#d8dde5;--ok:#1b7a4b;--warn:#a15c00;--bad:#b3261e;--accent:#1f6f8b}
@media (prefers-color-scheme:dark){:root{--bg:#161b22;--fg:#e6eaf0;--muted:#9aa5b4;--panel:#1d242d;--line:#2d3743;--ok:#3cc8b4;--warn:#f2b544;--bad:#ff5a4a;--accent:#6cb6d6}}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.5 system-ui,-apple-system,"Segoe UI",Roboto,"Noto Sans Thai","Leelawadee UI",sans-serif}
main{max-width:1280px;margin:0 auto;padding:20px 16px 64px;display:flex;flex-direction:column;gap:22px}
h1{font-size:28px;margin:0;font-weight:600}
h2{font-size:19px;margin:0;font-weight:600}
.lede{color:var(--muted);margin:4px 0 0}
.tiles{display:grid;grid-template-columns:repeat(auto-fit,minmax(150px,1fr));gap:10px}
.tile{background:var(--panel);border:1px solid var(--line);border-radius:8px;padding:12px}
.tile b{display:block;font-size:28px;font-variant-numeric:tabular-nums;font-weight:600}
.tile span{color:var(--muted);font-size:13px}
.bar{display:flex;gap:8px;align-items:center;flex-wrap:wrap}
.bar h2{margin-right:auto}
.bar label{color:var(--muted);font-size:13px}
select,input[type=search]{background:var(--panel);color:var(--fg);border:1px solid var(--line);border-radius:6px;padding:5px 8px;font:inherit}
input[type=search]{min-width:220px}
.wrap{overflow-x:auto;border:1px solid var(--line);border-radius:8px;max-height:640px;overflow-y:auto}
table{border-collapse:collapse;width:100%;min-width:760px;font-size:13px}
th,td{text-align:left;padding:7px 10px;border-bottom:1px solid var(--line);vertical-align:top}
th{position:sticky;top:0;background:var(--panel);color:var(--muted);font-weight:600;z-index:1}
td.mono,.mono{font-family:ui-monospace,Consolas,"Cascadia Mono",monospace;font-size:12px;word-break:break-word}
.pill{display:inline-block;padding:0 8px;border-radius:99px;border:1px solid var(--line);white-space:nowrap}
.ok{color:var(--ok)}.warn{color:var(--warn)}.bad{color:var(--bad)}
.note{background:var(--panel);border:1px solid var(--line);border-radius:8px;padding:14px 16px}
.note ul{margin:6px 0 0;padding-left:20px;display:flex;flex-direction:column;gap:6px}
.src{font-size:12px;color:var(--muted)}
.src code{font-family:ui-monospace,Consolas,monospace}
.count{color:var(--muted);font-size:13px}
details{margin:0}
summary{cursor:pointer;color:var(--accent)}
pre{margin:6px 0 0;white-space:pre-wrap;word-break:break-word;font:12px/1.4 ui-monospace,Consolas,monospace}
</style>
</head>
<body>
<main>
<div>
  <h1>Kohbor Data Spec</h1>
  <p class="lede">The central specification of events and Dota 2 game-state (GSI) data: the event catalog, what each event reads, the 15 GSI data blocks with examples, the paths the app reads, and what the real captures showed. This page is generated from the files in the repository and works offline. If it disagrees with a file, the file is right: rebuild with <code>python -I -B tools/spec_view_build.py</code>.</p>
  <p class="src" id="src"></p>
</div>

<div class="tiles" id="tiles"></div>

<section>
  <div class="bar"><h2>All events</h2>
    <label for="ev-status">Status</label><select id="ev-status"><option value="">All</option></select>
    <label for="ev-cat">Category</label><select id="ev-cat"><option value="">All</option></select>
    <input type="search" id="ev-q" placeholder="Search events" aria-label="Search events">
  </div>
  <p class="count" id="ev-count"></p>
  <div class="wrap"><table id="ev-table"><thead><tr><th>Event id</th><th>ไทย</th><th>English</th><th>Category</th><th>Status</th><th>Detector</th><th>Milestone</th><th>Voiced</th><th>Rank</th><th>Default thresholds</th></tr></thead><tbody></tbody></table></div>
</section>

<section>
  <div class="bar"><h2>What each event reads</h2><input type="search" id="rl-q" placeholder="Search" aria-label="Search detection inputs"></div>
  <p class="lede">Which inputs each detector reads and where its rule is defined. The rule itself lives in EVENT-AUDIO-SPEC section 2 and the event notes in the catalog; this table does not restate it.</p>
  <div class="wrap"><table id="rl-table"><thead><tr><th>Event id</th><th>Input read</th><th>Where the rule is defined</th></tr></thead><tbody></tbody></table></div>
</section>

<section>
  <div class="bar"><h2>GSI data blocks</h2><input type="search" id="bl-q" placeholder="Search" aria-label="Search blocks"></div>
  <p class="lede">The game registers 15 data blocks (found as name_v1 strings in the installed game file; Valve publishes no official list). A block is sent only if the app lists it in its configuration file.</p>
  <div class="wrap"><table id="bl-table"><thead><tr><th>Block</th><th>Data for a playing player</th><th>App requests it</th><th>What it carries</th><th>Example (identifiers removed)</th><th>Bytes per payload</th></tr></thead><tbody></tbody></table></div>
</section>

<section>
  <div class="bar"><h2>What the game code can send, by block</h2><input type="search" id="bf-q" placeholder="Search field names" aria-label="Search field names"></div>
  <p class="lede" id="bf-lede"></p>
  <div class="wrap"><table id="bf-table"><thead><tr><th>Block</th><th>Names</th><th>Field names found in the game file</th></tr></thead><tbody></tbody></table></div>
</section>

<section>
  <div class="bar"><h2>Game state paths the app reads</h2>
    <label for="rp-reader">Read by</label><select id="rp-reader"><option value="">All</option></select>
    <input type="search" id="rp-q" placeholder="Search path or use" aria-label="Search read paths"></div>
  <p class="lede">Every GSI path the intake code reads or deliberately never reads, and the gaps (reader "none": captured but read by nobody yet), with the range it accepts. A value outside the range counts as invalid, not as zero.</p>
  <p class="count" id="rp-count"></p>
  <div class="wrap"><table id="rp-table"><thead><tr><th>Group</th><th>Path</th><th>Accepted range</th><th>Read by</th><th>In real capture</th><th>Used for</th></tr></thead><tbody></tbody></table></div>
</section>

<section>
  <div class="bar"><h2>What the game really sent</h2>
    <label for="cp-reader">Read by</label><select id="cp-reader"><option value="">All</option></select>
    <input type="search" id="cp-q" placeholder="Search path" aria-label="Search captured paths"></div>
  <p class="lede">Every path found in the redacted capture of the six original blocks (2026-12-01). The app does not keep raw payloads; these files come from the one-off capture tool.</p>
  <p class="count" id="cp-count"></p>
  <div class="wrap"><table id="cp-table"><thead><tr><th>Path</th><th>Type</th><th>Values seen</th><th>Payloads</th><th>App</th><th>Read by</th></tr></thead><tbody></tbody></table></div>
</section>

<section>
  <div class="bar"><h2>What the captures showed</h2><input type="search" id="fd-q" placeholder="Search" aria-label="Search findings"></div>
  <div class="wrap"><table id="fd-table"><thead><tr><th>Measure</th><th>Value</th><th>Note</th></tr></thead><tbody></tbody></table></div>
</section>

<div class="note">
  <h2>How this spec is kept in step</h2>
  <ul>
    <li>One home: <code>contracts/event-catalog.json</code> and <code>docs/data/*.json</code> in the repository. This page is a view built from those files by <code>tools/spec_view_build.py</code>, and <code>--check</code> fails when the page is out of date. It reads nothing from the network.</li>
    <li>The rules for changing the files are in <code>docs/data/README.md</code>. Documents link to the files instead of restating them.</li>
    <li>The app does not read the catalog from disk at run time: the Rust host compiles it into the program and the UI imports it at build time, so changing it takes a rebuild. The default thresholds are also written as constants in the Rust detector; tests compare them with the file.</li>
    <li>The copy of this page that was published as a cloud Artifact is no longer maintained; this local page is the one to use.</li>
  </ul>
</div>
</main>

<script id="payload" type="application/json">__PAYLOAD__</script>
<script>
(function(){
  var P = JSON.parse(document.getElementById('payload').textContent);
  var D = P.data;
  function el(tag, text, cls){var e=document.createElement(tag); if(text!==undefined&&text!==null) e.textContent=String(text); if(cls) e.className=cls; return e;}
  function td(text, cls){return el('td', text, cls);}
  function str(v){ if(v===null||v===undefined) return ''; if(typeof v==='object') return JSON.stringify(v); return String(v); }
  function fillSelect(id, values){ var s=document.getElementById(id); values.forEach(function(v){var o=document.createElement('option'); o.value=v; o.textContent=v; s.appendChild(o);}); }
  function uniq(a){ return Array.from(new Set(a)).filter(function(x){return x!=='' && x!==undefined;}).sort(); }
  function match(text, q){ return !q || text.toLowerCase().indexOf(q.toLowerCase())>=0; }
  function bind(ids, fn){ ids.forEach(function(id){ var e=document.getElementById(id); e.addEventListener('input', fn); e.addEventListener('change', fn); }); fn(); }
  function body(id){ var b=document.querySelector('#'+id+' tbody'); b.replaceChildren(); return b; }
  function val(id){ return document.getElementById(id).value; }

  // source line
  var src = document.getElementById('src');
  src.textContent = 'Built from: ' + P.meta.map(function(m){return m.file+' ('+m.sha256.slice(0,10)+')';}).join(', ');

  // events
  var events = (D.events.events||[]).map(function(e){
    var tun = Object.keys(e.tunables||{}).map(function(k){
      var t=e.tunables[k]; var d=Array.isArray(t.default)?'['+t.default.join(', ')+']':String(t.default);
      return k+' = '+d+(t.unit?' '+t.unit:'');
    }).join('; ');
    return {id:e.id, th:(e.labels&&e.labels.th)||'', en:(e.labels&&e.labels.en)||'', category:e.category, status:e.status, source:e.source,
      milestone:e.detector_milestone, voiced:!!e.voiced_default, critical:!!e.critical_media_required, rank:e.ordinary_rank==null?'':String(e.ordinary_rank), tun:tun};
  });
  var tiles = document.getElementById('tiles');
  [[events.length,'events in catalog'],
   [events.filter(function(e){return e.status==='active';}).length,'active'],
   [events.filter(function(e){return e.status==='proposed_unavailable';}).length,'proposed, unavailable'],
   [events.filter(function(e){return e.voiced;}).length,'voiced by default'],
   [events.filter(function(e){return e.category==='critical';}).length,'critical (need authorized media)']
  ].forEach(function(t){var d=el('div',null,'tile'); d.appendChild(el('b',t[0])); d.appendChild(el('span',t[1])); tiles.appendChild(d);});
  fillSelect('ev-status', uniq(events.map(function(e){return e.status;})));
  fillSelect('ev-cat', uniq(events.map(function(e){return e.category;})));
  var pillCls={active:'ok',proposed_unavailable:'warn',test_only:'bad'};
  bind(['ev-status','ev-cat','ev-q'], function(){
    var b=body('ev-table'), n=0, q=val('ev-q');
    events.forEach(function(e){
      if(val('ev-status')&&e.status!==val('ev-status')) return;
      if(val('ev-cat')&&e.category!==val('ev-cat')) return;
      if(!match([e.id,e.th,e.en,e.tun,e.source].join(' '), q)) return;
      var tr=document.createElement('tr');
      tr.append(td(e.id,'mono'), td(e.th), td(e.en), td(e.category));
      var st=td(''); st.appendChild(el('span',e.status,'pill '+(pillCls[e.status]||''))); tr.append(st);
      tr.append(td(e.source), td(e.milestone), td(e.voiced?'yes':'no'), td(e.rank), td(e.tun,'mono'));
      b.appendChild(tr); n++;
    });
    document.getElementById('ev-count').textContent = n+' of '+events.length+' events';
  });

  // detection
  bind(['rl-q'], function(){
    var b=body('rl-table'), q=val('rl-q');
    D.detection.forEach(function(r){ if(!match([r.id,r.input,r.rule].join(' '),q)) return;
      var tr=document.createElement('tr'); tr.append(td(r.id,'mono'), td(r.input), td(r.rule)); b.appendChild(tr); });
  });

  // blocks
  bind(['bl-q'], function(){
    var b=body('bl-table'), q=val('bl-q');
    D.blocks.forEach(function(r){ if(!match([r.block,r.summary,str(r.example)].join(' '),q)) return;
      var tr=document.createElement('tr');
      var ex=td(''); var ex_s=str(r.example); if(ex_s.length>160){ var d=document.createElement('details'); d.appendChild(el('summary', ex_s.slice(0,120)+' ...')); d.appendChild(el('pre', typeof r.example==='object'?JSON.stringify(r.example,null,1):ex_s)); ex.appendChild(d);} else { ex.appendChild(el('span',ex_s,'mono')); }
      tr.append(td(r.block,'mono'), td(str(r.data_for_player)), td(str(r.requested_by_app)), td(r.summary), ex, td(str(r.bytes_per_payload)));
      b.appendChild(tr); });
  });

  // binary fields
  document.getElementById('bf-lede').textContent = (D.binfields.how_to_read||'') + ' ' + (D.binfields.game_build_note||'');
  bind(['bf-q'], function(){
    var b=body('bf-table'), q=val('bf-q');
    (D.binfields.blocks||[]).forEach(function(r){ var f=(r.fields_named_in_the_game_file||[]); if(!match(r.block+' '+f.join(' '),q)) return;
      var tr=document.createElement('tr'); tr.append(td(r.block,'mono'), td(f.length), td(f.join(', '),'mono')); b.appendChild(tr); });
  });

  // read paths
  fillSelect('rp-reader', uniq(D.readpaths.map(function(r){return r.reader;})));
  bind(['rp-reader','rp-q'], function(){
    var b=body('rp-table'), n=0, q=val('rp-q');
    D.readpaths.forEach(function(r){
      if(val('rp-reader')&&r.reader!==val('rp-reader')) return;
      if(!match([r.group,r.path,r.range,r.use].join(' '),q)) return;
      var tr=document.createElement('tr');
      tr.append(td(r.group), td(r.path,'mono'), td(r.range), td(r.reader), td(r.captured), td(r.use)); b.appendChild(tr); n++; });
    document.getElementById('rp-count').textContent = n+' of '+D.readpaths.length+' paths';
  });

  // captured paths
  fillSelect('cp-reader', uniq(D.captured.map(function(r){return r.reader;})));
  bind(['cp-reader','cp-q'], function(){
    var b=body('cp-table'), n=0, q=val('cp-q');
    D.captured.forEach(function(r){
      if(val('cp-reader')&&r.reader!==val('cp-reader')) return;
      if(!match(r.path+' '+str(r.seen),q)) return;
      var tr=document.createElement('tr');
      tr.append(td(r.path,'mono'), td(r.type), td(str(r.seen)), td(str(r.count)), td(r.read), td(r.reader)); b.appendChild(tr); n++; });
    document.getElementById('cp-count').textContent = n+' of '+D.captured.length+' paths';
  });

  // findings
  bind(['fd-q'], function(){
    var b=body('fd-table'), q=val('fd-q');
    D.findings.forEach(function(r){ if(!match([r.item,r.value,r.note].join(' '),q)) return;
      var tr=document.createElement('tr'); tr.append(td(r.item), td(r.value), td(r.note)); b.appendChild(tr); });
  });
})();
</script>
</body>
</html>
"""

if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
