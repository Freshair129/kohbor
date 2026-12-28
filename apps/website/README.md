# Kohbor / เกาะเบาะ — website

Three public pages and one private page, plain HTML, CSS and JavaScript with no build step.

Status (2026-12-16): the landing page, the sign-up page and the download page were redesigned on the owner's request
"design a production-ready landing page that shows the features and has a complete sign-up and download system".
The work was done on branch `website/landing-production-20261216`, in pull request Freshair129/kohbor#250 to `main`, opened on
the owner's word "เปิด PR" (2026-12-17).
On the owner's word "ปล่อย preview" (2026-12-16) the uncommitted working tree was deployed as a Vercel **preview**:
`https://kohbor-site-prototype-ftvfgppb4-pornpons-projects.vercel.app` (behind Vercel login). On "ปล่อย preview ใหม่"
(2026-12-17), after the film section was added, a second preview was made the same way:
`https://kohbor-site-prototype-h5zeeqbim-pornpons-projects.vercel.app`.

**The previews no longer exist.** Both addresses above were deleted from Vercel on 2026-12-20 on the owner's word
("ลบ preview ftvfgppb4 กับ h5zeeqbim ด้วย"), so the links are dead; the checks recorded below under "Checked on the Vercel
preview" describe deployments that are gone. A third preview, `kohbor-site-prototype-ffvibmpvo`, was made on 2026-12-20 from
a checkout of `main` on the owner's word "deploy" (same files as production) and deleted the same day on the owner's word.
The branch and its worktree were also deleted on 2026-12-20 on the owner's word, after the merge.

**In production since 2026-12-20.** On the owner's word "ก็จัดการเลย" (2026-12-20, in reply to the note that production must be
deployed from the folder holding the film files) the branch was brought up to date with `main`, deployed to production with
the film, and the pull request merged. `https://kohbor-site-prototype.vercel.app` now serves this page
(deployment `kohbor-site-prototype-jqarg5ej4`). The page it replaced is deployment `kohbor-site-prototype-82l1a2ucw`
(2026-12-16), which Vercel keeps: promoting it again is the way back. The owner's go-ahead covers the merge and the deploy; it
is not recorded here as approval of the design or of each line of copy.

**Production deploy 2026-12-22** (`kohbor-site-prototype-d5w4ayil5`), on the owner's order to go live with the
Kohbor account sign-in: adds `login.html` and the account step on `register.html`, deployed from the
`feat/required-signin-alpha6-20261222` branch before its merge (PR 338). The separate Thai and English views of
`login.html` were not part of that deploy.

