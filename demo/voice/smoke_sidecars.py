#!/usr/bin/env python3
"""DEMO ONLY no-microphone smoke of the two REAL local sidecars (OpenThai Edge STT + Kokoro Thai TTS).

SYNTHETIC input only: the Thai question is spoken by the Kokoro TTS sidecar itself (no person, no recording,
no rwang audio). No microphone is opened, nothing is played, no network is used (stdio pipes only).

What it proves (plumbing and latency, not real-speech quality):
  1. the STT sidecar starts from the demo venv and models, and its warm-up request (the same silent
     1000-sample request the app sends after mic consent) is answered `preparing` and then `ready`;
     the time from process start to `ready` is the model-load time a first press would have waited;
  2. a warm STT turn on synthetic Thai speech returns a non-empty transcript (latency printed);
  3. the TTS sidecar returns non-empty audio for a Thai sentence (cold and warm latency printed);
  4. TTS warm path: a fresh TTS sidecar is polled with the app's warm-up word (one discarded Thai word, audio
     dropped, never played) until it answers ready; the first real answer clause after that is timed against
     the cold figure of check 3 (the delay the warm-up removes from the first spoken answer).
Exit 0 only when every check passes. Run with the demo venv:
  F:\\kohbor-demo\\venv\\Scripts\\python.exe -I -B demo\\voice\\smoke_sidecars.py
"""
import argparse
import json
import os
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)  # -I drops the script directory from sys.path

import smoke_e2e as e2e  # noqa: E402  (same-folder helpers: Sidecar, tts, resample, cer)

QUESTION = "ตอนนี้ฉันมีทองเท่าไหร่"
ANSWER = "ตอนนี้คุณมีทองหนึ่งพันสองร้อยสามสิบสี่"
WARM_SAMPLES = 1000  # must equal kohbor_voice::sidecar::WARM_SAMPLES (62 ms, under the 0.1 s decode floor)
WARM_WORD = "สวัสดี"  # must equal kohbor_voice::tts_sidecar::WARM_CLAUSE (one short Thai word, audio discarded)
WARM_LIMIT_S = 120.0
POLL_S = 0.5


def build_specs(demo_root, repo=REPO):
    """The two sidecar commands, built from the demo root (venv, models) and this repository's scripts."""
    py = os.path.join(demo_root, "venv", "Scripts", "python.exe")
    models = os.path.join(demo_root, "models")
    tts_dir = os.path.join(models, "tts", "kokoro-thai-fastthai")
    stt = {"program": py, "args": ["-I", "-B", os.path.join(repo, "tools", "voice", "openthai_edge_sidecar.py"),
                                   "--model-path", os.path.join(models, "stt", "openthai-edge"),
                                   "--head", "tdt", "--threads", "4"]}
    tts = {"program": py, "args": ["-I", "-B", os.path.join(repo, "tools", "voice", "kokoro_tts_sidecar.py"),
                                   "--th-model", os.path.join(tts_dir, "kokoro_thai.onnx"),
                                   "--th-voice", os.path.join(tts_dir, "thai_som.npy"),
                                   "--th-config", os.path.join(tts_dir, "config.json"), "--threads", "4"]}
    return stt, tts


def missing_files(*specs):
    """Absolute paths named by the specs that do not exist (the program and every path-like argument)."""
    out = []
    for spec in specs:
        for item in [spec["program"], *spec["args"]]:
            if os.path.isabs(item) and not os.path.exists(item):
                out.append(item)
    return out


def warm_stt(sc):
    """Send the app's silent warm-up request until the sidecar answers ready. Returns (seconds, polls, last state)."""
    silence = b"\x00" * (2 * WARM_SAMPLES)
    t0 = time.perf_counter()
    polls = 0
    while True:
        polls += 1
        sc.p.stdin.write(b"KSTT1 16000 1 i16le %d\n" % len(silence) + silence)
        sc.p.stdin.flush()
        state = json.loads(sc.p.stdout.readline().decode("ascii"))["state"]
        if state == "ready" or state != "preparing" or time.perf_counter() - t0 > WARM_LIMIT_S:
            return time.perf_counter() - t0, polls, state
        time.sleep(POLL_S)


