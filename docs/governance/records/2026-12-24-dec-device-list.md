# Decision record 2026-12-24: device list with latest IP and country (DEC-DEVICE-LIST-20261224)

Recorded by an agent from the owner's chat. Not yet entered in `contracts/decisions.json` or the decision log, and
PEER-009 is not yet amended: another task held those files (pull request 414) when this was written.

## Owner words

- "ทำไม่นี่ด้วย IP น่าจะเก็บแล้วแต่คือเก็บมาเพื่อที่จะได้รู้พิกัดว่าโอเคคนที่โหลดไปใช้อยู่ตรงไหนบ้างเราจะได้วางแผนในการทำ infrastructure ต่อได้" (the request)
- "ใช้ร่างนี้ได้" (the Thai card text)
- "ใช้ A" (after the choice: replace the older rule narrowly, keep the rule, or wait for a lawyer)

Another session relayed a different answer the same day ("ตัด IP กับเวลาใช้ล่าสุดออกไปก่อน"). "ใช้ A" was typed
later, directly to the recording agent.

## Decision

An account may see its own signed-in sessions. A PC reports to the account service only while its player has
switched reporting on (off by default, per account): the fixed label "Windows PC", platform, app version and the
time. The service records, per signed-in session, the first and last time seen and the latest IP address and
country. Recipient: Kohbor's own Supabase project only. Purposes: the player's own device list, and country counts
for planning server locations. A row not seen for 90 days is deleted; switching off deletes that PC's row; ending
the session or deleting the account deletes it. No device limit and no remote sign-out from this list. Scope:
invite-only alpha.

It replaces, for this purpose only:

- DEC-AUDIT-PACK-A-20261215 C-A/D3 "no IP history": the latest address per session is kept while reporting is on;
  there is still no address history.
- Rule 26 and PEER-009: the exception below.
- R4 of the registration UX.

DEC-MEASURE-HEALTH-20261221 is unchanged: measurement data still stores no IP.

## Not decided

Traffic-data retention duty (lawyer). Lawful basis, final retention numbers, minimum age. Who besides the owner may
read the table, and whether reads are logged (they are not today). Public sign-up. The English card text is not
reviewed.

## Still to apply

1. `contracts/decisions.json`: entry `DEC-DEVICE-LIST-20261224` with the text above.
2. PEER-009 in `contracts/requirements.json`, then regenerate SRS and RTM. Add after the deny list: "Exception
   (DEC-DEVICE-LIST-20261224): while a player has switched device reporting on, the service may persist for each
   signed-in session a fixed device label, platform, app version, first and last time seen, and the latest IP address
   and country, for at most 90 days after the last report. It keeps no past addresses and no past last-seen times."
   The acceptance scenario AC-PEER-009 needs the same exception.
3. The decision log and changelog entries.
4. A requirement id for the device list itself; none exists.