**Production deploy 2026-12-23** (`kohbor-site-prototype-337mjv2eq`), on the owner's order "deploy หน้าล็อกอินบนเว็บ": the
separate Thai and English views of `login.html` (`login.html`, `js/login.js`, `css/site.css`) from `main` at `c82ca336`.
`index.html` was deliberately deployed as it already was in production, so one wording line that was on `main` then ("Power
rune เกิดใน") did not go live with it. The deployment it replaced is `kohbor-site-prototype-pvr9x31yd`; promoting it is the way back.
Checked: the live files equal the deployed ones; `login.html` shows both languages in a browser. Not checked: a sign-in
started from the app.

## The pages

| Page | Who reaches it | What it does |
| --- | --- | --- |
| `index.html` | Everyone | Landing page: what Kohbor is, one match in seven moments, every feature with an honest status label, what it refuses to do, what goes online, how to join, what's new, questions |
| `register.html` | From every "join the queue" button | Consent, then Google sign-in through Supabase Auth, then a queue ticket (place in the queue, or "invited") |
| `get.html#<key>` | Only from the emailed invitation link | Asks the download function for a short-lived installer link and starts the download. No page links here (owner decision in `docs/design/ALPHA-LAUNCH.md`) |
| `login.html` | Opened by the desktop app | Account name and password, then back to the app. Thai and English are separate views: `?lang=` from the app, else the site's saved choice, else Thai |
| `changelog.html` | From "What's new" links | Release notes and the feature-by-version table. Updated every release |
| `admin.html` | Owner only, not linked | Overview, command center, queue, tickets and email settings. See "Admin page" below |

The flow a tester follows: landing page → sign up with Google → queue ticket → set a Kohbor account name and password on the
same page → invitation email with a personal link → download page → install → sign in from the app (`login.html`) → connect
to Dota 2. The full description and its sources are in section 0 of `docs/design/ALPHA-LAUNCH.md`. Signing in again with the same account shows the current place; it never adds a second entry
(`join_alpha_waitlist` ignores a repeat).

The pages call four functions: `alpha-waitlist` and `alpha-download` (unchanged by the 2026-12-16 redesign), and, since
2026-12-22, `kohbor-account` (account step of `register.html`) and `kohbor-login` (`login.html`).

## Run it

```
node serve.mjs 4173
```

Then open `http://127.0.0.1:4173/`. The server binds to 127.0.0.1, has no dependencies, and sends the same response headers as
`vercel.json` so the content security policy is exercised locally.

The live sign-up and download functions accept requests only from the Vercel site, so they cannot be reached from localhost.
To try those flows locally, start the server with a stand-in for the service:

```
node serve.mjs 4173 --mock
```

In mock mode `js/register.js` and `js/get.js` are served with the Supabase address replaced by `/__mock` on the same server.
Nothing leaves the machine and no real account is used. Choose the answer the stand-in gives by opening:

```
http://127.0.0.1:4173/__mock/set?waitlist=queued|invited|down|signin&download=ok|invalid|not_ready|down&auth=ok|cancel
```

`download=ok` hands back a one-line text file, not an installer. The download page needs a key in the address to show the
download button, for example `get.html#` followed by 32 to 64 letters or digits; without one it shows the "no invitation yet" state.

## What is here

| Path | Role |
| --- | --- |
| `css/site.css` | One stylesheet for `index.html`, `register.html`, `get.html` |
| `js/site.js` | Landing page: language switch, the match clock (a tab list), the rotating speech bubble, the film player, current section in the header |
| `assets/film/kohbor-film.mp4`, `.webm` | The 20-second film rendered on 2026-11-21 (11.2 MB and 9.5 MB). **Not in git** (`.gitignore`, owner decision 2026-11-21). The copy is kept in `F:\kohbor-coord\design\website-20261121\assets\film\`; put both files here before a deploy, or the page shows the still with no controls |
| `assets/film/film-still.jpg` | The still of that same render (from the same ledger folder). It is the picture shown before the film plays and when the film file is missing |
| `js/register.js`, `js/get.js` | Sign-up and download logic. Same requests as before; the visible states are new |
| `js/changelog.js` | Language switch of `changelog.html`, moved out of the page so inline scripts can be forbidden |
| `css/register.css`, `js/admin.js` | Still used by `changelog.html` and `admin.html`. Not changed |
| `assets/scene/chair.png` | The hero illustration the owner approved (2026-12-04). `chair.webp` and `chair-960.webp` are smaller copies of it for delivery; the PNG stays as the fallback and the share image |
| `assets/brand/icon-bowl-red.svg` | The approved icon |
| `vercel.json`, `.vercelignore` | Response headers, and what is left out of a deploy |
| `serve.mjs` | Local server and the mock mode. Not deployed |
| `studio.html`, `vendor/`, `js/main.js`, `js/stage.js`, `js/film.js`, `assets/film/poster.jpg`, `assets/heroes/`, `assets/map/`, `assets/mark.svg` | The earlier scroll-film page and the tools that render the film. No page loads them any more. They are left in the repository and excluded from deploys; deleting them is the owner's decision |

`assets/screens/` holds four real captures of the app (Lab builds 0.4.0-alpha.4 and alpha.5, Thai interface, taken 2026-12-12 to 2026-12-22), shown in the `#screens` section of `index.html`. They are cropped to remove the Windows taskbar, and the hero-pick picture is cut to the right-hand panels so no player name or chat is shown. They contain Dota 2 art owned by Valve. Replace them when the interface changes.

## Design decisions (the author's, for the owner to accept or change)

1. **The friend speaks.** The hero is the approved chair illustration with the approved headline; the friend's lines appear in a
   speech bubble. The same bubble carries the section "one match, what the friend behind you says": seven moments from draft to
   game over, each with what is said, how it reaches the player, and which feature it is.
2. **Every feature carries its status.** Solid chip = in this release and on for everyone; dashed = in this release but off by
   default or in Lab; dotted = not in this release. The labels come from the feature table in `CHANGELOG.md` for the version shown.
3. **Nothing is invented.** Sample numbers are marked as samples. The queue ticket on the landing page shows "?" because the page
   does not know the visitor's place. No testimonial, user count, rating or price appears.
4. **A landing page, not the app** (owner, 2026-11-21): no side rails, no status readouts. Only the Command Deck tokens are used:
   IBM Plex Sans Thai, IBM Plex Mono for numerals, charcoal, bone and barber red.
5. **The 3D stage and all game art are gone from the landing page; the film stays** (owner, 2026-12-17: "use the earlier video,
   do not just drop it"). The earlier page drew Valve hero portraits and a traced map while its footer said it used no game
   imagery. The new page plays the film as a rendered file in its own section under the hero. The file used is the 2026-11-21
   render, the one the public page already serves: its map is a drawn contour shape and it shows no hero art, so the footer stays
   true. The current `js/film.js` would render a different film (traced map, hero icons, the newer headline); it was not
   re-rendered. `assets/film/poster.jpg` belongs to that later render and is not used.
   - The film says "see, hear, ask". The page marks voice questions as Coming and the live minimap as Preview, so the three parts
     are listed under the film with the same status chips as the feature list. Each part has a time button that jumps to it.
   - The film opens with the earlier headline "คุณขับ เราเกาะเบาะ / You drive. We ride along.", not the hero's
     "ไม่ได้จับเมาส์ แต่ขอลุ้นด้วย". It is the film as it was made; changing it means rendering a new one.
   - About 10 MB: nothing is fetched until the film is half in view (or play is pressed). It plays muted and loops while in view
     and stops when it is not. With reduced motion or the browser's data saver it waits for the play button. On screens up to
     640 px wide it shows the middle 4:3 of the frame, edge to edge (the film was composed to keep everything inside that part).
     Without JavaScript the browser's own controls show.
6. **The download link is not on the site**, as decided in `ALPHA-LAUNCH.md`. The landing page explains that the link arrives by
   email; `get.html` without a valid key explains what to do instead of showing a dead button.
7. **Readable without JavaScript.** The landing page shows all seven moments and all content. The sign-up and download pages
   need JavaScript and say so.

## Response headers

`vercel.json` keeps `X-Robots-Tag: noindex, nofollow`, `nosniff` and `Referrer-Policy: no-referrer`, and adds `X-Frame-Options: DENY`,
a `Permissions-Policy`, and a content security policy: scripts only from this site, styles from this site and Google Fonts, fonts
from Google Fonts, images and video from this site, connections only to the Supabase project, no frames, no form posts. The policy applies to
every page including `admin.html`. If a page is given an inline `<script>` in future, it will not run; put it in a file.

## Every release

Update in the same change as `CHANGELOG.md` and `changelog.html`:

- `index.html`: the version and date in the hero facts; the version in the leads of "One match" and "What it does"; the
  "What's new" block (version, date, five bullets); the status chips of any feature whose label changed.
- Check the "known limit" notes under each phase against the release's known issues.

## Checked, and not checked

Checked on 2026-12-16 in the built-in browser pane (Chromium) against `node serve.mjs 4173 --mock`, with the `vercel.json` headers on:

- `node --check` passes for `serve.mjs`, `js/site.js`, `js/register.js`, `js/get.js`, `js/changelog.js`.
- Landing page: every section renders in Thai and English at 375 x 812, 768 x 1024, 1366 x 768 and 1920 x 1080; no horizontal page
  scroll at any of the four (document width equals viewport width). Fonts and both hero image sizes load.
- Match clock: seven tabs, one visible panel, arrow keys and End move the selection and the focus.
- No content-security-policy violation in the console on `index.html`, `register.html`, `get.html`, `changelog.html`, `admin.html`.
- Sign-up, through the stand-in service: consent enables the button; queued shows ticket number 12 and the address is cleaned;
  invited shows the invited ticket; cancelled sign-in, service down and expired sign-in each show their own message and leave the
  form usable. The one-time verifier is removed from storage after use.
- Download, through the stand-in service: no key and a malformed key show the "no invitation yet" state; a valid-looking key shows
  the button; invalid link, no file yet and service down each show their own message; the success path shows "starting", the
  fallback link, and re-enables the button after four seconds. The success path was exercised with a substituted answer so that
  no file was downloaded; the stand-in endpoint itself was checked separately and returns the stand-in file address.
- `changelog.html` language switch works from the external script; `changelog.html#features` lands on the feature table.

Checked on 2026-12-17, the film section, same local setup (server restarted so the changed policy applies):

- `node --check js/site.js` passes; `vercel.json` parses; the page's policy carries `media-src 'self'`.
- At the top of the page only the still is fetched; the film file is requested when the frame is half in view, then plays.
- Play and pause button, and its label, follow the state; a time button jumps to its part and plays; the part being shown is
  marked; scrolling away pauses and scrolling back resumes; after pressing pause it stays paused when scrolled back.
- Seven frames looked at (3.0, 6.2, 9.6, 13.0, 15.8, 17.9, 19.7 s): captions readable, no hero art, no traced map.
- 375 x 812: the 4:3 crop is edge to edge, the caption and all map labels are inside it, no horizontal page scroll. Also no
  horizontal scroll at 768, 1366 and 1920; at 1920 the frame lines up with the hero text.
- English: heading, button and the three parts switch; no Thai left visible in the section.
- Film file missing (sources pointed at files that do not exist): the still stays, the button, the time and the time buttons
  go, the three parts and their chips stay.
- No console message other than the two deliberate 404s of the missing-file check.
- Not checked for the film: the reduced-motion and data-saver paths (read in the code only), the browser's own controls with
  JavaScript off, Safari and Firefox playback, a real phone, and the film playing in a browser on a deployed address.

Checked on the second Vercel preview, 2026-12-17 (`…-h5zeeqbim-…`, requests through `vercel curl`, not a browser):

- `vercel inspect` reports target `preview`, status Ready. Production still serves the earlier page.
- The five pages, `css/site.css`, `js/site.js`, `assets/film/film-still.jpg`, `kohbor-film.mp4` (11,229,944 bytes) and
  `kohbor-film.webm` (9,515,787 bytes) return 200. So the films are uploaded although git ignores them.
- `assets/film/poster.jpg`, `js/film.js`, `js/stage.js`, `studio.html`, `README.md`, `serve.mjs`, `assets/map/field.png` and
  `.vercel/project.json` return 404.
- The page's policy carries `media-src 'self'`; the other security headers are unchanged.
- A byte-range request for the first 1024 bytes of the mp4 answers with `Content-Range: bytes 0-1023/11229944` (seeking works).
- The pre-flight request of `alpha-waitlist` and `alpha-download` answers 204 with this preview as the allowed origin.

Checked on the Vercel preview, 2026-12-16 (requests through `vercel curl`, not a browser):

- `vercel inspect` reports target `preview`. Production still serves the earlier page (it loads `js/main.js`).
- The five pages, the stylesheet, the four scripts and the images return 200; `README.md`, `serve.mjs`, `studio.html`,
  `js/main.js`, `vendor/`, `assets/map/` and `.vercel/` return 404.
- Every response carries the security headers from `vercel.json`, with the Supabase address in `connect-src`; assets carry
  `Cache-Control: public, max-age=86400`.
- The live functions accept the preview address: the pre-flight request of `alpha-waitlist` and `alpha-download` answers 204 with
  the preview as the allowed origin; `alpha-download` answers 403 `invalid` to a malformed key (rejected before any database
  call); `alpha-waitlist` answers 401 without a sign-in.

Reported by the owner, 2026-12-17 (the owner's own test, not the author's): asked whether the film and the sign-up passed on the
second preview, the owner answered "ผ่านแล้ว" (passed). The author did not see that test and has no record of which browser or
device was used. The answer covers the film and signing up; it was not asked about the emailed download link or `admin.html`.

Checked on production, 2026-12-20, right after the deploy (`https://kohbor-site-prototype.vercel.app`):

- By direct requests: the five pages, both stylesheets, the five scripts, the hero images, the icon, the film still and both
  film files return 200. `assets/film/poster.jpg`, `js/main.js`, `js/film.js`, `js/stage.js`, `studio.html`, `vendor/`,
  `README.md`, `serve.mjs`, `assets/map/`, `assets/heroes/` and `.vercel/` return 404. The security headers are present with
  `media-src 'self'`. A byte-range request on the mp4 answers 206.
- The live functions accept the production address: both pre-flight requests answer 204 with it as the allowed origin;
  `alpha-download` answers 403 `invalid` to a malformed key.
- In the built-in browser pane (Chromium, 1024 px wide, not signed in): the landing page loads its fonts and hero image, shows
  seven match tabs, fetches no film at the top and plays the film when it is scrolled to; `register.html` shows the consent box;
  `get.html` without a key shows the "open the link from your email" state; `changelog.html#features` lands on the table;
  `admin.html` shows its signed-out page. No console message on any of the five.

Not checked:

- **The rest of the real flow.** Downloading a real installer with a real invitation link needs an emailed link. Signing in on
  the production address was not done by the author (it needs the owner's account); the previews were not opened in a browser
  by the author (they sit behind Vercel login).
- `admin.html` after sign-in under the new policy (only the signed-out page was loaded).
- Firefox, Safari, a real phone, touch, a screen reader, colour-vision simulation, the OS reduced-motion setting, print.
- The Thai and English wording has been read only by the author. The privacy and trademark wording is not a legal review.
- Page weight and loading speed were not measured.

## Deployment

Project `kohbor-site-prototype` in the owner's Vercel scope. `vercel deploy` makes a preview address; `vercel deploy --prod` replaces
the public page. Both are the owner's call. The previews were made by copying the project link (`.vercel/project.json`, not in
git) from the ledger folder `F:\kohbor-coord\design\website-20261121\` into this folder and running
`vercel deploy --yes --target=preview`; production on 2026-12-20 by `vercel deploy --prod --yes` from the same folder. That
folder was the branch's worktree, which is gone; deploy from `apps/website` in a checkout of `main` instead, after copying the
project link and the film files from the ledger folder (done this way for the third preview). Before a deploy, the two film files must be in `assets/film/` (see "What is here"); they
are not in git, so a deploy made from a clean checkout has no film. A preview address under the project is accepted by the two functions. Google sign-in
returns only to addresses on the Supabase redirect allow-list, which is kept narrow on purpose
(`docs/design/ALPHA-LAUNCH.md`, "Auth"). Since 2026-12-28 it holds no preview address, so **Google sign-in does not work on a
preview**. To test one, add that preview's full address, and remove it afterwards; do not add a pattern with `*` in the host.

Production 2026-12-23 (screenshots section and the 5-minute wording on the admin page): `kohbor-site-prototype-pbstfg7o8`, from branch `web/real-screenshots-20261223` at `d0196fc3` before it was merged; it replaced `kohbor-site-prototype-hjoc8izmn`. Rollback: `vercel promote` the earlier address. Deploy `main` again only after that branch is merged, or these changes come off the site.

Production 2026-12-23, later ("invited today" box on the admin page): `kohbor-site-prototype-exulbi6xm`, from `253dac12`; it replaced `kohbor-site-prototype-pbstfg7o8`.

## Visit counting

Vercel Web Analytics (owner request 2026-12-23): `index`, `register`, `get` and `changelog` load `js/analytics.js` and `/_vercel/insights/script.js`; `login` and `admin` do not. `js/analytics.js` removes the address's query (except `utm_*`) and fragment before anything is sent, so the download key and sign-in codes stay in the browser. The CSP `connect-src` includes `'self'` for this. The pages' privacy wording states that visits are counted. Numbers are in the Vercel dashboard, project `kohbor-site-prototype`, Analytics.

Production 2026-12-23, visit counting: `kohbor-site-prototype-o4gbj9x1p`, from `62792f5e`; it replaced `kohbor-site-prototype-exulbi6xm`. Checked on the live site: the script and the view request answer 200, and the address sent had no fragment and only `utm_*` in its query.

## Admin dashboard

`admin.html` has five tabs: overview, command center, queue (filter by status, day, text), tickets and email settings. Overview: a range (24 hours, today, yesterday, 7 days, 30 days, all, or one picked day), split by hour or by day, four totals that choose what is charted, a time-of-day card, queue donut, funnel of the period's sign-ups and site visits. All buckets are Thai time (UTC+7); Vercel visit days are UTC days and have no hourly figure. A download is a gate pass with a recorded time (`alpha_download_events`, from 2026-12-23); a period before that log is drawn as unknown, not zero. Command center (`js/admin-command.js`): what needs attention now, one card per part of the back office, scheduled jobs (only the automatic invite job reports its runs) and a list of what the page cannot do yet. It calls only actions the server already has. `js/admin-charts.js` holds the Thai-time helpers and SVG charts, `js/admin-dash.js` the overview. They need the `stats` action of the `alpha-admin` function and `supabase/sql/20261223095625_alpha_download_events.sql`; without them the page still works and says what is missing. Site visits also need the Supabase secret `VERCEL_ANALYTICS_TOKEN` (the owner creates it).

Production 2026-12-23, admin dashboard: `kohbor-site-prototype-ow730fc97`, from `42f9fa18`; it replaced `kohbor-site-prototype-o4gbj9x1p`. The signed-in view was not checked on the live site.

The admin sign-in is kept in the browser (`localStorage`) for four hours from the Google sign-in, renewed with the refresh token, and removed by "Sign out". The queue tab uses the full screen width and shows which mailbox sent each invitation (`Mail 01`, full address in the line above the table); this needs `supabase/sql/20261223101859_alpha_sent_from.sql` and new versions of `alpha-admin` and `alpha-auto-invite`. Invitations sent before that have no sender on record.

Production 2026-12-23, queue table and four-hour sign-in: `kohbor-site-prototype-d3fmdhcd7`, from `75d934bf`; it replaced `kohbor-site-prototype-ow730fc97`. The signed-in view was not checked on the live site.

The queue and settings tabs show the sending address (`alpha-admin` returns `mail_from` to the signed-in admin), and the template editor previews the filled-in mail with sample data and warns about any `{...}` other than `{name}`, `{email}` and `{link}`.

Production 2026-12-23, sending address and mail preview: `kohbor-site-prototype-1e8hl8qag`, from `78980a3c`, with `alpha-admin` version 11; it replaced `kohbor-site-prototype-d3fmdhcd7`.

Production 2026-12-25 05:34 (UTC+7), hourly overview and command center on the admin page: `kohbor-site-prototype-29ndhm7sr`, from `a1652627` (PR 436); it replaced `kohbor-site-prototype-drsws7kyk` (production since 2026-12-24 21:51). Rollback: `vercel promote` the earlier address. Before the deploy, the live pages, scripts and styles differed from `main` only in the admin files; after it they all matched. The owner signed in and reported that the admin page works well (2026-12-25); the tester handoff's step-by-step table is not filled in.

Production 2026-12-28, the cap count on the admin page leaves out failed mails: `kohbor-site-prototype-a7mlqwzi9`, from `3e216186` (PR 454); it replaced `kohbor-site-prototype-35yoprltr` (production since 2026-12-25 08:38). Rollback: `vercel promote` the earlier address. All 30 published files in git match that commit. The signed-in admin page was not checked.

## Owner decisions this needs

- Accept or change the design, and every line of Thai and English copy.
- Dropping the 3D stage and the game art from the landing page; and whether to delete those files from the repository.
- The film: its place under the hero, the heading and the three status lines under it; and whether to keep the 2026-11-21
  render (earlier headline) or render a new one.
- Whether the site stays `noindex` on the prototype address, or moves to a public domain (none is implied here).
- Whether to say anything about price. The page says nothing, because no decision is recorded.
- Trademark and privacy wording (rights and legal questions stay with the owner).
- Any later production deploy (each one is the owner's call).

## History

- 2026-11-21: first design prototype (a scroll film on a 3D stage), moved into `apps/website/` and deployed to the prototype
  address on the owner's instruction; the owner kept the address public and rejected borrowing the app shell.
- 2026-11-23: headline "ไม่ได้จับเมาส์ แต่ขอลุ้นด้วย" from the owner's mood board.
- Late November: sign-up queue, admin page, emailed invitation links and the download page (`docs/design/ALPHA-LAUNCH.md`).
- 2026-12-04: the chair illustration and the icon approved by the owner and put on the page.
- 2026-12-16: this redesign.
- 2026-12-17: the 20-second film kept and given its own section; pull request opened.
- 2026-12-20: deployed to production and merged, on the owner's word.
