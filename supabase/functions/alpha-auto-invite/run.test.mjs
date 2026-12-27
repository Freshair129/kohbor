import assert from 'node:assert/strict';
import test from 'node:test';

const runner = await import('./run.mjs').catch(() => ({}));
const TOKEN = 'expected-token-for-test-only';

function makeDb({ people = [], tokenValid = true } = {}) {
  const calls = [];
  let nextLink = 1;
  return {
    calls,
    async checkToken(token) { calls.push(['checkToken', token]); return tokenValid && token === TOKEN; },
    async getTemplate() { calls.push(['getTemplate']); return { subject: 'Hello {name}', body: 'Visit {link}' }; },
    async getBatch() { calls.push(['getBatch']); return people; },
    async issueLink(userId, hash) { const id = nextLink++; calls.push(['issueLink', userId, hash]); return id; },
    async revokeLink(linkId) { calls.push(['revokeLink', linkId]); },
    async setInvited(userId) { calls.push(['setInvited', userId]); },
    async recordRun(sent, failed, error) { calls.push(['recordRun', sent, failed, error]); },
  };
}

function request(token = TOKEN) {
  return new Request('https://edge.invalid/alpha-auto-invite', {
    method: 'POST',
    headers: { 'x-auto-invite-token': token },
    body: '{}',
  });
}

async function call(db, options = {}) {
  assert.equal(typeof runner.handleAutoInvite, 'function', 'run.mjs must export handleAutoInvite');
  return runner.handleAutoInvite(request(options.token), {
    db,
    getMailAccount: options.getMailAccount ?? (() => ({ user: 'owner@gmail.test', pass: 'not-a-real-password' })),
    openMail: options.openMail ?? (async () => ({ async send() {}, async reset() {}, async quit() {} })),
    createKey: options.newKey ?? (() => 'test-link-key'),
    hashKey: options.sha256Hex ?? (async value => `hash:${value}`),
  });
}

function captureConsole() {
  const entries = [];
  const original = {};
  for (const level of ['log', 'info', 'warn', 'error', 'debug']) {
    original[level] = console[level];
    console[level] = (...args) => entries.push(args.map(String).join(' '));
  }
  return {
    entries,
    restore() { for (const [level, method] of Object.entries(original)) console[level] = method; },
  };
}

test('rejects a wrong run token with 401 before mail or queue access', async () => {
  const db = makeDb({ tokenValid: false });
  let mailAccountRead = false;
  const res = await call(db, { token: 'wrong-token', getMailAccount: () => { mailAccountRead = true; return null; } });
  assert.equal(res.status, 401);
  assert.deepEqual(db.calls.map(call => call[0]), ['checkToken']);
  assert.equal(mailAccountRead, false);
});

test('records mail_not_configured and sends nothing when the mailbox is absent', async () => {
  const db = makeDb({ people: [{ user_id: 'user-1', email: 'one@example.test', name: 'One' }] });
  let sends = 0;
  const res = await call(db, { getMailAccount: () => null, openMail: async () => ({ async send() { sends += 1; } }) });
  assert.equal(res.status, 200);
  assert.deepEqual(await res.json(), { sent: 0, failed: 0 });
  assert.equal(sends, 0);
  assert.ok(db.calls.some(call => call[0] === 'recordRun' && call[1] === 0 && call[2] === 0 && call[3] === 'mail_not_configured'));
});

