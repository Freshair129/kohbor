"""Read-only Valve VPK (version 1 and 2) reader, standard library only.

Opens the directory file with mode ``rb`` only and never writes beside it. Supports the split layout
(``pak01_dir.vpk`` + ``pak01_NNN.vpk``), single-file VPKs (``maps/dota.vpk``) and an in-memory VPK given as bytes
(a VPK nested inside another resource).
"""

from __future__ import annotations

import io
import struct
import zlib
from dataclasses import dataclass
from pathlib import Path

SIGNATURE = 0x55AA1234
DIR_ARCHIVE_INDEX = 0x7FFF
MAX_ENTRY_BYTES = 256 * 1024 * 1024


class VpkError(ValueError):
    """The VPK is malformed or an entry cannot be read."""


@dataclass(frozen=True)
class Entry:
    path: str
    crc: int
    preload: bytes
    archive_index: int
    offset: int
    length: int

    @property
    def size(self) -> int:
        return len(self.preload) + self.length


def _cstring(stream: io.BufferedIOBase) -> str:
    out = bytearray()
    while True:
        b = stream.read(1)
        if not b:
            raise VpkError("string truncated in directory tree")
        if b == b"\0":
            return out.decode("utf-8", errors="strict")
        out += b
        if len(out) > 4096:
            raise VpkError("directory string too long")


class Vpk:
    """A VPK opened read only. ``source`` is a path to a ``*_dir.vpk``/single VPK, or raw bytes."""

    def __init__(self, source: str | Path | bytes):
        if isinstance(source, (bytes, bytearray)):
            self._bytes: bytes | None = bytes(source)
            self.path: Path | None = None
            data = self._bytes
        else:
            self._bytes = None
            self.path = Path(source)
            with open(self.path, "rb") as fh:
                data = fh.read(28)
        if len(data) < 12:
            raise VpkError("header truncated")
        signature, version, tree_size = struct.unpack_from("<III", data, 0)
        if signature != SIGNATURE:
            raise VpkError("signature mismatch")
        if version == 1:
            header_len = 12
        elif version == 2:
            header_len = 28
        else:
            raise VpkError(f"unsupported VPK version {version}")
        self.version = version
        self.header_len = header_len
        self.tree_size = tree_size
        self.data_start = header_len + tree_size
        if self._bytes is not None:
            tree = self._bytes[header_len:header_len + tree_size]
        else:
            with open(self.path, "rb") as fh:  # type: ignore[arg-type]
                fh.seek(header_len)
                tree = fh.read(tree_size)
        if len(tree) != tree_size:
            raise VpkError("directory tree truncated")
        self.entries: dict[str, Entry] = {}
        self._parse_tree(tree)

    def _parse_tree(self, tree: bytes) -> None:
        stream = io.BytesIO(tree)
        while True:
            ext = _cstring(stream)
            if not ext:
                break
            while True:
                folder = _cstring(stream)
                if not folder:
                    break
                while True:
                    name = _cstring(stream)
                    if not name:
                        break
                    record = stream.read(18)
                    if len(record) != 18:
                        raise VpkError("entry record truncated")
                    crc, preload_len, archive, offset, length, term = struct.unpack("<IHHIIH", record)
                    if term != 0xFFFF:
                        raise VpkError("entry terminator mismatch")
                    preload = stream.read(preload_len)
                    if len(preload) != preload_len:
                        raise VpkError("preload truncated")
                    folder_part = "" if folder.strip() == "" else folder.strip("/") + "/"
                    ext_part = "" if ext.strip() == "" else "." + ext
                    path = f"{folder_part}{name}{ext_part}".lower()
                    self.entries[path] = Entry(path, crc, preload, archive, offset, length)

    def find(self, path: str) -> Entry | None:
        return self.entries.get(path.replace("\\", "/").lower())

    def list_prefix(self, prefix: str, ext: str | None = None) -> list[Entry]:
        prefix = prefix.replace("\\", "/").lower().rstrip("/") + "/"
        out = [e for p, e in self.entries.items() if p.startswith(prefix) and (ext is None or p.endswith("." + ext))]
        return sorted(out, key=lambda e: e.path)

    def _archive_path(self, index: int) -> Path:
        if self.path is None:
            raise VpkError("in-memory VPK has no numbered archives")
        stem = self.path.name
        if not stem.endswith("_dir.vpk"):
            raise VpkError("entry points to a numbered archive but this is not a _dir.vpk")
        return self.path.with_name(f"{stem[:-len('_dir.vpk')]}_{index:03d}.vpk")

    def read(self, entry: Entry, verify_crc: bool = True) -> bytes:
        if entry.size > MAX_ENTRY_BYTES:
            raise VpkError("entry exceeds size limit")
        body = b""
        if entry.length:
            if entry.archive_index == DIR_ARCHIVE_INDEX:
                start = self.data_start + entry.offset
                if self._bytes is not None:
                    body = self._bytes[start:start + entry.length]
                else:
                    with open(self.path, "rb") as fh:  # type: ignore[arg-type]
                        fh.seek(start)
                        body = fh.read(entry.length)
            else:
                with open(self._archive_path(entry.archive_index), "rb") as fh:
                    fh.seek(entry.offset)
                    body = fh.read(entry.length)
            if len(body) != entry.length:
                raise VpkError(f"entry data truncated: {entry.path}")
        data = entry.preload + body
        if verify_crc and (zlib.crc32(data) & 0xFFFFFFFF) != entry.crc:
            raise VpkError(f"CRC mismatch: {entry.path}")
        return data

    def read_path(self, path: str) -> bytes | None:
        entry = self.find(path)
        return None if entry is None else self.read(entry)
