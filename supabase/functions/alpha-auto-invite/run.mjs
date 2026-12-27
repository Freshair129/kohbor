import { ADDRESS, buildMessage, fill } from '../_shared/mail.ts';
import { FROM_NAME, SITE, newKey, sha256Hex } from '../_shared/invite.ts';

function reply(status, body) {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'Cache-Control': 'no-store' },
  });
}

async function record(db, sent, failed, error) {
  try {
    await db.recordRun(sent, failed, error);
    return true;
  } catch {
    return false;
  }
}

// The mail has gone, so an unmarked person would get another one on the next run.
const MARK_TRIES = 3;
async function markInvited(db, userId) {
  for (let i = 0; i < MARK_TRIES; i += 1) {
    try { await db.setInvited(userId); return true; } catch { /* try again */ }
  }
  return false;
}

// Only a refusal (a 4xx or 5xx reply other than 421 "service closing") leaves a connection that can be used again. After a
// timeout or a socket error a late reply would be read as the answer to the next command.
const connectionLost = error => !(error?.code >= 400 && error.code <= 599) || error.code === 421;

export async function handleAutoInvite(request, {
  db,
  getMailAccount,
  openMail,
  createKey = newKey,
  hashKey = sha256Hex,
}) {
  if (request.method !== 'POST') return reply(405, { error: 'method' });

  const token = request.headers.get('x-auto-invite-token') ?? '';
  let authorized = false;
  try { authorized = await db.checkToken(token) === true; } catch { authorized = false; }
  if (!authorized) return reply(401, { error: 'unauthorized' });

  let people;
  try {
    people = await db.getBatch();
    if (!Array.isArray(people)) throw new Error('batch_unavailable');
  } catch {
    return await record(db, 0, 0, 'batch_failed')
      ? reply(200, { sent: 0, failed: 0 })
      : reply(503, { error: 'unavailable' });
  }
  if (!people.length) {
    return await record(db, 0, 0, null)
      ? reply(200, { sent: 0, failed: 0 })
      : reply(503, { error: 'unavailable' });
  }

  let account = null;
  try { account = getMailAccount(); } catch { account = null; }
  if (!account) {
    return await record(db, 0, 0, 'mail_not_configured')
      ? reply(200, { sent: 0, failed: 0 })
      : reply(503, { error: 'unavailable' });
  }

  let template;
  try {
    template = await db.getTemplate();
    if (!template || typeof template.subject !== 'string' || typeof template.body !== 'string' || !template.body.includes('{link}')) {
      throw new Error('template_unavailable');
    }
  } catch {
    return await record(db, 0, people.length, 'template_not_configured')
      ? reply(200, { sent: 0, failed: people.length })
      : reply(503, { error: 'unavailable' });
  }

  let client;
  try { client = await openMail(account); } catch {
    return await record(db, 0, people.length, 'mail_unavailable')
      ? reply(200, { sent: 0, failed: people.length })
      : reply(503, { error: 'unavailable' });
  }

  let sent = 0;
  let failed = 0;
  let lastError = null;
  let attemptedSends = 0;
  try {
    for (const person of people) {
      if (!person || typeof person.user_id !== 'string' || !ADDRESS.test(person.email ?? '')) {
        failed += 1;
        lastError ??= 'invalid_recipient';
        continue;
      }

      if (attemptedSends > 0) {
        try { await client.reset(); } catch { lastError = 'mail_connection_lost'; break; }
      }

      let linkId;
      let key;
      try {
        key = createKey();
        linkId = await db.issueLink(person.user_id, await hashKey(key));
        if (linkId == null) throw new Error('link_issue_failed');
      } catch {
        failed += 1;
        lastError ??= 'link_issue_failed';
        continue;
      }

      try {
        attemptedSends += 1;
        const vars = { name: typeof person.name === 'string' ? person.name : '', email: person.email, link: `${SITE}/get.html#${key}` };
        await client.send(account.user, person.email, buildMessage({
          fromName: FROM_NAME,
          from: account.user,
          to: person.email,
          subject: fill(template.subject, vars),
          body: fill(template.body, vars),
          date: new Date(),
          id: crypto.randomUUID(),
        }));
      } catch (error) {
        failed += 1;
        const lost = connectionLost(error);
        if (lost) lastError = 'mail_connection_lost'; else lastError ??= 'mail_send_failed';
        try { await db.revokeLink(linkId); } catch { lastError = 'link_revoke_failed'; }
        if (lost) break;
        continue;
      }

      sent += 1;
      if (!(await markInvited(db, person.user_id))) { lastError = 'mark_invited_failed'; break; }
    }
  } finally {
    try { await client.quit(); } catch { /* keep the run result private and continue reporting */ }
  }

  return await record(db, sent, failed, lastError)
    ? reply(200, { sent, failed })
    : reply(503, { error: 'unavailable' });
}
