// node --test --test-isolation=none supabase/functions/kohbor-login/login.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { addressGroup, handleExchange, handleLogin } from './handler.ts';
import { handleAccount } from '../kohbor-account/handler.ts';
import { googleSignInTime } from '../_shared/session.ts';

function deps(over = {}) {
  const seen = { begin: [], grant: [], succeeded: 0, discarded: 0 };
  return {
    seen,
    secret: 'synthetic-server-secret',
    now: () => 1000,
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

const verifier = 'v'.repeat(43);
const challenge = createHash('sha256').update(verifier).digest('base64url');
const form = (login, password) => ({ login, password, challenge });
const exchangeDeps = (over = {}) => ({
  secret: 'synthetic-server-secret',
  now: () => 1010,
  async refresh(token) {
    return token === 'rt'
      ? { status: 200, body: { access_token: 'at2', refresh_token: 'rt2', expires_in: 3600, user: { email: 'a@example.test', user_metadata: { full_name: 'S' } } } }
      : { status: 400, body: {} };
  },
  ...over,
});

test('a right name and password give a one-time code and no token', async () => {
  const d = deps();
  const r = await handleLogin(form('  Somchai_Mid ', 'right-password'), '1.2.3.4', d);
  assert.equal(r.status, 200);
  assert.deepEqual(Object.keys(r.body), ['code']);
  assert.doesNotMatch(Buffer.from(r.body.code, 'base64url').toString('latin1'), /rt|example/);
  assert.equal(d.seen.succeeded, 1);
});

test('the code gives a session only with the verifier, in time, and without the email', async () => {
  const { body } = await handleLogin(form('somchai_mid', 'right-password'), '', deps());
  const ok = await handleExchange({ code: body.code, verifier }, exchangeDeps());
  assert.equal(ok.status, 200);
  assert.equal(ok.body.access_token, 'at2');
  assert.doesNotMatch(JSON.stringify(ok.body), /example\.test/);
  for (const [input, over] of [
    [{ code: body.code, verifier: 'w'.repeat(43) }, {}],
    [{ code: body.code, verifier }, { now: () => 2000 }],
    [{ code: body.code, verifier }, { secret: 'other' }],
    [{ code: `${body.code.slice(0, -4)}AAAA`, verifier }, {}],
  ]) {
    assert.deepEqual(await handleExchange(input, exchangeDeps(over)), { status: 401, body: { error: 'bad_code' } });
  }
});

test('a password without the app challenge is refused before any check', async () => {
  const d = deps();
  assert.equal((await handleLogin({ login: 'somchai_mid', password: 'right-password' }, '', d)).status, 400);
  assert.equal(d.seen.grant.length, 0);
});

test('unknown name and wrong password answer the same and both reach the auth server', async () => {
  const d = deps();
  const unknown = await handleLogin(form('nobody_here', 'right-password'), '', d);
  const wrong = await handleLogin(form('somchai_mid', 'x'), '', d);
  assert.deepEqual(unknown, wrong);
  assert.deepEqual(wrong, { status: 401, body: { error: 'bad_credentials' } });
  assert.equal(d.seen.grant.length, 2);
  assert.equal(d.seen.succeeded, 0);
});

test('a refused attempt never reaches the auth server', async () => {
  const d = deps({ begin: async () => null });
  assert.equal((await handleLogin(form('somchai_mid', 'right-password'), '', d)).status, 429);
  assert.equal(d.seen.grant.length, 0);
});

test('a failing auth server is not counted as a wrong password', async () => {
  const d = deps({ grant: async () => ({ status: 500, body: null }) });
  assert.equal((await handleLogin(form('somchai_mid', 'x'), '', d)).status, 503);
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

// Two presses of Save overlap: both read "no name yet", the first one inserts the name, and the second insert hits
// the unique key. `after` is the name this account has when it is read again.
const overlapping = (after) => {
  const reads = [null, after];
  return accountDeps({ currentName: async () => reads.shift(), claimName: async () => 'taken' });
};

test('a repeated save whose name this account already got is a success', async () => {
  assert.deepEqual(await handleAccount(set, fresh, overlapping('somchai_mid')), { status: 200, body: { login: 'somchai_mid' } });
});

test('a name that another account has is still taken', async () => {
  assert.deepEqual(await handleAccount(set, fresh, overlapping(null)), { status: 409, body: { error: 'taken' } });
});

test('a repeated save with a different name says the name is fixed, not taken', async () => {
  assert.deepEqual(await handleAccount(set, fresh, overlapping('first_name')), { status: 409, body: { error: 'name_fixed' } });
});

test('a failed second read is an error, never a success or a taken name', async () => {
  const reads = [async () => null, async () => { throw new Error('read'); }];
  const d = accountDeps({ currentName: () => reads.shift()(), claimName: async () => 'taken' });
  await assert.rejects(handleAccount(set, fresh, d), /read/);
});

test('IPv6 addresses in one /64 count as one client', () => {
  assert.equal(addressGroup('2001:db8:1:2::1'), addressGroup('2001:0DB8:0001:0002:ffff:ffff:ffff:ffff'));
  assert.notEqual(addressGroup('2001:db8:1:2::1'), addressGroup('2001:db8:1:3::1'));
  assert.equal(addressGroup('2001:db8::1'), '2001:db8:0:0::/64');
  assert.equal(addressGroup('203.0.113.7'), '203.0.113.7');
  assert.equal(addressGroup('::ffff:203.0.113.7'), '::ffff:203.0.113.7');
  assert.equal(addressGroup(''), '');
});
