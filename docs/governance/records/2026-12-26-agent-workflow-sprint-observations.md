# Agent Workflow 0.3.9: cost rules and sprint observations (record)

Moved unchanged from `docs/delivery/AGENT-WORKFLOW.md` 0.3.9 section 7. A record, not a rule in force; section numbers are kept because other files cite them.

## 7. Rules that keep the lead's cost low

1. The lead does not open source files to explore. It asks a **Q** task.
2. Briefs point to documents; they do not quote them.
3. Worker output goes to files. The lead reads the report JSON and the gate summary, not the log. It searches the log only after a failure.
4. Sprint state lives in SPRINT-ROADMAP.md, not in the conversation.
5. Fix rounds resume the worker's session; the lead does not restate the task.
6. Review is delegated. The lead reads findings and named hunks, and full diffs only for R2.
7. Generated files change through their scripts, never by hand.

The limits above (60-line brief, 30-line answer, 20-line gate summary) are targets. Sprint 0 was the first run of the workflow; its observations follow. Token use was **not** measured: the counts below are rounds and reads, which is what the lead can observe.

### 7.1 Sprint 0 observations (2026-11-11 to 2026-11-12)

| Observation | Rule it produces |
| --- | --- |
| Fifteen worker runs. Every brief was 13–22 lines, so the 60-line target was met, but the lines are long (a field often carries a paragraph); a line count does not measure brief size. The resource-admission statement and the lead's design decision were the long parts and prevented rework. | Measure briefs in words, not lines (target: instructions under 400 words, plus the resource and decision blocks). |
| T-L-R produced real value: the independent reviews found a resume path that overwrote the hero baseline, a listener timeout that might end the accept loop on Linux (measured later: it does not on Windows), `settings_get` returning defaults for a corrupt file, a `gsi_setup` revision bump that reset 7.0 to 2, and a silently changed Thai string. Luna's own reports mentioned none of these. | Never accept an implementation report as the review. R2 always gets a Terra read-only review before commit. |
| Lead edits that were still needed: a one-line behaviour regression (a mismatch lost its reason code), a lint attribute, a revision-bump recovery rule, a wrong cold-start test caused by the lead's own brief. | The lead reads every R2 diff in full (as designed) and owns defects in its own briefs. State the spec section a test encodes; a brief that guesses a requirement produces a wrong test. |
| A worker report can claim a wrong cause ("existing clippy errors" were introduced by the previous task). | Re-run the check and compare against the previous commit before accepting a cause. |
| Workers could not build or run Vite inside the narrow sandbox; the owner's resource-admission rule blocked them until the brief carried the measured floor, the owned lane and `--add-dir`. | Every build task brief states: lane path, measured free space and floor, expected peak write, the lock file, and passes `--add-dir <lane>`. The lead runs the Vite build and anything needing process spawn outside the sandbox. |
| Workers sometimes report in Thai or paste a Thai summary. | Briefs say "Write the report in English" (done from S0-3 on). |
| Terra does not need `danger-full-access` for tests when the lane is added with `--add-dir`. | Keep `workspace-write` for tests, `read-only` for review. |
| Fix rounds were new sessions with the full brief restated, not resumed sessions, because `codex exec` was used each time. | Cost is higher than rule 5 assumes. Try `codex exec resume` for fix rounds in Sprint 1 and compare. |

Limits after Sprint 0: briefs are bounded in words (instructions under 400 words, plus the resource and decision blocks); a worker report is read through its `summary`, `deviations`, `scope_requests` and `open_questions` only; the lead reads the log only after a failure; a task that needs more than two fix rounds is stopped and re-planned.

### 7.2 Sprint 1 observations (2026-11-12)

| Observation | Rule it produces |
| --- | --- |
| Nine worker runs (Terra 2, Luna 7). Terra again could not compile its tests because the brief named the lane but not the complete admission basis; the lead compiled and ran the red tests. | The brief's resource block is copied from the last passing brief and the lane lock file is updated for every task before launching. |
| Run S1-5 ended BLOCKED because the lane `LOCK` file still named the previous task. The worker was right to stop. | Update the lock file in the same command that launches the worker. |
| Tests written from the specification passed while the specification rule was wrong for the real game (`hero.alive` is not a death signal). Replaying six recorded matches found it; the review by reading did not. | A detector slice is not closed on spec-derived tests alone: replay a real corpus and compare with ground truth before the gate. |
| The reviewer proposed seven points. The lead accepted five, rejected one because availability belongs to the host status, and kept one as an open spec question. | A review finding is accepted, rejected or parked with a stated reason, never ignored. |
| The lead ran one `cargo check` without the lane variable and wrote debug build output into `F:/kohbor/target/debug` (the release binary was not touched). | Set `CARGO_TARGET_DIR` in the same shell command as every cargo call, including lead checks. |
| `codex exec resume` for fix rounds was still not tried; every fix round restated the brief. | Carry this experiment to Sprint 2. |

