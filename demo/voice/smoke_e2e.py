#!/usr/bin/env python3
"""DEMO ONLY end-to-end smoke test of the voice chain, with NO microphone and NO speaker.

Everything here is SYNTHETIC: the "speech" is Thai text spoken by the Kokoro-Thai TTS sidecar itself
(a same-engine loop, clean audio, no person, no noise), the game context is an invented DEMO context.
It is a plumbing and latency measurement, not evidence of real-speech quality (not an acceptance result).

Chain, using the exact commands of a generated voice-sidecars.json (the same protocol the app uses):
  question text --TTS sidecar (KTTS1)--> 24 kHz PCM --resample 16 kHz--> STT sidecar (KSTT1) --> transcript
  transcript + closed DEMO context --Ollama 127.0.0.1 /api/chat (think:false)--> answer
  answer --TTS sidecar--> PCM bytes
Asserts: non-empty transcript, non-empty answer, non-empty audio bytes. Prints latencies, writes a report.
Nothing is played, nothing is recorded from a device, no network except 127.0.0.1.
Run with the demo venv:  <venv>\\Scripts\\python.exe -I -B demo\\voice\\smoke_e2e.py --config <voice-sidecars.json>
"""
import argparse
import http.client
import json
import os
import statistics
import subprocess
import sys
import time
import wave

SYSTEM_PROMPT = ("Answer only from the CONTEXT JSON. A field that is absent is unknown: say you do not know. "
                 "Never guess or invent a value. At most 40 words. Reply in the language of the question.")
# INVENTED context, labelled DEMO. Same closed shape as the app's projection (own.*, game_time_s).
DEMO_CONTEXT = {"own": {"hero": "demo_hero", "level": 11, "gold": 1234, "hp_percent": 50, "mana_percent": 60,
                        "items": ["item_demo_boots", "item_demo_wand"]}, "game_time_s": 754}
# (question spoken by TTS, expected digits in a correct answer, informational only)
QUESTIONS = [
    ("ตอนนี้ฉันมีทองเท่าไหร่", "1234"),
    ("เลือดฉันเหลือกี่เปอร์เซ็นต์", "50"),
    ("ตอนนี้ฉันเลเวลเท่าไหร่", "11"),
]
POLL_S = 0.5
PREPARE_LIMIT_S = 90.0


class Sidecar:
    def __init__(self, spec):
        self.p = subprocess.Popen([spec["program"], *spec["args"]], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)

    def close(self):
        try:
            self.p.stdin.close()
        except Exception:
            pass
        try:
            self.p.wait(timeout=5)
        except Exception:
            self.p.kill()


def tts(sc, text):
    """One KTTS1 exchange; returns (state, rate, pcm). Retries while the sidecar says preparing."""
    t0 = time.perf_counter()
    while True:
        sc.p.stdin.write(("KTTS1 th %s\n" % text).encode("utf-8"))
        sc.p.stdin.flush()
        head = json.loads(sc.p.stdout.readline().decode("ascii"))
        if head["state"] == "ready":
            n = head["byte_length"]
            pcm = b""
            while len(pcm) < n:
                chunk = sc.p.stdout.read(n - len(pcm))
                if not chunk:
                    raise RuntimeError("tts sidecar closed mid-audio")
                pcm += chunk
            return "ready", head["sample_rate"], pcm, time.perf_counter() - t0
        if head["state"] != "preparing" or time.perf_counter() - t0 > PREPARE_LIMIT_S:
            return head["state"], 0, b"", time.perf_counter() - t0
        time.sleep(POLL_S)


def stt(sc, pcm16k):
    """One KSTT1 exchange; returns (state, text, seconds of the successful call). Retries on preparing."""
    t_all = time.perf_counter()
    prepare_s = 0.0
    while True:
        t0 = time.perf_counter()
        sc.p.stdin.write(b"KSTT1 16000 1 i16le %d\n" % len(pcm16k) + pcm16k)
        sc.p.stdin.flush()
        rep = json.loads(sc.p.stdout.readline().decode("ascii"))
        if rep["state"] == "ready":
            return "ready", rep.get("text", ""), time.perf_counter() - t0, prepare_s
        if rep["state"] != "preparing" or time.perf_counter() - t_all > PREPARE_LIMIT_S:
            return rep["state"], "", time.perf_counter() - t0, prepare_s
        time.sleep(POLL_S)
        prepare_s = time.perf_counter() - t_all


