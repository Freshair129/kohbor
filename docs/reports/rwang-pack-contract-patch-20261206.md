# Proposed patch to contracts/critical-media-authorized.json for rwang clips (NOT applied)

Reason: `health_danger`, `risk_alert` and `risk_revision` have `critical_media_required: true` in `contracts/event-catalog.json`. Per DEC-CRITICAL-MEDIA the file's own rule says a critical event is ready only if the SHA-256 of every audio file its active binding can play is listed for that event; otherwise the binding is not ready (MEDIA_UNAUTHORIZED) and the safety readiness stays unavailable (MEDIA-PACK-SPEC MP-08). So these three events are BLOCKED for the rwang pack and were left out of `kohbor-rwang-demo-r1.zip`. I did not edit contracts; the demo uses only the 5 non-critical events.

This is an owner decision, not a formality: authorizing rwang audio for a safety cue touches (a) the unresolved licence (F5-TTS-THAI weights CC BY-NC-4.0, reference-audio origin unresolved) and (b) the AGENTS.md rule excluding real-person voices until the owner amends it (the corpus README repeats that rule; whether the F5 reference audio is a real person's voice is the unresolved origin question). Nobody has listened to the clips. Recommended: do NOT commit it. If the owner wants a one-off local rehearsal, apply the entries below only in an uncommitted working copy of the demo checkout and revert afterwards.

Hashes are of the packaged audio (corpus WAV converted by `kohbor-pack-build` to mono 48 kHz PCM16, no other change), from a probe pack `F:\kohbor-demo\rwang-build-critical\out\kohbor-rwang-crit-probe-r1.zip` (probe, never to be installed). If the owner wants them playable, a pack including these three events must be rebuilt from the same clips; the hashes stay the same because the conversion is deterministic.

Patch (add to the `authorized` array; every field below is text for the owner to confirm, `authorized_by` and `authorized_on` must be filled by the owner, not by an agent):

```json
{
  "event_id": "health_danger",
  "audio_sha256": "9a64c86dc1783c9924a550cabb2697d71334502d7b3cdc19c92ff03f045d5486",
  "clip_id": "rwang-c001",
  "authorized_on": "<owner date>",
  "authorized_by": "<owner>",
  "decision": "DEC-CRITICAL-MEDIA",
  "note": "synthetic voice rwang, INTERNAL DEMO ONLY, not for distribution, licence/provenance unresolved. Thai text: อันตราย ถอยก่อน (corpus c001, 1153 ms). Not listened to by a person."
},
{
  "event_id": "risk_alert",
  "audio_sha256": "8549da1807ef3d292887cc992f343e16f706d7ab6dab88d9fe4946395fac3060",
  "clip_id": "rwang-c321",
  "authorized_on": "<owner date>",
  "authorized_by": "<owner>",
  "decision": "DEC-CRITICAL-MEDIA",
  "note": "synthetic voice rwang, INTERNAL DEMO ONLY ... Thai text: ระวังฝั่งตรงข้ามซุ่มอยู่ (corpus c321, 1730 ms). Existing pending entry for risk_alert (lab-fable-risk_alert) stays separate."
},
{
  "event_id": "risk_revision",
  "audio_sha256": "e0ca5049e99f9ce87afa23caa63142b280e3a9c7bc804ca4250e2ee956e56f38",
  "clip_id": "rwang-c032",
  "authorized_on": "<owner date>",
  "authorized_by": "<owner>",
  "decision": "DEC-CRITICAL-MEDIA",
  "note": "synthetic voice rwang, INTERNAL DEMO ONLY ... Thai text: ไม่ใช่แล้ว (corpus c032, 672 ms). The existing 'pending' text says the 'out.' voice clip is not a stand-in for an all-clear effect; the owner should decide whether a spoken 'not so any more' is acceptable."
}
```

Open questions for the owner: (1) is a spoken synthetic voice acceptable for critical cues at all (the existing entry is a 1500 ms non-voice effect); (2) is the wording right: c001 and c321 carry a direction/threat claim that DEC-RISK-DETAIL may restrict; (3) does the schema allow several authorized hashes per event (the rule text reads "every audio file ... has a SHA-256 listed here for that event", so one row per hash is assumed; confirm with the contract validator before applying).