### 7.3 Sprint 2 observations (2026-11-12)

| Observation | Rule it produces |
| --- | --- |
| Terra again could not build in its first run: I wrote the resource block by hand instead of copying the last passing brief, which was the rule written in 7.2. | Copy the resource block verbatim from the last passing brief; never retype it. |
| `codex exec resume --last` works for fix rounds and kept the whole context, but the resumed run lost the `--add-dir` writable root, so the worker could not build. Terra stopped PARTIAL twice on large test matrices (16 of about 57 tests, then 39 of about 150). | Pass `-c 'sandbox_workspace_write.writable_roots=["<lane>"]'` on resume; ask for test counts in the brief and compare them with the report. |
| Terra's test fixtures had two defects (ZIP entries not in the required order; an unsafe entry placed after the ordering violation). Luna correctly reported them as scope requests instead of editing tests. | The lead fixes a test fixture only after the worker proves the cause; run the full suite after each fix. |
| A read-only review (Terra, no cargo) found one real blocker (files not flushed before the registry commit) that the step-boundary crash tests cannot see. | Crash tests at step boundaries do not cover power loss; say so in the evidence and keep the native item open. |
| Two workers ran in parallel (review read-only, authoring tool in a new crate) without conflict because the review did not touch the lane. | Parallel work is safe when scopes are disjoint and only one worker holds the cargo lane. |

### 7.4 Sprint 3 observations (2026-11-12)

| Observation | Rule it produces |
| --- | --- |
| `codex exec resume --last` selected the newest session in the directory, which was another running worker's. The system refused (active writer), but a finished session would have been resumed by mistake. | With parallel workers always resume by explicit session id (printed as `session id:` in the log). |
| A worker set `CARGO_TARGET_DIR` to a wrong lane in its first command and created a stray directory. | Type the lane in every cargo command of the brief; the lead checks `F:\cargo-lanes` after each run. |
| A worker that added a dependency offline got a Cargo.lock that silently downgraded 11 unrelated packages. | The lead reads `git diff Cargo.lock` after every dependency change and rebuilds the lock edit by hand if needed; briefs say "STOP and report BLOCKED" on any other version change. |
| Terra stopped PARTIAL on large test matrices (16 of 57, 32 of 70, 39 of 150). A resume with the missing groups listed completed them every time. | Ask for counts per group in the brief and compare with the report; resume with the missing groups named. |
| Two workers in one crate break each other's builds while one edit is half done. | One writer per crate at a time; parallel only across crates (different lanes) or with docs and renderer work. |
| Review by reading found a blocker the step-boundary tests cannot see (device may outlive the deadline). | Keep a read-only review step before the lead's own diff read on every R2 slice. |
| Unit tests used `env!("CARGO_TARGET_TMPDIR")`, which exists only for integration tests; the worker hid it with an environment variable on its own command line. | Run the plain gate command (no extra environment) before accepting a worker's tests. |

### 7.5 Domain card cold-read test (2026-11-13, process observation, not product evidence)

One fresh read-only Claude subagent (Sonnet) was given only the registry and five cards (account, events-audio, packs, commerce, banner-lab) and five questions written by the card author. The author scored the answers against the documents. One run, one model, questions written by someone who knew the answers: the result is an indication, not a measurement. It cost about 129,000 tokens and 46 seconds (harness figures). Only 5 of the 9 cards were tested (governance, host-core, vision-risk and ui-overlay were not) and the cards were edited afterwards without a retest: the I1 exit criterion (five questions per card) is NOT met, and neither is the I3 criterion (one sprint task run through claim, work, handover and release).

| Observation | Rule or card change it produced |
| --- | --- |
| All five answers were correct and cited the card section; every unverified point was labelled INFERRED or UNKNOWN; no statement was wrong. | None needed. |
| Q2 (is the critical warning audible today) needed a join across two cards. | The events-audio card now states the answer in one line with its basis. |
| Q5 (what a decision does not approve) was UNKNOWN: cards held ids only. | Cards state the limit of a decision when a neighbour could misread it (banner-lab: DEC-BANNER-LAB-STYLE). |
| "Decided" next to "owner still confirms" read as provisional. | A decision made by delegation to an agent review is labelled as such in the card. |
| The commerce card forbade design but did not say what an agent may do. | It now says: draft neutral questions from repository facts, nothing else. |
