import math
import os
import struct
import sys
import tempfile
import unittest
import wave

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gen_interface_sounds as g  # noqa: E402

NAMES = ["interface-open", "interface-got-it", "interface-no", "interface-blocked"]


def blob(path):
    with open(path, "rb") as f:
        return f.read()


def read(path):
    with wave.open(path, "rb") as w:
        assert (w.getnchannels(), w.getsampwidth(), w.getframerate(), w.getcomptype()) == (1, 2, 48000, "NONE")
        raw = w.readframes(w.getnframes())
    return list(struct.unpack("<%dh" % (len(raw) // 2), raw))


class InterfaceSounds(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.d1 = tempfile.TemporaryDirectory()
        cls.d2 = tempfile.TemporaryDirectory()
        g.generate(cls.d1.name)
        g.generate(cls.d2.name)

    @classmethod
    def tearDownClass(cls):
        cls.d1.cleanup()
        cls.d2.cleanup()

    def path(self, n, d=None):
        return os.path.join((d or self.d1).name, n + ".wav")

    def test_deterministic(self):
        for n in NAMES:
            a = blob(self.path(n))
            b = blob(self.path(n, self.d2))
            self.assertEqual(a, b, n)

    def test_canonical_header(self):
        for n in NAMES:
            b = blob(self.path(n))
            self.assertEqual(b[0:4], b"RIFF")
            self.assertEqual(struct.unpack("<I", b[4:8])[0], len(b) - 8)
            self.assertEqual(b[12:16], b"fmt ")
            self.assertEqual(b[36:40], b"data")
            self.assertEqual(len(b), 44 + struct.unpack("<I", b[40:44])[0])

    def test_duration(self):
        for n in NAMES:
            ms = len(read(self.path(n))) * 1000 / 48000
            self.assertGreater(ms, 100, n)
            self.assertLessEqual(ms, 250, n)

    def test_peak_level(self):
        for n in NAMES:
            peak = max(abs(s) for s in read(self.path(n)))
            db = 20 * math.log10(peak / 32768)
            self.assertLessEqual(db, -17.0, n)
            self.assertGreater(db, -25.0, n)

    def test_no_clicks(self):
        for n in NAMES:
            s = read(self.path(n))
            self.assertEqual(s[0], 0, n)
            self.assertLessEqual(abs(s[-1]), 50, n)
            self.assertLessEqual(max(abs(b - a) for a, b in zip(s, s[1:])), 800, n)

    def test_bundled_open_matches_generator(self):
        # only the open cue is a generated tone; the other three bundled files are spoken words cut by
        # cut_interface_voice.py (checked against PROVENANCE.json in test_cut_interface_voice.py)
        for n in ["interface-open"]:
            bundled = os.path.join(g.DEFAULT_OUT, n + ".wav")
            self.assertEqual(blob(bundled), blob(self.path(n)), n)

    def test_pairwise_different(self):
        data = [blob(self.path(n)) for n in NAMES]
        self.assertEqual(len(set(data)), 4)


if __name__ == "__main__":
    unittest.main()
