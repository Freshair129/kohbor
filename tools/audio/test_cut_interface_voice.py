"""Tests for cut_interface_voice.py. A tiny synthetic corpus is built in the test; the real corpus is never read."""
import hashlib
import json
import math
import os
import struct
import sys
import tempfile
import unittest
import wave

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cut_interface_voice as c  # noqa: E402
import gen_interface_sounds as g  # noqa: E402

SPOKEN = ["interface-got-it", "interface-no", "interface-blocked"]
ALL = ["interface-open"] + SPOKEN
SRC_RATE = 24_000
FREQ = {"c020": 300.0, "c035": 440.0, "c033": 520.0}


def blob(path):
    with open(path, "rb") as f:
        return f.read()


def read(path):
    with wave.open(path, "rb") as w:
        assert (w.getnchannels(), w.getsampwidth(), w.getframerate(), w.getcomptype()) == (1, 2, 48000, "NONE")
        raw = w.readframes(w.getnframes())
    return list(struct.unpack("<%dh" % (len(raw) // 2), raw))


def synth_clip(freq, abrupt=False):
    """Low-level pseudo-noise, a tone burst, low-level pseudo-noise (sample rate 24 kHz)."""
    state = 12345

    def noise():
        nonlocal state
        state = (state * 1103515245 + 12345) & 0x7FFFFFFF
        return (state % 61) - 30  # about -60 dBFS, under the -45 dBFS threshold

    pre = 0 if abrupt else SRC_RATE // 5
    post = SRC_RATE // 5
    burst = int(SRC_RATE * 0.5)
    out = [noise() for _ in range(pre)]
    for i in range(burst):
        out.append(int(12000 * math.sin(2 * math.pi * freq * i / SRC_RATE)))  # starts at a non-zero slope
    out += [noise() for _ in range(post)]
    return out, burst


def jload(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def jdump(data, path):
    with open(path, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False)


def write_src(path, samples):
    with wave.open(path, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SRC_RATE)
        w.writeframes(struct.pack("<%dh" % len(samples), *samples))


def build_corpus(root, abrupt=False):
    os.makedirs(os.path.join(root, "clips"), exist_ok=True)
    clips = []
    for _name, (cid, text) in c.CUES.items():
        samples, _ = synth_clip(FREQ[cid], abrupt)
        rel = "clips/%s.wav" % cid
        write_src(os.path.join(root, rel), samples)
        clips.append({
            "id": cid, "file": rel, "text": text, "sha256": hashlib.sha256(blob(os.path.join(root, rel))).hexdigest(),
            "duration_seconds": len(samples) / SRC_RATE, "sample_rate": SRC_RATE,
        })
    with open(os.path.join(root, "manifest.json"), "w", encoding="utf-8") as f:
        json.dump({"voice_id": "rwang", "clips": clips}, f, ensure_ascii=False)


class CutInterfaceVoice(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        t = cls.tmp.name
        cls.corpus = os.path.join(t, "corpus")
        build_corpus(cls.corpus)
        cls.out1 = os.path.join(t, "o1")
        cls.out2 = os.path.join(t, "o2")
        for out in (cls.out1, cls.out2):
            g.generate(out, ["interface-open"])
            c.cut_all(cls.corpus, out)

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def p(self, n, out=None):
        return os.path.join(out or self.out1, n + ".wav")

    def test_deterministic(self):
        for n in ALL:
            self.assertEqual(blob(self.p(n)), blob(self.p(n, self.out2)), n)
        self.assertEqual(blob(os.path.join(self.out1, "PROVENANCE.json")), blob(os.path.join(self.out2, "PROVENANCE.json")))

    def test_loader_profile(self):
        # the rules of crates/kohbor-audio/src/pcm.rs decode_wav and earcons.rs (at most 2 s)
        for n in SPOKEN:
            b = blob(self.p(n))
            self.assertEqual(b[0:4], b"RIFF")
            self.assertEqual(struct.unpack("<I", b[4:8])[0], len(b) - 8)
            self.assertEqual(b[8:16], b"WAVEfmt ")
            self.assertEqual(struct.unpack("<IHHIIHH", b[16:36]), (16, 1, 1, 48000, 96000, 2, 16))
            self.assertEqual(b[36:40], b"data")
            size = struct.unpack("<I", b[40:44])[0]
            self.assertEqual(len(b), 44 + size)
            self.assertEqual(size % 2, 0)
            self.assertGreater(size, 0)
            self.assertLessEqual(size // 2 * 1000 // 48000, 2000)

    def test_duration_at_most_one_second(self):
        for n in SPOKEN:
            ms = len(read(self.p(n))) * 1000 / 48000
            self.assertGreater(ms, 100, n)
            self.assertLessEqual(ms, 1000, n)
            # 500 ms burst + 5 ms lead-in + 30 ms tail
            self.assertAlmostEqual(ms, 535, delta=3, msg=n)

    def test_peak_level(self):
        for n in SPOKEN:
            peak = max(abs(s) for s in read(self.p(n)))
            db = 20 * math.log10(peak / 32768)
            self.assertGreater(db, -19.0, n)
            self.assertLess(db, -17.0, n)

    def test_no_click_at_start_or_end(self):
        for abrupt in (False, True):  # abrupt: the source starts at full level with no silence
            with tempfile.TemporaryDirectory() as t:
                corpus = os.path.join(t, "corpus")
                build_corpus(corpus, abrupt)
                out = os.path.join(t, "out")
                g.generate(out, ["interface-open"])
                c.cut_all(corpus, out)
                for n in SPOKEN:
                    s = read(self.p(n, out))
                    self.assertEqual(s[0], 0, n)
                    self.assertEqual(s[-1], 0, n)
                    edge = s[:240] + s[-960:]
                    self.assertLessEqual(max(abs(b - a) for a, b in zip(s, s[1:])), 800, n)
                    self.assertLessEqual(max(abs(v) for v in s[:3]), 20, n)
                    self.assertLessEqual(max(abs(v) for v in s[-3:]), 20, n)
                    self.assertTrue(edge)

    def test_four_files_pairwise_different(self):
        data = [blob(self.p(n)) for n in ALL]
        self.assertEqual(len(set(data)), 4)

    def test_open_is_untouched(self):
        self.assertEqual(blob(self.p("interface-open")), blob(os.path.join(self.out2, "interface-open.wav")))
        with tempfile.TemporaryDirectory() as t:
            g.generate(t, ["interface-open"])
            self.assertEqual(blob(self.p("interface-open")), blob(os.path.join(t, "interface-open.wav")))

    def test_sha_mismatch_refused(self):
        with tempfile.TemporaryDirectory() as t:
            corpus = os.path.join(t, "corpus")
            build_corpus(corpus)
            m = os.path.join(corpus, "manifest.json")
            data = jload(m)
            data["clips"][0]["sha256"] = "0" * 64
            jdump(data, m)
            out = os.path.join(t, "out")
            g.generate(out, ["interface-open"])
            with self.assertRaises(c.CutError):
                c.cut_all(corpus, out)
            self.assertEqual(c.main(["--corpus", corpus, "--out", out]), 1)
            self.assertFalse(os.path.exists(os.path.join(out, "PROVENANCE.json")))

    def test_text_mismatch_refused(self):
        with tempfile.TemporaryDirectory() as t:
            corpus = os.path.join(t, "corpus")
            build_corpus(corpus)
            m = os.path.join(corpus, "manifest.json")
            data = jload(m)
            data["clips"][0]["text"] = "อย่างอื่น"
            jdump(data, m)
            out = os.path.join(t, "out")
            g.generate(out, ["interface-open"])
            with self.assertRaises(c.CutError):
                c.cut_all(corpus, out)

    def test_provenance_matches_files(self):
        prov = jload(os.path.join(self.out1, "PROVENANCE.json"))
        self.assertEqual([e["file"] for e in prov["files"]], [n + ".wav" for n in ALL])
        for e in prov["files"]:
            self.assertEqual(e["output_sha256"], hashlib.sha256(blob(self.p(e["file"][:-4]))).hexdigest())
            self.assertEqual(e["output_samples"], len(read(self.p(e["file"][:-4]))))


class BundledFiles(unittest.TestCase):
    """The committed files: loader profile, length, level, and agreement with PROVENANCE.json."""

    def test_bundled_files(self):
        d = g.DEFAULT_OUT
        prov = jload(os.path.join(d, "PROVENANCE.json"))
        self.assertEqual([e["file"] for e in prov["files"]], [n + ".wav" for n in ALL])
        seen = set()
        for e in prov["files"]:
            path = os.path.join(d, e["file"])
            b = blob(path)
            seen.add(b)
            self.assertEqual(hashlib.sha256(b).hexdigest(), e["output_sha256"], e["file"])
            s = read(path)  # also checks the 48 kHz mono 16-bit header
            self.assertEqual(len(s), e["output_samples"], e["file"])
            self.assertEqual(struct.unpack("<IHHIIHH", b[16:36]), (16, 1, 1, 48000, 96000, 2, 16))
            self.assertEqual(len(b), 44 + 2 * len(s))
            ms = len(s) * 1000 / 48000
            self.assertLessEqual(ms, 250 if e["file"] == "interface-open.wav" else 1000, e["file"])
            db = 20 * math.log10(max(abs(v) for v in s) / 32768)
            self.assertGreater(db, -19.0, e["file"])
            self.assertLess(db, -17.0, e["file"])
            self.assertEqual((s[0], s[-1]), (0, 0), e["file"])
        self.assertEqual(len(seen), 4)


if __name__ == "__main__":
    unittest.main()
