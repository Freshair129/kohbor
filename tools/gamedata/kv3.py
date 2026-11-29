"""Binary KeyValues3 reader for the one container version observed in the installed game (magic ``\\x053VK``,
"version 5"), standard library only (zstd comes from Python 3.14's ``compression.zstd``).

The layout below was worked out on 2026-11-29 from ``maps/dota/entities/default_ents.vents_c`` (build 6997); no
public specification was read. The parser is strict: it checks every region size from the header against the bytes
it consumed and fails closed on anything it has not seen (another version, LZ4, non-empty binary blobs, 16-bit
values, byte-sized auxiliary arrays, or a type code whose data source is unverified).

Header (little endian, offsets from the magic):
   0 magic            4 format GUID (16)     20 compression (0 none, 2 zstd)   24 dict id u16, frame size u16
  28 strings bytes   32 aux ints            36 aux eight-byte values           40 types length
  44 (legacy u16 counts)  48 uncompressed total  52 compressed total  56 block count  60 block data bytes
  64 shorts (buffer 1)  68 unused   72/76 buffer 1 size/compressed   80/84 buffer 2 size/compressed
  88 bytes  92 shorts  96 ints  100 eight-byte values (buffer 2)   104 unused   108 objects   112, 116 unused
 120 buffer 1 frame, buffer 2 frame, then a block-data frame.
Buffer 1: strings (count = first aux int), aux ints, aux eight-byte values (8-aligned).
Buffer 2: object member counts, bytes, ints (4-aligned), eight-byte values (8-aligned), types, block sizes, trailer.
"""

from __future__ import annotations

import struct
from dataclasses import dataclass

MAGIC_V5 = b"\x053VK"
TRAILER = 0xFFEEDD00


class Kv3Error(ValueError):
    pass


@dataclass(frozen=True)
class Unresolved:
    """A value whose type code carries no data and whose meaning is not verified (codes 26 and 27)."""

    type_code: int


@dataclass(frozen=True)
class Blob:
    index: int
    size: int


def _zstd(data: bytes) -> bytes:
    try:
        from compression import zstd  # Python 3.14+
    except ImportError as exc:  # pragma: no cover - depends on interpreter
        raise Kv3Error("zstd needs Python 3.14 (compression.zstd)") from exc
    return zstd.decompress(data)


def _align(value: int, to: int) -> int:
    return (value + to - 1) // to * to


class _Reader:
    def __init__(self, header: dict, buf1: bytes, buf2: bytes):
        h = header
        n_strings_bytes, n_aux_ints, n_aux_eight = h["strings_bytes"], h["aux_ints"], h["aux_eight"]
        aux_ints_at = _align(n_strings_bytes, 4)
        aux_eight_at = _align(aux_ints_at + 4 * n_aux_ints, 8)
        if aux_eight_at + 8 * n_aux_eight != len(buf1):
            raise Kv3Error("buffer 1 size does not match its counts")
        self.aux_ints = struct.unpack_from(f"<{n_aux_ints}i", buf1, aux_ints_at)
        self.aux_eight = buf1[aux_eight_at:]
        if not self.aux_ints:
            raise Kv3Error("string count is absent")
        string_count = self.aux_ints[0]
        parts = buf1[:n_strings_bytes].split(b"\0")
        if len(parts) < string_count:
            raise Kv3Error("string table is shorter than its count")
        self.strings = [p.decode("utf-8", errors="replace") for p in parts[:string_count]]
        self.ai, self.ae = 1, 0

        pos = 0
        self.obj_counts = struct.unpack_from(f"<{h['objects']}i", buf2, pos)
        pos += 4 * h["objects"]
        self.bytes_ = buf2[pos:pos + h["bytes"]]
        pos = _align(pos + h["bytes"], 4)
        self.ints = struct.unpack_from(f"<{h['ints']}i", buf2, pos)
        pos = _align(pos + 4 * h["ints"], 8)
        self.eight = buf2[pos:pos + 8 * h["eight"]]
        pos += 8 * h["eight"]
        self.types = buf2[pos:pos + h["types"]]
        pos += h["types"]
        self.block_sizes = struct.unpack_from(f"<{h['blocks']}I", buf2, pos)
        pos += 4 * h["blocks"]
        if pos + 4 != len(buf2) or struct.unpack_from("<I", buf2, pos)[0] != TRAILER:
            raise Kv3Error("buffer 2 layout does not match its counts")
        self.o = self.b = self.i = self.e = self.t = self.blob = 0

    def _type(self) -> int:
        t = self.types[self.t]
        self.t += 1
        if t & 0x80:
            t &= 0x7F
            self.t += 1  # flag byte, not used here
        return t

    def _int(self) -> int:
        v = self.ints[self.i]
        self.i += 1
        return v

    def _byte(self) -> int:
        v = self.bytes_[self.b]
        self.b += 1
        return v

    def _eight(self, fmt: str):
        v = struct.unpack_from(fmt, self.eight, 8 * self.e)[0]
        self.e += 1
        return v

    def _string(self, index: int) -> str | None:
        if index == -1:
            return None
        if not 0 <= index < len(self.strings):
            raise Kv3Error("string index out of range")
        return self.strings[index]

    def _aux(self, t: int):
        if t == 5:
            v = struct.unpack_from("<d", self.aux_eight, 8 * self.ae)[0]
            self.ae += 1
            return v
        if t in (3, 4):
            v = struct.unpack_from("<q" if t == 3 else "<Q", self.aux_eight, 8 * self.ae)[0]
            self.ae += 1
            return v
        if t in (11, 12):
            v = self.aux_ints[self.ai]
            self.ai += 1
            return v & 0xFFFFFFFF if t == 12 else v
        raise Kv3Error(f"auxiliary array of type {t} is not supported")

    def value(self, t: int):
        if t == 1:
            return None
        if t == 2:
            return bool(self._byte())
        if t == 13:
            return True
        if t == 14:
            return False
        if t == 15:
            return 0
        if t == 16:
            return 1
        if t == 17:
            return 0.0
        if t == 18:
            return 1.0
        if t == 3:
            return self._eight("<q")
        if t == 4:
            return self._eight("<Q")
        if t == 5:
            return self._eight("<d")
        if t == 11:
            return self._int()
        if t == 12:
            return self._int() & 0xFFFFFFFF
        if t == 6:
            return self._string(self._int())
        if t == 7:
            index = self.blob
            self.blob += 1
            size = self.block_sizes[index]
            if size:
                raise Kv3Error("non-empty binary blobs are not supported")
            return Blob(index, size)
        if t == 8:
            return [self.value(self._type()) for _ in range(self._int())]
        if t == 9:
            count = self.obj_counts[self.o]
            self.o += 1
            out: dict = {}
            for _ in range(count):
                key = self._string(self._int())
                out[key] = self.value(self._type())
            return out
        if t == 10:
            n = self._int()
            sub = self._type()
            return [self.value(sub) for _ in range(n)]
        if t == 24:
            n = self._byte()
            sub = self._type()
            return [self.value(sub) for _ in range(n)]
        if t == 25:
            n = self._byte()
            sub = self._type()
            return [self._aux(sub) for _ in range(n)]
        if t in (26, 27):
            return Unresolved(t)
        raise Kv3Error(f"type code {t} is not supported")