def resample_24k_to_16k(pcm24):
    import numpy as np
    from scipy.signal import resample_poly

    x = np.frombuffer(pcm24, dtype="<i2").astype(np.float32) / 32768.0
    y = resample_poly(x, 2, 3)
    return (np.clip(y, -1.0, 1.0) * 32767.0).astype("<i2").tobytes()


def warm_ollama(addr, model, limit_s=240):
    """Load the configured model (same options as the app: think:false, num_ctx 8192) and time it. It only loads
    the model named in the config; it never unloads or loads any other model."""
    host, port = addr.rsplit(":", 1)
    assert host == "127.0.0.1", "loopback only"
    body = {"model": model, "stream": False, "think": False, "keep_alive": "30m",
            "options": {"num_ctx": 8192, "num_predict": 1}, "messages": [{"role": "user", "content": "ok"}]}
    conn = http.client.HTTPConnection(host, int(port), timeout=limit_s)
    t0 = time.perf_counter()
    conn.request("POST", "/api/chat", body=json.dumps(body).encode("utf-8"), headers={"Content-Type": "application/json"})
    conn.getresponse().read()
    conn.close()
    return time.perf_counter() - t0


def ask_ollama(addr, model, question):
    host, port = addr.rsplit(":", 1)
    assert host == "127.0.0.1", "loopback only"
    body = {"model": model, "stream": True, "think": False,
            "options": {"num_ctx": 8192, "temperature": 0.2, "num_predict": 100},
            "messages": [{"role": "system", "content": SYSTEM_PROMPT},
                         {"role": "user", "content": "CONTEXT:\n%s\n\nQUESTION:\n%s" % (json.dumps(DEMO_CONTEXT), question)}]}
    conn = http.client.HTTPConnection(host, int(port), timeout=60)
    t0 = time.perf_counter()
    conn.request("POST", "/api/chat", body=json.dumps(body).encode("utf-8"), headers={"Content-Type": "application/json"})
    resp = conn.getresponse()
    first, text = None, ""
    for line in resp:
        if not line.strip():
            continue
        obj = json.loads(line)
        piece = obj.get("message", {}).get("content", "")
        if piece and first is None:
            first = time.perf_counter() - t0
        text += piece
        if obj.get("done"):
            break
    conn.close()
    return text.strip(), first, time.perf_counter() - t0


def read_wav_pcm16k(path):
    """Raw PCM of a 16 kHz mono 16-bit WAV, read with the stdlib `wave` module. No `av`, no ffmpeg, no resampling:
    anything else is refused (the app's capture also hands the sidecar exactly this format)."""
    with wave.open(path, "rb") as w:
        if (w.getframerate(), w.getnchannels(), w.getsampwidth()) != (16000, 1, 2):
            raise ValueError("%s is not 16 kHz mono 16-bit PCM" % os.path.basename(path))
        return w.readframes(w.getnframes())


def _norm(s):
    return "".join(c for c in s if c.isalnum())


def cer(ref, hyp):
    """Character error rate after dropping spaces and punctuation: edit distance / reference length."""
    a, b = _norm(ref), _norm(hyp)
    prev = list(range(len(b) + 1))
    for i, ca in enumerate(a, 1):
        cur = [i]
        for j, cb in enumerate(b, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (ca != cb)))
        prev = cur
    return prev[-1] / max(len(a), 1)


def vram_used_mib():
    try:
        out = subprocess.run(["nvidia-smi", "--query-gpu=memory.used", "--format=csv,noheader,nounits"],
                             capture_output=True, text=True, timeout=10).stdout.split()[0]
        return int(out)
    except Exception:
        return None


