# CR draft 2026-12-22: the desktop app signs in with a Kohbor Account

Status: the owner approved the design on 2026-12-22 (chat, "อนุมัติตามแบบ"). The wording below is drafted by an
agent and awaits the owner's read. It does not edit `contracts/**` or the decision log.
Design: `coord:reports/2026-12-22-kohbor-account-login-design.md`.

## Owner statements (chat, 2026-12-22)

- "เห็นหน้า G1 แล้ว แต่มันเป็นการให้ล็อกอินด้วยตัว Google ได้คือเราไม่ต้องการให้ใช้ Google Login ผ่านตัว แอปใช้ได้แค่ตอนสมัครบนหน้าเว็บแต่ถ้าจะล็อกอินเข้ามาในเดสก์ท็อปแอปจะต้องใช้เป็นเกาะเบาะAccount เท่านั้นเป็นระบบคล้ายๆสตรีมก็ได้หรือเฟซอิทก็ได้"
- "กรอกในแอป"
- "ชื่อบัญชี Kohbor"
- "อนุมัติตามแบบ"

## Proposed changes

| Record | Today | Becomes |
|---|---|---|
| ACCOUNT-001 | External provider through the system browser; no credentials entered in Kohbor | An account is created by a Google sign-up on the Kohbor website. The desktop app signs in with the Kohbor account name and password, typed in the app; the app never stores or logs the password and offers no Google sign-in |
| ACCOUNT-002 | Stores a keyed hash of the subject, no email | The service holds the Google email and profile (already so, DEC-ALPHA-AUTH-DEVIATION), a password hash held by the auth provider, and an account name that is never shown to other users |
| DEC-ACCOUNT-IDENTITY | Google only, no password, no recovery | Google only for account creation; password sign-in in the app; reset by signing in with Google on the website |
| DEC-REQUIRED-SIGNIN-GATE-20261216, clause 2 | Any Google account may sign in | Any Google account may register; the app is entered with the Kohbor account. All other clauses unchanged |

## Security rules that come with the change

- A player's admin rights work only from a Google-authenticated session, never from a password session.
- Account creation through any provider other than Google is refused by an auth hook, enabled before the email
  provider is turned on. Rollback: turn the email provider off.
- Wrong name and wrong password give the same answer; attempts are throttled.

## Residual risk

The auth provider's own password endpoint is public once the email provider is on. Someone who knows a player's Gmail
address can try passwords there without our throttle and with no per-account cap. The app's access token carries the
email claim.

## Screens not changed

The account screens that no build can reach yet (display name, delete account, sign out everywhere) still speak of
Google in their draft wording. They are rewritten when those actions are built.

## Changed test expectation

`tests/account-registration.test.ts` no longer forbids the word "password" in account copy: this request puts a
password field in the app.

## Not decided

Lawyer items (lawful basis, minimum age, terms and privacy notice) now also cover a password and an account name.
The Thai wording of the new screens has had no native-speaker review.
