// node --test --test-isolation=none supabase/functions/measure-health/status.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { answerFor, secondsToNextUtcDay } from './status.ts';

const NOON = Date.UTC(2026, 11, 22, 12, 0, 0);

test('ok and consent_missing keep their meaning', () => {
  assert.deepEqual(answerFor('ok', NOON), { status: 200, body: { ok: true }, headers: {} });
  assert.equal(answerFor('consent_missing', NOON).status, 409);
});

test('both caps answer 429 with the cap name and a Retry-After to the end of the UTC day', () => {
  for (const cap of ['cap_installation', 'cap_global']) {
    const a = answerFor(cap, NOON);
    assert.equal(a.status, 429);
    assert.deepEqual(a.body, { error: cap });
    assert.equal(a.headers['Retry-After'], String(12 * 3600));
  }
});

test('Retry-After counts to the next UTC midnight and is at least one second', () => {
  assert.equal(secondsToNextUtcDay(Date.UTC(2026, 11, 22, 23, 59, 59)), 1);
  assert.equal(secondsToNextUtcDay(Date.UTC(2026, 11, 22, 0, 0, 0)), 86400);
  assert.equal(secondsToNextUtcDay(Date.UTC(2026, 11, 31, 23, 0, 0)), 3600, 'year end');
  assert.equal(secondsToNextUtcDay(Date.UTC(2026, 11, 22, 23, 59, 59, 999)), 1);
});

test('an unknown or missing status is unavailable, never a success', () => {
  for (const v of [null, undefined, '', 'weird', 7, { ok: true }]) {
    const a = answerFor(v, NOON);
    assert.equal(a.status, 503);
    assert.deepEqual(a.body, { error: 'unavailable' });
  }
});
