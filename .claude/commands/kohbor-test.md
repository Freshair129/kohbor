---
description: Rebuild the Lab match database and report which signals were seen for requirement ids
argument-hint: <requirement ids, for example ALERT-008 UI-012>
---

The owner runs this after playing with the Lab match recorder on. Running it lets you read the report text: game data and requirement ids, no identifiers.

Requirement ids: $ARGUMENTS

If there is no id, ask which ids to check. Pass only requirement ids to the command.

1. From the repository root run `python -I -B tools/lab_timeline.py build`, then `python -I -B tools/lab_timeline.py report $ARGUMENTS`. If `build` finds no data directory or 0 recordings although the owner recorded, your shell may see a private copy of AppData: run both commands in the terminal panel instead.
2. Tell the owner, per id and recording, the outcome and what is still theirs to check with their own eyes or ears. The outcomes:
   - `signal_seen`: a related signal is in the recording. It does not show the behaviour was right.
   - `signal_not_seen`: the triggering condition happened, the source was there, and the signal was not.
   - `needs_owner`: the recording cannot decide it (no signal mapped, the condition cannot be read, or the log or UI evidence does not cover it).
   - `not_run`: the condition that would trigger the signal never happened, or there is no recording.
3. Report rejected input lines and recordings the app log does not cover, when the report shows any.

Rules:
- Never claim PASS, FAIL or acceptance from this report.
- Do not open images, the raw recordings, the app log, replay bundles or the database. Do not use `--show-match-id`.
- Replay times are on the replay's own clock; that it equals the live game clock is unverified. Say so whenever you use replay rows.