def parse_header(data: bytes) -> dict:
    if len(data) < 120 or data[:4] != MAGIC_V5:
        raise Kv3Error("not a KV3 version 5 block")
    u = lambda off: struct.unpack_from("<I", data, off)[0]  # noqa: E731
    h = {
        "compression": u(20), "strings_bytes": u(28), "aux_ints": u(32), "aux_eight": u(36), "types": u(40),
        "uncompressed_total": u(48), "compressed_total": u(52), "blocks": u(56), "block_bytes": u(60),
        "aux_shorts": u(64), "buf1_size": u(72), "buf1_compressed": u(76), "buf2_size": u(80),
        "buf2_compressed": u(84), "bytes": u(88), "shorts": u(92), "ints": u(96), "eight": u(100),
        "objects": u(108),
    }
    if h["aux_shorts"] or h["shorts"]:
        raise Kv3Error("16-bit value regions are not supported")
    if h["block_bytes"]:
        raise Kv3Error("binary blob data is not supported")
    if h["buf1_size"] + h["buf2_size"] != h["uncompressed_total"]:
        raise Kv3Error("buffer sizes do not add up")
    return h


def loads(data: bytes):
    """Parse one KV3 version 5 block (for example a resource's DATA block) into plain Python values."""
    h = parse_header(data)
    body = data[120:]
    if h["compression"] == 2:
        buf1 = _zstd(body[:h["buf1_compressed"]])
        buf2 = _zstd(body[h["buf1_compressed"]:h["buf1_compressed"] + h["buf2_compressed"]])
    elif h["compression"] == 0:
        buf1 = body[:h["buf1_size"]]
        buf2 = body[h["buf1_size"]:h["buf1_size"] + h["buf2_size"]]
    else:
        raise Kv3Error(f"compression method {h['compression']} is not supported")
    if len(buf1) != h["buf1_size"] or len(buf2) != h["buf2_size"]:
        raise Kv3Error("decompressed sizes differ from the header")
    reader = _Reader(h, buf1, buf2)
    root = reader.value(reader._type())
    consumed = (reader.t, reader.o, reader.b, reader.i, reader.e, reader.ai, reader.ae)
    expected = (h["types"], h["objects"], h["bytes"], h["ints"], h["eight"], h["aux_ints"], h["aux_eight"])
    if consumed != expected:
        raise Kv3Error(f"parse did not consume every region: {consumed} != {expected}")
    return root
