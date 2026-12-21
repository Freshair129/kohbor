// node --test --test-isolation=none supabase/functions/measure-health/validate.test.mjs
// Checks validate.ts against docs/data/measure-health-events.json (the single home of the field list).
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { parseRequest, ENUMS, PERF_MAX, CONTEXT_KEYS } from './validate.ts';

const spec = JSON.parse(readFileSync(new URL('../../../docs/data/measure-health-events.json', import.meta.url), 'utf8'));
const ID = 'a'.repeat(32);
const context = { app_version: '0.4.0-alpha.5', windows_build: 26300, channel: 'alpha', gpu_vendor: 'nvidia', gpu_tier: 'mid', ram_bucket: '16_32', screen_bucket: 'fhd' };
const stat = (m, p) => ({ median: m, p95: p });
const ev = (event, data) => ({ event, time: '2026-12-22T03:47Z', installation_id: ID, consent_version: 1, context: { ...context }, data });
const crash = () => ev('crash', { module: 'overlay', code: 'panic_3' });
const failure = () => ev('failure', { area: 'gsi_connect', reason: 'timeout' });
const perf = () => ev('perf_session', { cpu_pct: stat(3.1, 9), ram_mb: stat(410, 480), frame_ms: stat(4, 9.5), detect_ms: stat(12, 40) });

test('valid events, consent and delete parse', () => {
  for (const e of [crash(), failure(), perf()]) assert.equal(parseRequest(e)?.kind, 'event');
  assert.equal(parseRequest({ kind: 'consent', installation_id: ID, purpose: 'P-HEALTH', state: 'granted', consent_version: 1, time: '2026-12-22T03:47Z' })?.kind, 'consent');
  assert.equal(parseRequest({ kind: 'delete', installation_id: ID, purpose: 'P-HEALTH' })?.kind, 'delete');
});

test('the code agrees with the spec file', () => {
  assert.deepEqual(Object.keys(spec.context).sort(), [...CONTEXT_KEYS].sort());
  for (const k of ['channel', 'gpu_vendor', 'gpu_tier', 'ram_bucket', 'screen_bucket']) assert.deepEqual(spec.context[k].values, ENUMS[k], k);
  assert.deepEqual(spec.events.map(e => e.id), ['crash', 'failure', 'perf_session']);
  assert.deepEqual(spec.events[0].data.module.values, ENUMS.module);
  assert.deepEqual(spec.events[1].data.area.values, ENUMS.area);
  assert.deepEqual(spec.events[0].data.code.values, ENUMS.code);
  assert.deepEqual(spec.events[1].data.reason.values, ENUMS.reason);
  for (const [k, max] of Object.entries(PERF_MAX)) assert.equal(spec.events[2].data[k].max, max, k);
});

test('an unknown field anywhere rejects the whole request', () => {
  for (const make of [crash, failure, perf]) {
    for (const where of ['top', 'context', 'data']) {
      const e = make();
      if (where === 'top') e.stack = 'C:\\x'; else e[where].extra = 1;
      assert.equal(parseRequest(e), null, `${e.event}.${where}`);
    }
  }
  assert.equal(parseRequest({ kind: 'delete', installation_id: ID, purpose: 'P-HEALTH', email: 'a@b' }), null);
});

test('missing, mistyped and out-of-range values are rejected', () => {
  const miss = crash(); delete miss.data.code; assert.equal(parseRequest(miss), null);
  assert.equal(parseRequest(ev('crash', { module: 'overlay', code: 'C:\\Users\\x' })), null);
  assert.equal(parseRequest(ev('crash', { module: 'dota2.exe', code: 'x' })), null);
  assert.equal(parseRequest(ev('crash', { module: 'overlay', code: 'a1' })), null, 'a well-formed code outside the list is rejected');
  assert.equal(parseRequest(ev('failure', { area: 'update', reason: 'other_reason' })), null);
  assert.equal(parseRequest({ ...crash(), installation_id: 'A'.repeat(32) }), null);
  assert.equal(parseRequest({ ...crash(), consent_version: 0 }), null);
  assert.equal(parseRequest({ ...crash(), event: 'usage' }), null);
  assert.equal(parseRequest(ev('perf_session', { cpu_pct: stat(5, 1), ram_mb: stat(1, 2), frame_ms: stat(1, 2), detect_ms: stat(1, 2) })), null);
  assert.equal(parseRequest(ev('perf_session', { cpu_pct: stat(1, 2e9), ram_mb: stat(1, 2), frame_ms: stat(1, 2), detect_ms: stat(1, 2) })), null);
  const bad = crash(); bad.context.windows_build = 5; assert.equal(parseRequest(bad), null);
  assert.equal(parseRequest({ kind: 'consent', installation_id: ID, purpose: 'P-USAGE', state: 'granted', consent_version: 1, time: '2026-12-22T03:47Z' }), null);
  assert.equal(parseRequest('x'), null);
  assert.equal(parseRequest(null), null);
  assert.equal(parseRequest([]), null);
});