def write_wav(path, rate, pcm):
    with wave.open(path, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(pcm)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--config", required=True, help="a generated voice-sidecars.json")
    ap.add_argument("--report", help="write the report text here as well")
    ap.add_argument("--wav-dir", help="save the synthetic question WAVs here (ignored folder)")
    ap.add_argument("--question-wav-dir", help="use synthetic-q1.wav .. q3.wav from this folder (16 kHz mono 16-bit, read with the "
                    "stdlib wave module) instead of speaking the questions with the TTS; the known text is still QUESTIONS")
    ap.add_argument("--stt-device", choices=["cuda", "cpu"], help="override the device in the config's STT args")
    a = ap.parse_args()
    cfg = json.load(open(a.config, encoding="utf-8"))
    stt_spec = cfg["stt"]
    if a.stt_device and "faster_whisper_sidecar.py" in " ".join(stt_spec["args"]):
        args = list(stt_spec["args"])
        if "--device" in args:
            args[args.index("--device") + 1] = a.stt_device
        if "--compute-type" in args:
            args[args.index("--compute-type") + 1] = "int8_float16" if a.stt_device == "cuda" else "int8"
        stt_spec = {"program": stt_spec["program"], "args": args}
    lines = []

    def out(s=""):
        print(s, flush=True)
        lines.append(s)

    out("DEMO ONLY smoke test. ALL INPUT IS SYNTHETIC: Thai text spoken by the Kokoro-Thai TTS itself (no person, no mic,")
    out("no speaker). Same-engine loop on clean audio: NOT evidence of real-speech quality. Context is an invented DEMO context.")
    out("date: %s   ollama model: %s   stt args: %s" % (time.strftime("%Y-%m-%d %H:%M:%S"), cfg["ollama_model"],
                                                         " ".join(stt_spec["args"][-6:])))
    if a.question_wav_dir:
        out("question audio: pre-recorded SYNTHETIC WAVs from %s (earlier TTS output, read with the stdlib wave module; no person)" % a.question_wav_dir)
    v0 = vram_used_mib()
    out("VRAM used before: %s MiB" % v0)
    failures = []
    rows = []
    tts_sc = Sidecar(cfg["tts"])
    stt_sc = Sidecar(stt_spec)
    try:
        t_prep = time.perf_counter()
        state, rate, pcm, secs = tts(tts_sc, QUESTIONS[0][0])
        out("TTS cold (incl. model load, warm-up wait): state=%s %.2f s" % (state, secs))
        if state != "ready":
            failures.append("tts not ready: %s" % state)
            raise SystemExit
        cache = {QUESTIONS[0][0]: (rate, pcm)}
        for q, expect in QUESTIONS:
            if q not in cache:
                st, rate, pcm, secs_q = tts(tts_sc, q)
                if st != "ready":
                    failures.append("tts question state %s" % st)
                    raise SystemExit
                cache[q] = (rate, pcm)
        try:
            out("Ollama warm-up (loads %s if it is not resident; the app's first_byte timeout would NOT survive this): %.2f s"
                % (cfg["ollama_model"], warm_ollama(cfg["ollama_addr"], cfg["ollama_model"])))
        except Exception as e:
            failures.append("ollama warm-up failed: %s" % type(e).__name__)
        wav_dir = a.wav_dir
        if wav_dir:
            os.makedirs(wav_dir, exist_ok=True)
        # warm both models once so the table shows steady latency; the cold figures are printed above/below
        for i, (q, expect) in enumerate(QUESTIONS, 1):
            if a.question_wav_dir:
                pcm16 = read_wav_pcm16k(os.path.join(a.question_wav_dir, "synthetic-q%d.wav" % i))
            else:
                rate, pcm24 = cache[q]
                assert rate == 24000, "unexpected TTS rate %d" % rate
                pcm16 = resample_24k_to_16k(pcm24)
            if wav_dir and not a.question_wav_dir:
                write_wav(os.path.join(wav_dir, "synthetic-q%d.wav" % i), 16000, pcm16)
            q_audio_s = len(pcm16) / 2 / 16000
            st, transcript, stt_s, stt_prep_s = stt(stt_sc, pcm16)
            if i == 1:
                out("STT first call: state=%s model-load wait %.2f s then decode %.2f s" % (st, stt_prep_s, stt_s))
            if st != "ready" or not transcript.strip():
                failures.append("q%d stt state=%s transcript empty=%s" % (i, st, not transcript.strip()))
                transcript = transcript or ""
            try:
                answer, first_tok, total_s = ask_ollama(cfg["ollama_addr"], cfg["ollama_model"], transcript or q)
            except Exception as e:  # honest: Ollama down or model missing is a failure, not a pass
                failures.append("q%d ollama failed: %s" % (i, type(e).__name__))
                answer, first_tok, total_s = "", None, 0.0
            if not answer:
                failures.append("q%d answer empty" % i)
            clip = answer.encode("utf-8")[:1000].decode("utf-8", "ignore") if answer else ""
            a_state, a_rate, a_pcm, a_secs = ("none", 0, b"", 0.0)
            if clip:
                a_state, a_rate, a_pcm, a_secs = tts(tts_sc, clip)
            if not a_pcm:
                failures.append("q%d answer audio empty (state %s)" % (i, a_state))
            audio_s = len(a_pcm) / 2 / a_rate if a_rate else 0.0
            q_cer = cer(q, transcript)
            rows.append(dict(i=i, stt_s=stt_s, first=first_tok, llm=total_s, tts=a_secs, audio_s=audio_s, cer=q_cer))
            out("")
            out("Q%d spoken (synthetic, %.1f s audio): %s" % (i, q_audio_s, q))
            out("   transcript : %s   [STT %.2f s, CER vs known text %.2f]" % (transcript, stt_s, q_cer))
            out("   answer     : %s   [LLM first token %s s, total %.2f s]" % (answer, "%.2f" % first_tok if first_tok else "n/a", total_s))
            out("   answer audio: %d bytes, %.1f s at %d Hz   [TTS %.2f s]" % (len(a_pcm), audio_s, a_rate, a_secs))
            out("   informational: expected digits %s in answer: %s (not an assertion)" % (expect, expect in answer))
            out("   end-to-end after speech end (STT + LLM + TTS, serial): %.2f s" % (stt_s + total_s + a_secs))
    except SystemExit:
        pass
    finally:
        tts_sc.close()
        stt_sc.close()
    v1 = vram_used_mib()
    out("")
    out("VRAM used before / after: %s / %s MiB (sidecars closed after)" % (v0, v1))
    if rows:
        out("median STT %.2f s | median LLM total %.2f s | median TTS(answer) %.2f s | median serial total %.2f s (n=%d)" % (
            statistics.median(r["stt_s"] for r in rows), statistics.median(r["llm"] for r in rows),
            statistics.median(r["tts"] for r in rows),
            statistics.median(r["stt_s"] + r["llm"] + r["tts"] for r in rows), len(rows)))
        out("mean STT CER vs known text %.3f (n=%d, synthetic clean audio: not a real-speech accuracy figure)" % (
            statistics.mean(r["cer"] for r in rows), len(rows)))
        out("Note: TTS time is whole-clause synthesis (no streaming); time-to-first-audio equals that figure.")
    out("")
    out("RESULT: %s" % ("PASS (synthetic plumbing only)" if not failures and len(rows) == len(QUESTIONS) else "FAIL: " + "; ".join(failures)))
    out("Not covered: real microphone, real speech, game noise, Dota fullscreen, playback on speakers, app UI.")
    if a.report:
        os.makedirs(os.path.dirname(os.path.abspath(a.report)), exist_ok=True)
        with open(a.report, "w", encoding="utf-8") as f:
            f.write("\n".join(lines) + "\n")
    return 0 if not failures and len(rows) == len(QUESTIONS) else 1


if __name__ == "__main__":
    sys.exit(main())
