// node --test --test-isolation=none supabase/functions/kohbor-login/login.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { handleLogin } from './handler.ts';
import { handleAccount } from '../kohbor-account/handler.ts';
import { googleSignInTime } from '../_shared/session.ts';

function deps(over = {}) {
  const seen = { begin: [], grant: [], succeeded: 0, discarded: 0 };
  return {
    seen,
    async begin(name) { seen.begin.push(name); return 7; },
    async succeeded() { seen.succeeded++; },
    async discard() { seen.discarded++; },
    async findEmail(name) { return name === 'somchai_mid' ? 'a@example.test' : null; },
    async grant(email, password) {
      seen.grant.push(email);
      return password === 'right-password'
        ? { status: 200, body: { access_token: 'at', refresh_token: 'rt', expires_in: 3600, user: { email, user_metadata: { full_name: 'S' } } } }
        : { status: 400, body: { error: 'invalid_grant' } };
    },
    ...over,
  };
}

test('a right name and password give a session without the email', async () => {
  const d = deps();
  const r = await handleLogin({ login: '  Somchai_Mid ', password: 'right-password' }, '1.2.3.4', d);
  assert.equal(r.status, 200);
  assert.equal(r.body.access_token, 'at');
  assert.doesNotMatch(JSON.stringify(r.body), /example\.test/);
  assert.equal(d.seen.succeeded, 1);
});

test('unknown name and wrong password answer the same and both reach the auth server', async () => {
  const d = deps();
  const unknown = await handleLogin({ login: 'nobody_here', password: 'right-password' }, '', d);
  const wrong = await handleLogin({ login: 'somchai_mid', password: 'x' }, '', d);
  assert.deepEqual(unknown, wrong);
  assert.deepEqual(wrong, { status: 401, body: { error: 'bad_credentials' } });
  assert.equal(d.seen.grant.length, 2);
  assert.equal(d.seen.succeeded, 0);
});

test('a refused attempt never reaches the auth server', async () => {
  const d = deps({ begin: async () => null });
  assert.equal((await handleLogin({ login: 'somchai_mid', password: 'right-password' }, '', d)).status, 429);
  assert.equal(d.seen.grant.length, 0);
});

test('a failing auth server is not counted as a wrong password', async () => {
  const d = deps({ grant: async () => ({ status: 500, body: null }) });
  assert.equal((await handleLogin({ login: 'somchai_mid', password: 'x' }, '', d)).status, 503);
  assert.equal(d.seen.discarded, 1);
});

const jwt = (amr) => `h.${Buffer.from(JSON.stringify({ amr })).toString('base64url')}.s`;

test('only a Google sign-in counts as a Google session', () => {
  assert.equal(googleSignInTime(jwt([{ method: 'oauth', timestamp: 100 }])), 100);
  assert.equal(googleSignInTime(jwt([{ method: 'password', timestamp: 100 }])), null);
  assert.equal(googleSignInTime(jwt([{ method: 'oauth', timestamp: 1 }, { method: 'password', timestamp: 2 }])), null);
  assert.equal(googleSignInTime('not-a-token'), null);
});

function accountDeps(over = {}) {
  const seen = { passwords: 0, claimed: [] };
  return {
    seen,
    async currentName() { return null; },
    async checkAllowed() { return true; },
    async nameTaken() { return false; },
    async claimName(_u, name) { seen.claimed.push(name); return 'ok'; },
    async setPassword() { seen.passwords++; return 'ok'; },
    ...over,
  };
}
const fresh = { userId: 'u', googleSignInAt: 1000, now: 1100 };
const set = { action: 'set', login: 'Somchai_Mid', password: '0123456789' };

test('the account step refuses a password session and an old Google session', async () => {
  for (const caller of [{ ...fresh, googleSignInAt: null }, { ...fresh, now: 2000 }]) {
    const d = accountDeps();
    assert.equal((await handleAccount(set, caller, d)).status, 401);
    assert.equal(d.seen.passwords, 0);
  }
});

test('setting stores a lower-case name; reserved names and short passwords are refused', async () => {
  const d = accountDeps();
  assert.deepEqual((await handleAccount(set, fresh, d)).body, { login: 'somchai_mid' });
  assert.equal((await handleAccount({ ...set, login: 'admin' }, fresh, d)).body.error, 'bad_name');
  assert.equal((await handleAccount({ ...set, password: '123456789' }, fresh, d)).body.error, 'bad_password');
});

test('an existing name is kept and the same step resets the password', async () => {
  const d = accountDeps({ currentName: async () => 'somchai_mid' });
  assert.equal((await handleAccount({ ...set, login: 'other_name' }, fresh, d)).body.error, 'name_fixed');
  assert.equal((await handleAccount({ action: 'set', password: '0123456789' }, fresh, d)).status, 200);
  assert.equal(d.seen.claimed.length, 0);
});