test('revokes the failed invite link, marks the other two invited, returns counts, and logs no secrets', async () => {
  const people = [
    { user_id: 'user-1', email: 'one@example.test', name: 'One' },
    { user_id: 'user-2', email: 'two@example.test', name: 'Two' },
    { user_id: 'user-3', email: 'three@example.test', name: 'Three' },
  ];
  const db = makeDb({ people });
  let keyNumber = 0;
  const sentTo = [];
  const log = captureConsole();
  try {
    const res = await call(db, {
      newKey: () => `secret-link-key-${++keyNumber}`,
      openMail: async () => ({
        async send(_from, to) { sentTo.push(to); if (to === people[1].email) throw Object.assign(new Error('synthetic send failure'), { code: 550 }); },
        async reset() {},
        async quit() {},
      }),
    });
    assert.equal(res.status, 200);
    assert.deepEqual(await res.json(), { sent: 2, failed: 1 });
  } finally {
    log.restore();
  }
  assert.deepEqual(sentTo, people.map(person => person.email));
  assert.deepEqual(db.calls.filter(call => call[0] === 'revokeLink'), [['revokeLink', 2]]);
  assert.deepEqual(db.calls.filter(call => call[0] === 'setInvited').map(call => call[1]), ['user-1', 'user-3']);
  assert.deepEqual(db.calls.filter(call => call[0] === 'recordRun').at(-1), ['recordRun', 2, 1, 'mail_send_failed']);
  const output = log.entries.join('\n');
  for (const secret of [TOKEN, 'owner@gmail.test', ...people.map(person => person.email), 'secret-link-key-1', 'secret-link-key-2', 'secret-link-key-3']) {
    assert.equal(output.includes(secret), false, `console output must not contain ${secret}`);
  }
});

const three = () => ['1', '2', '3'].map(n => ({ user_id: `user-${n}`, email: `p${n}@example.test`, name: '' }));
const count = (db, name) => db.calls.filter(call => call[0] === name).length;
const lastRun = db => db.calls.filter(call => call[0] === 'recordRun').at(-1);

// A timed-out reply may still arrive and be read as the answer to the next command, so the connection cannot be reused.
// A socket error has no reply code.
for (const code of [0, 421, undefined, 'ECONNRESET']) {
  test(`stops the run when the mail connection is lost (code ${code}) and issues no more links`, async () => {
    const db = makeDb({ people: three() });
    let resets = 0;
    const res = await call(db, { openMail: async () => ({
      async send() { throw Object.assign(new Error('synthetic'), { code }); },
      async reset() { resets += 1; },
      async quit() {},
    }) });
    assert.deepEqual(await res.json(), { sent: 0, failed: 1 });
    assert.equal(count(db, 'issueLink'), 1);
    assert.deepEqual(db.calls.filter(call => call[0] === 'revokeLink'), [['revokeLink', 1]]);
    assert.equal(resets, 0);
    assert.deepEqual(lastRun(db), ['recordRun', 0, 1, 'mail_connection_lost']);
  });
}

test('checks the connection before issuing the next link', async () => {
  const db = makeDb({ people: three() });
  const res = await call(db, { openMail: async () => ({ async send() {}, async reset() { throw new Error('synthetic'); }, async quit() {} }) });
  assert.deepEqual(await res.json(), { sent: 1, failed: 0 });
  assert.equal(count(db, 'issueLink'), 1);
  assert.deepEqual(lastRun(db), ['recordRun', 1, 0, 'mail_connection_lost']);
});

test('a refused recipient does not stop the others', async () => {
  const db = makeDb({ people: three() });
  const res = await call(db, { openMail: async () => ({
    async send(_from, to) { if (to === 'p1@example.test') throw Object.assign(new Error('synthetic'), { code: 550 }); },
    async reset() {},
    async quit() {},
  }) });
  assert.deepEqual(await res.json(), { sent: 2, failed: 1 });
  assert.deepEqual(lastRun(db), ['recordRun', 2, 1, 'mail_send_failed']);
});

test('tries again to mark a person invited after the mail has gone', async () => {
  const db = makeDb({ people: three() });
  let tries = 0;
  db.setInvited = async () => { tries += 1; if (tries === 1) throw new Error('synthetic'); };
  const res = await call(db);
  assert.deepEqual(await res.json(), { sent: 3, failed: 0 });
  assert.equal(tries, 4);
  assert.deepEqual(lastRun(db), ['recordRun', 3, 0, null]);
});

test('stops sending when nobody can be marked invited, and keeps the link that was mailed', async () => {
  const db = makeDb({ people: three() });
  db.setInvited = async () => { throw new Error('synthetic'); };
  const res = await call(db);
  assert.deepEqual(await res.json(), { sent: 1, failed: 0 });
  assert.equal(count(db, 'issueLink'), 1);
  assert.equal(count(db, 'revokeLink'), 0);
  assert.deepEqual(lastRun(db), ['recordRun', 1, 0, 'mark_invited_failed']);
});
