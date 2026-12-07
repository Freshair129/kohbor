# demo/voice: ชุด DEMO เสียง (DEMO ONLY)

**DEMO ONLY, not for distribution, licence/provenance unconfirmed.** Local kit for the owner's own machine and pitch rehearsal (PM decision under delegation 2026-12-06; the Thai voice licence is not owner-confirmed). No weights, venv or audio are committed: they live under `F:\kohbor-demo` (override `KOHBOR_DEMO_ROOT`), outside git. `demo/voice/local/` and `demo/voice/models/` are git-ignored as a second guard.

## What is here
| File | Purpose |
| --- | --- |
| `check-env.ps1` | Honest PASS/FAIL/WARN list: Python 3.12, venv packages, models (`-Deep` hashes), GPU and VRAM headroom, Ollama up/model present/resident, ports, tools. Changes nothing. |
| `setup-demo.ps1` | Creates the venv, installs `requirements-demo.txt` (pins; `requirements-lock.txt` is the measured freeze), reuses models already on the machine (copy after sha256) or downloads missing ones from public hubs (GitHub release, Hugging Face; no account). Idempotent. Default STT model: OpenThai2.1 ASR Edge with its LICENSE and NOTICE; `-WithWhisper` also fetches the faster-whisper fallback. |
| `run-demo.ps1` | Fresh DEMO data dir, generated `voice-sidecars.json`, config check, Ollama warm-up, prints the steps, starts `tauri dev`. `-NoLaunch` prepares only. `-SttEngine whisper` selects the faster-whisper fallback (default `edge`). |
| `start-replay.ps1` | DEMO game state: replays a recorded GSI session into the DEMO instance (see below). |
| `smoke_sidecars.py` | No-microphone smoke of the two REAL sidecars (OpenThai Edge STT + Kokoro Thai TTS) from the demo venv and models, no Ollama: TTS speaks a Thai sentence (SYNTHETIC), the app's silent STT warm-up request is sent until `ready`, STT transcribes the synthetic audio, TTS returns answer audio. Prints cold and warm latencies; exit 0 only when STT text and TTS audio are non-empty. Plays nothing, opens no device. |
| `warm-ollama.ps1` | Loads the configured model (cold load measured 60-90 s, far above the app's 10 s first-byte timeout). Touches no other model. |
| `smoke_e2e.py` | No-microphone end-to-end check on SYNTHETIC audio (TTS speaks a Thai question, STT transcribes, Ollama answers, TTS speaks the answer). Prints latencies and the STT CER against the known text, asserts non-empty transcript, answer and audio bytes. `--question-wav-dir` feeds pre-rendered synthetic 16 kHz WAVs (read with the stdlib `wave` module, no `av`). Plays nothing. |
| `validate_config.py`, `test_demo_kit.py` | Python mirror of the rules in `apps/desktop/src-tauri/src/voice/config.rs`, with unit tests. |
| `voice-sidecars.template.json` | Shape of the generated config with the default STT (OpenThai Edge); placeholders, the real one is generated with absolute paths. `voice-sidecars.faster-whisper.template.json` is the same with the faster-whisper fallback. |
| `install-rwang-pack.ps1`, `rwang_pack.py`, `rwang-pack-mapping.json`, `test_rwang_pack.py` | Optional rwang announcer pack (synthetic voice rwang, INTERNAL DEMO ONLY, not for distribution, licence/provenance unresolved). The zip is built outside git into `F:\kohbor-demo\packs\kohbor-rwang-demo-r1.zip` and is never added to `resources/builtin-packs`. The script checks the pinned sha256, the mapping against `contracts/event-catalog.json` (no critical events) and the zip contents, refuses any target that is not a run dir under `<demo root>\run`, then copies the zip to `<demo data dir>\import\` (idempotent). It does not write the media store (the app owns it): import and activate on the Packs page. Mapping: 5 non-critical events; the critical ones are blocked (DEMO-SCRIPT step 11). Tests use synthetic tiny WAVs only. |
| `DEMO-SCRIPT.md` | 10-step (+ optional step 11, rwang) Thai rehearsal script and what to say if something fails. |

The default STT sidecar is `tools/voice/openthai_edge_sidecar.py` (protocol `KSTT1`, OpenThai2.1 ASR Edge on ONNX Runtime, CPU, not streaming; OpenThai Community License 1.0, owner accepted 2026-12-06, notice in `docs/governance/THIRD-PARTY-DATA.md`; the model stays out of git and is fetched by `setup-demo.ps1`, so keep the model's LICENSE and NOTICE next to it). The fallback and the TTS sidecar are the existing reference scripts `tools/voice/faster_whisper_sidecar.py` (protocol `KSTT1`) and `tools/voice/kokoro_tts_sidecar.py` (protocol `KTTS1`); the kit does not copy or fork them. Only the Thai Kokoro voice is configured (English answers are spoken by the Thai voice badly or not at all: UNVERIFIED). Excluded on purpose: Piper Thai (CC BY-NC-SA), espeak-ng, phonemizer, kokoro-onnx (GPL path).

## Commands
```powershell
powershell -ExecutionPolicy Bypass -File demo\voice\setup-demo.ps1
powershell -ExecutionPolicy Bypass -File demo\voice\check-env.ps1 -Deep
powershell -ExecutionPolicy Bypass -File demo\voice\run-demo.ps1
powershell -ExecutionPolicy Bypass -File demo\voice\start-replay.ps1      # second terminal, after the app is up
powershell -ExecutionPolicy Bypass -File demo\voice\install-rwang-pack.ps1  # optional: stage the rwang pack into the current DEMO data dir
python -I -B -m unittest discover -s demo/voice -p "test_rwang_pack.py" -v
F:\kohbor-demo\venv\Scripts\python.exe -I -B demo\voice\smoke_e2e.py --config F:\kohbor-demo\voice-sidecars.json
python -I -B -m unittest discover -s demo/voice -p "test_demo_kit.py" -v
```

## DEMO game state (live-context source)
The voice answer reads the app's own-snapshot through `voice::live_context::intake_reader` (the GSI read model). A DEMO instance (`KOHBOR_DEMO=1`, new `KOHBOR_DATA_DIR`, `KOHBOR_TEST_TOKEN`; debug builds only) already accepts a replayed recorded session through its real GSI listener (`tools/gsi_replay.py`, docs/operations/GSI-REPLAY.md), and the read model then feeds the answer path unchanged. In a DEMO run the app writes its GSI configuration to a throwaway folder, `<KOHBOR_DATA_DIR>\demo-dota-cfg\game\dota\cfg\gamestate_integration`, never to the real Dota install (which is not read or written; this also avoids `GSI_CONFIG_CONFLICT` against a Kohbor file the fresh data dir never recorded), and starts its listener at app start without a click on setup. The redirect needs a debug/demo build and `KOHBOR_DEMO=1`; every other run uses the real install exactly as before. No second, synthetic game-state source was added: that would be a parallel path to the real one. Limits: the replayed data is the owner's own recorded real session (not synthetic, not live); a snapshot older than 5 s counts as no live state, so the replay must keep running (`--loop`); the existing `DemoPanel` only triggers announcer events and has nothing to do with game state. The UI marks a DEMO build; whether the voice chip itself says DEMO is not verified. The speech model warms right after the microphone switch is turned on (and at app start when it is already on): the app starts the STT sidecar and sends it silent requests only, no microphone is opened, and Settings shows "กำลังโหลดโมเดล..." then "พร้อม" (about 10-20 s); turning the switch off stops it. The live-match path is the same without the replay: start the app normally, GSI cfg installed, play.

## Measured (see F:\kohbor-coord\reports\voice-demo-smoke-20261206.txt)
Synthetic loop only, not real-speech evidence. Nothing here was run against a real microphone, a person, or the running app UI.
