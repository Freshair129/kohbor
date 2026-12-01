> **Promoted record (2026-12-01).** Copy of `coord:design/voice-assistant-20261120/OWNER-DECISIONS.md` (sha256 of the original `3742dadc3ca9c82df7784108933f7e052657c9764b67ea3d19aa01643b797770`), kept in the repository because a requirement, decision record or specification depends on its owner words. The copy is not edited; the coordination file is not the authority for the text, and the repository decision record governs where they differ. Absolute `F:\` paths inside the text are historical.

# Owner decisions — voice assistant (Tier 2)

Date: 2026-11-20. Owner words (chat): "รับคำแนะนำทั้ง 4 ข้อ เริ่มวัดหลัง MVP".

1. **Brain for v1:** intent grammar + templated answers from admitted local state. No LLM in v1.
2. **RAM budget:** no change now. Keep the 900 MB whole-app ceiling until the measurement (DESIGN.md §7, P3 and P5)
   gives numbers; any separate voice budget is a later change request backed by those numbers.
3. **Answer voice:** Windows OneCore "Microsoft Pattara" (Thai) for v1, nothing to download. Sample:
   `sample-pattara-th.wav`. Revisit if it fails the quality bar in the measurement.
4. **Timing:** the measurement spike (DEC-MODELS feasibility) starts **after the MVP core is done**. No voice work
   during the MVP.

Nothing here changes PRD/SRS; Tier 2 is already PN-006 / VOICE-001..007 (M5).

## Update 2026-11-20 (owner: "รับข้อเสนอทั้ง 2 เรื่อง")
Item 4 is clarified: voice stays inside Full MVP per the PRD. "After the MVP" means after Full MVP plan steps 1–2
(close M3, M4a demonstration); the measurement spike is step 3 of `F:\kohbor-coord\reports\2026-11-20-full-mvp-plan.th.md`.
