"""Compiled texture (``*.vtex_c``) to PNG, standard library only.

Mirrors ``crates/kohbor-game-assets/src/texture.rs``: resource header v12, VTEX v1, one 2D mip; formats DXT1 (1),
DXT5 (2), RGBA8888 (4), BGRA8888 (28) and embedded PNG (16/18, copied unchanged up to IEND). DXT5 with the
resource-edit marker "YCoCg Conv" is converted for display exactly as the app does.
"""

from __future__ import annotations

import struct
import zlib
from dataclasses import dataclass

from s2resource import ResourceError, blocks

PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
MAX_DIMENSION = 4096


class TextureError(ValueError):
    pass


@dataclass(frozen=True)
class Decoded:
    width: int
    height: int
    format_code: int
    png: bytes
    ycocg: bool


def _rgb565(v: int) -> tuple[int, int, int, int]:
    r, g, b = (v >> 11) & 0x1F, (v >> 5) & 0x3F, v & 0x1F
    return ((r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2), 255)


def _color_block(block: bytes, dxt5: bool, alphas: list[int] | None) -> list[tuple[int, int, int, int]]:
    c0, c1, codes = struct.unpack_from("<HHI", block, 0)
    p0, p1 = _rgb565(c0), _rgb565(c1)
    if c0 > c1 or dxt5:
        p2 = tuple((2 * p0[i] + p1[i]) // 3 for i in range(3)) + (255,)
        p3 = tuple((p0[i] + 2 * p1[i]) // 3 for i in range(3)) + (255,)
    else:
        p2 = tuple((p0[i] + p1[i]) // 2 for i in range(3)) + (255,)
        p3 = (0, 0, 0, 0)
    palette = (p0, p1, p2, p3)
    out = []
    for pixel in range(16):
        r, g, b, a = palette[(codes >> (2 * pixel)) & 3]
        if alphas is not None:
            a = alphas[pixel]
        out.append((r, g, b, a))
    return out


def _alpha_palette(a0: int, a1: int) -> list[int]:
    values = [a0, a1]
    if a0 > a1:
        values += [((7 - i) * a0 + i * a1) // 7 for i in range(1, 7)]
    else:
        values += [((5 - i) * a0 + i * a1) // 5 for i in range(1, 5)] + [0, 255]
    return values


def decode_dxt(payload: bytes, width: int, height: int, dxt5: bool) -> bytearray:
    block_bytes = 16 if dxt5 else 8
    cols, rows = (width + 3) // 4, (height + 3) // 4
    if len(payload) < cols * rows * block_bytes:
        raise TextureError("compressed block data is truncated")
    rgba = bytearray(width * height * 4)
    for by in range(rows):
        for bx in range(cols):
            start = (by * cols + bx) * block_bytes
            block = payload[start:start + block_bytes]
            if dxt5:
                table = _alpha_palette(block[0], block[1])
                codes = int.from_bytes(block[2:8], "little")
                alphas = [table[(codes >> (3 * i)) & 7] for i in range(16)]
                pixels = _color_block(block[8:16], True, alphas)
            else:
                pixels = _color_block(block, False, None)
            for ly in range(4):
                y = by * 4 + ly
                if y >= height:
                    continue
                for lx in range(4):
                    x = bx * 4 + lx
                    if x >= width:
                        continue
                    at = (y * width + x) * 4
                    rgba[at:at + 4] = bytes(pixels[ly * 4 + lx])
    return rgba


def ycocg_to_rgb(rgba: bytearray) -> None:
    for at in range(0, len(rgba), 4):
        scale = rgba[at + 2] / (255.0 / 8.0) + 1.0
        co = (rgba[at] - 128.0) / scale
        cg = (rgba[at + 1] - 128.0) / scale
        y = float(rgba[at + 3])
        clamp = lambda v: max(0, min(255, int(round(v))))  # noqa: E731
        rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3] = clamp(y + co - cg), clamp(y + cg), clamp(y - co - cg), 255


def encode_png(width: int, height: int, rgba: bytes) -> bytes:
    """Deterministic RGBA8 PNG (filter 0, zlib level 9, no ancillary chunks)."""
    if len(rgba) != width * height * 4:
        raise TextureError("pixel buffer size mismatch")
    raw = b"".join(b"\0" + bytes(rgba[y * width * 4:(y + 1) * width * 4]) for y in range(height))

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return PNG_SIGNATURE + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def _embedded_png(payload: bytes) -> bytes:
    pos = 8
    while pos + 12 <= len(payload):
        length = struct.unpack_from(">I", payload, pos)[0]
        kind = payload[pos + 4:pos + 8]
        end = pos + 12 + length
        if end > len(payload):
            break
        if zlib.crc32(payload[pos + 4:pos + 8 + length]) & 0xFFFFFFFF != struct.unpack_from(">I", payload, pos + 8 + length)[0]:
            raise TextureError("embedded PNG chunk CRC mismatch")
        if kind == b"IEND":
            return payload[:end]
        pos = end
    raise TextureError("embedded PNG has no IEND")


def decode_vtex_c(data: bytes) -> Decoded:
    try:
        table = blocks(data)
    except ResourceError as exc:
        raise TextureError(str(exc)) from exc
    block = table.get("DATA")
    if block is None or block.length < 28:
        raise TextureError("DATA block is absent or too short for VTEX metadata")
    metadata_len = struct.unpack_from("<I", data, 0)[0]
    h = block.offset
    if struct.unpack_from("<H", data, h)[0] != 1:
        raise TextureError("unsupported VTEX version")
    width, height, depth = struct.unpack_from("<HHH", data, h + 20)
    fmt, mips = data[h + 26], data[h + 27]
    if not (0 < width <= MAX_DIMENSION and 0 < height <= MAX_DIMENSION) or depth != 1 or mips != 1:
        raise TextureError("unsupported dimensions or mip layout")
    edit = b"".join(data[b.offset:b.offset + b.length] for t, b in table.items() if t in ("RED2", "REDI"))
    ycocg = b"ycocg conv" in edit.lower()
    payload = data[metadata_len:]
    n = width * height * 4
    if fmt in (16, 18) and payload.startswith(PNG_SIGNATURE):
        return Decoded(width, height, fmt, _embedded_png(payload), False)
    if fmt == 1:
        rgba = decode_dxt(payload, width, height, dxt5=False)
    elif fmt == 2:
        rgba = decode_dxt(payload, width, height, dxt5=True)
        if ycocg:
            ycocg_to_rgb(rgba)
    elif fmt == 4:
        if len(payload) < n:
            raise TextureError("RGBA8888 payload is truncated")
        rgba = bytearray(payload[:n])
    elif fmt == 28:
        if len(payload) < n:
            raise TextureError("BGRA8888 payload is truncated")
        rgba = bytearray(n)
        rgba[0::4], rgba[1::4], rgba[2::4], rgba[3::4] = payload[2:n:4], payload[1:n:4], payload[0:n:4], payload[3:n:4]
    else:
        raise TextureError(f"unsupported texture format {fmt}")
    return Decoded(width, height, fmt, encode_png(width, height, rgba), ycocg and fmt == 2)