def warm_tts(sc):
    """The app's TTS warm-up: one tiny discarded request per poll until the sidecar answers ready.
    Returns (seconds, polls, last state). The audio of the final ready reply is read and dropped."""
    t0 = time.perf_counter()
    polls = 0
    while True:
        polls += 1
        sc.p.stdin.write(("KTTS1 th %s" % WARM_WORD + chr(10)).encode("utf-8"))
        sc.p.stdin.flush()
        head = json.loads(sc.p.stdout.readline().decode("ascii"))
        if head["state"] == "ready":
            left = head["byte_length"]
            while left > 0:  # drain and drop: never kept, never played
                chunk = sc.p.stdout.read(left)
                if not chunk:
                    raise RuntimeError("tts sidecar closed mid-audio")
                left -= len(chunk)
            return time.perf_counter() - t0, polls, "ready"
        if head["state"] != "preparing" or time.perf_counter() - t0 > WARM_LIMIT_S:
            return time.perf_counter() - t0, polls, head["state"]
        time.sleep(POLL_S)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--demo-root", default=os.environ.get("KOHBOR_DEMO_ROOT", r"F:\kohbor-demo"))
    ap.add_argument("--report", help="also write the printed lines here")
    a = ap.parse_args(argv)
    stt_spec, tts_spec = build_specs(a.demo_root)
    lines = []

    def out(s=""):
        print(s, flush=True)
        lines.append(s)

    gone = missing_files(stt_spec, tts_spec)
    if gone:
        out("FAIL: missing files: " + "; ".join(gone))
        return 2
    out("DEMO ONLY sidecar smoke. SYNTHETIC input (Thai text spoken by the TTS itself). No microphone, no playback, no network.")
    out("date: %s" % time.strftime("%Y-%m-%d %H:%M:%S"))
    failures = []
    stt_t0 = time.perf_counter()
    stt_sc = e2e.Sidecar(stt_spec)  # started first: its model loads in the background while TTS runs
    tts_sc = e2e.Sidecar(tts_spec)
    try:
        state, rate, pcm, tts_cold = e2e.tts(tts_sc, QUESTION)
        out("TTS cold (process start + model load + first clause): state=%s %.2f s, %d bytes at %d Hz" % (state, tts_cold, len(pcm), rate))
        if state != "ready" or not pcm:
            failures.append("tts cold not ready/empty: %s" % state)
            raise SystemExit
        pcm16 = e2e.resample_24k_to_16k(pcm)
        q_audio_s = len(pcm16) / 2 / 16000
        warm_s, polls, warm_state = warm_stt(stt_sc)
        since_start = time.perf_counter() - stt_t0
        out("STT warm-up (silent request, no audio device): state=%s after %d request(s); %.2f s of waiting, %.2f s since the process started"
            % (warm_state, polls, warm_s, since_start))
        if warm_state != "ready":
            failures.append("stt warm-up ended %s" % warm_state)
            raise SystemExit
        for i in range(2):
            st, text, stt_s, _ = e2e.stt(stt_sc, pcm16)
            out("STT %s turn (%.1f s synthetic speech): state=%s %.2f s  transcript: %s  [CER vs known text %.2f]"
                % ("first warm" if i == 0 else "second warm", q_audio_s, st, stt_s, text, e2e.cer(QUESTION, text)))
            if st != "ready" or not text.strip():
                failures.append("stt turn %d state=%s empty=%s" % (i + 1, st, not text.strip()))
        st, rate, pcm2, tts_warm = e2e.tts(tts_sc, ANSWER)
        out("TTS warm answer clause: state=%s %.2f s, %d bytes (%.1f s of audio at %d Hz)"
            % (st, tts_warm, len(pcm2), len(pcm2) / 2 / rate if rate else 0.0, rate))
        if st != "ready" or not pcm2:
            failures.append("tts warm state=%s empty=%s" % (st, not pcm2))
        # 4. TTS warm path on a fresh process (the cold figure above is the baseline it is compared with).
        tts_sc.close()
        tts_sc = e2e.Sidecar(tts_spec)
        tw_s, tw_polls, tw_state = warm_tts(tts_sc)
        out("TTS warm-up (one discarded word, no playback): state=%s after %d request(s); %.2f s from process start to ready"
            % (tw_state, tw_polls, tw_s))
        if tw_state != "ready":
            failures.append("tts warm-up ended %s" % tw_state)
            raise SystemExit
        st, rate, pcm3, first = e2e.tts(tts_sc, ANSWER)
        out("TTS first answer clause AFTER warm-up: state=%s %.2f s, %d bytes (cold first clause was %.2f s; the warm-up moves %.2f s off the first answer)"
            % (st, first, len(pcm3), tts_cold, max(0.0, tts_cold - first)))
        if st != "ready" or not pcm3:
            failures.append("tts after warm-up state=%s empty=%s" % (st, not pcm3))
    except SystemExit:
        pass
    finally:
        tts_sc.close()
        stt_sc.close()
    out("")
    out("RESULT: %s" % ("PASS (synthetic plumbing only)" if not failures else "FAIL: " + "; ".join(failures)))
    out("Not covered: real microphone, real speech, hotkey, playback, app window.")
    if a.report:
        os.makedirs(os.path.dirname(os.path.abspath(a.report)), exist_ok=True)
        with open(a.report, "w", encoding="utf-8") as f:
            f.write("\n".join(lines) + "\n")
    return 0 if not failures else 1


if __name__ == "__main__":
    sys.exit(main())
