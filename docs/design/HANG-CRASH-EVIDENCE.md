---
title: "Local hang and crash evidence"
doc_id: "HANG-CRASH-EVIDENCE"
status: draft
version: "0.2.0"
updated: "2026-12-26"
owner_role: "Engineering lead (host-core)"
approval_status: "not_approved"
authority: "Design of the local records left by a frozen or crashed desktop app. The owner approved the approach in chat on 2026-12-24 (no minidump); this document has not been separately reviewed. It adds no upload and no requirement."
---

# Local hang and crash evidence

## Intent

A tester reported that the app freezes when opened and nothing said where. A frozen or crashed run must leave a record that names the startup step and the code address, on the player's computer only.

## Approaches

| Approach | Gains | Costs | Decision |
| --- | --- | --- | --- |
| Stage breadcrumbs, watchdog and code addresses as `module+offset` | Names the step and the function; no memory contents | No variable values; needs the build's PDB to name functions | Chosen |
| The same plus a local minidump | Every thread's stack and more context | A dump holds process memory, including session data, and can leak when a tester sends it | Rejected by the owner, 2026-12-24 |

## What is recorded

All lines go to the rotating log in `<data dir>/logs` (see `apps/desktop/src-tauri/src/logging.rs`). Code is `apps/desktop/src-tauri/src/diag/`.

| Event | When | Fields |
| --- | --- | --- |
| `startup_stage` | a startup step finished, flushed at once | `stage`: process, instance_acquired, setup_begin, window_and_tray, local_services, host, voice, capture_host, data_services, account, setup_complete, first_screen, exiting |
| `main_thread_unresponsive` | the event loop (before it exists: the current stage) has not answered for 5 s, and again at 30 s | `stage`, `blocked_ms` |
| `main_thread_stack` | right after the line above | `stage`, `at` and `at_more`: up to 24 addresses, innermost first |
| `main_thread_recovered` | it answers again | `stage`, `blocked_ms` |
| `first_screen_missing` | 15 s after start the control window has not drawn | `stage` |
| `previous_run_unclean` | at start, the last run did not exit on purpose | `version`, `stage` |
| `previous_run_crashed` | at start, one line per record of the crash handler | the record: `crash code=... stage=... at=...` or `alloc_failed size=... stage=...` |

Two small files in the same folder carry this across runs: `run-state.txt` and `crash-last.txt`. Neither is a log file, so log rotation leaves them alone.

## Start-up log lines

For the first 60 s of a run the log writer flushes after every line (`STARTUP_FLUSH_WINDOW` in `logging.rs`). Afterwards information lines are buffered again and reach the file within about a second, warnings and errors at once. Added 2026-12-26: a tester's frozen start stopped the writer thread as well as the main thread, so a log of 33 lines lost its tail in the buffer (issue 426). The watchdog is a thread of the same process and is silent in that case; lines already on disk and `run-state.txt` remain.

The hidden windows each leave lines as they are built. Lab builds log native window styles for the overlay, HUD and timers windows; every build logs `draft` / `window_build_started` and `window_built`. The lines are queued to the writer thread, so the last few microseconds before a stall can still be lost.

Not done: there is no stage between `account` and `setup_complete`, so `run-state.txt` does not say which window was being built.

## Reading an address

`at` holds `module+0xoffset`. Function names come from the PDB of exactly that build (`target/release/kohbor_desktop.pdb`). **Keep the PDB of every build that reaches a tester, and do not ship it.** Without it the offsets cannot be resolved later, even from the same source. `dbghelp` (`SymFromAddr`) resolves them. A release PDB holds no line information and, as far as checked, only linker-level names, so an address far from the start of a function can be attributed to the wrong one; `debug = "line-tables-only"` in the release profile would fix that and is not done here.

## Limits

- A run ended by Windows shutdown, sign-out, Task Manager or a power cut also reads as unclean. It means "did not exit on purpose", not "crashed".
- A Rust abort and other fail-fast exits bypass exception filters: only `previous_run_unclean` remains. Windows Event Viewer (Application, events 1000 and 1002) may add detail.
- `first_screen` can be logged before `setup_complete`: the webview loads while startup is still running. `stage` is the last step that finished, not a fixed order.
- The watchdog covers the host's main thread. A renderer that freezes after its first screen is not detected.
- The stack is read by suspending the main thread for a few microseconds. If that itself stalls, the `main_thread_unresponsive` line is already on disk.
- Addresses and the crash handler exist on Windows x86-64 only.

## Checked

2026-12-24, debug build on Windows 11 with a separate data folder: a 12 s hang at `window_and_tray` was logged at 5,001 ms with its stack and as recovered at 12,011 ms; a simulated access violation left its record and the next start reported it; `dbghelp` named `simulate_fault` and `std::sys::thread::windows::sleep` from the logged offsets. Stack overflow and failed allocation are checked by child-process unit tests only. No release build was made.

2026-12-26, start-up flush: unit test only (a line reaches the file without the periodic flush; it failed before the change), with the desktop library tests (2554 passed, 23 ignored) and `gate.py --rust-only`. Not tried against a real stall or in a packaged build.

## Privacy

Local only; nothing is sent anywhere. Recorded: stage names, app version, exception code, allocation size and code addresses (module file names without folders). No memory contents, no minidump. This is not the consented `P-HEALTH` measurement and does not feed it.

## Simulating a fault

Debug builds only (`debug_assertions`; not in any release build, Lab builds included): `KOHBOR_SIMULATE=hang@window_and_tray` blocks the main thread for 12 s during startup; `KOHBOR_SIMULATE=crash@window_and_tray` raises an access violation there.
