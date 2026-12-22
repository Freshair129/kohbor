# CR draft 2026-12-22: the desktop app signs in with a Kohbor Account

Status: the owner approved the design on 2026-12-22 (chat, "อนุมัติตามแบบ"). The wording below is drafted by an
agent and awaits the owner's read. It does not edit `contracts/**` or the decision log.
Design: `coord:reports/2026-12-22-kohbor-account-login-design.md`.

## Owner statements (chat, 2026-12-22)

- "เห็นหน้า G1 แล้ว แต่มันเป็นการให้ล็อกอินด้วยตัว Google ได้คือเราไม่ต้องการให้ใช้ Google Login ผ่านตัว แอปใช้ได้แค่ตอนสมัครบนหน้าเว็บแต่ถ้าจะล็อกอินเข้ามาในเดสก์ท็อปแอปจะต้องใช้เป็นเกาะเบาะAccount เท่านั้นเป็นระบบคล้ายๆสตรีมก็ได้หรือเฟซอิทก็ได้"
- "กรอกในแอป"
- "ชื่อบัญชี Kohbor"
- "อนุมัติตามแบบ"
- "เอาแบบ faceit เลย ไม่เอาแบบเป็นจอซ้อนในแอป ลายละเอียดก็เอาให้เหมือนกัน" (with a picture of the FACEIT client's sign-in window)
- "เอาตามที่เเนะนำ" (to: a separate small window; the password typed on the Kohbor website). This replaces "กรอกในแอป".

## Proposed changes

| Record | Today | Becomes |
|---|---|---|
| ACCOUNT-001 | External provider through the system browser; no credentials entered in Kohbor | An account is created by a Google sign-up on the Kohbor website. The desktop app signs in through the system browser on the Kohbor website's sign-in page, which takes only the account name and password; the password never passes through the app, and the app offers no Google sign-in. Signed out, the app is a small window with the logo and one button |
| ACCOUNT-002 | Stores a keyed hash of the subject, no email | The service holds the Google email and profile (already so, DEC-ALPHA-AUTH-DEVIATION), a password hash held by the auth provider, and an account name that is never shown to other users |
| DEC-ACCOUNT-IDENTITY | Google only, no password, no recovery | Google only for account creation; name and password sign-in on the website for the app; reset by signing in with Google on the website |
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

- Until the current-password setting is on and tested (go-live step 5), a password session could change the password.
- Someone who knows an account name can keep it locked for addresses that never signed in to it (20 failures an hour).
- The sign-in code is not single use: whoever holds both the code and the app's verifier can use it again for 60 seconds.

## Screens not changed

The account screens that no build can reach yet (display name, delete account, sign out everywhere) still speak of
Google in their draft wording. They are rewritten when those actions are built.

## Changed test expectation

`tests/account-registration.test.ts` no longer forbids the word "password" in account copy: the sign-in copy now names
the Kohbor account password.

## Not decided

Lawyer items (lawful basis, minimum age, terms and privacy notice) now also cover a password and an account name.
The Thai wording of the new screens has had no native-speaker review.
