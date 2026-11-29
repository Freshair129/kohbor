"""Source 2 compiled-resource container (``*_c`` files): header and block table. Standard library only."""

from __future__ import annotations

import struct
from dataclasses import dataclass


class ResourceError(ValueError):
    pass


@dataclass(frozen=True)
class Block:
    tag: str
    offset: int
    length: int


def blocks(data: bytes) -> dict[str, Block]:
    """Return the block table. Offsets are absolute; Source 2 stores them relative to the offset field."""
    if len(data) < 16:
        raise ResourceError("resource header is truncated")
    size, header_version, _type_version, table_rel, count = struct.unpack_from("<IHHII", data, 0)
    if header_version != 12:
        raise ResourceError(f"unsupported resource header version {header_version}")
    if size < 16 or size > len(data):
        raise ResourceError("declared resource size is outside the file")
    table = 8 + table_rel
    if count > 64 or table + count * 12 > len(data):
        raise ResourceError("block table is outside the resource")
    out: dict[str, Block] = {}
    for index in range(count):
        entry = table + index * 12
        tag = data[entry:entry + 4].decode("ascii", errors="replace")
        rel, length = struct.unpack_from("<II", data, entry + 4)
        offset = entry + 4 + rel
        if offset + length > len(data):
            raise ResourceError(f"block {tag} exceeds the resource")
        if tag in out:
            raise ResourceError(f"duplicate block {tag}")
        out[tag] = Block(tag, offset, length)
    return out


def block_bytes(data: bytes, tag: str) -> bytes:
    found = blocks(data).get(tag)
    if found is None:
        raise ResourceError(f"{tag} block is absent")
    return data[found.offset:found.offset + found.length]
