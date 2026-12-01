"""Valve KeyValues (KV1 text) parser, standard library only.

Same syntax rules as ``crates/kohbor-game-assets/src/keyvalues.rs`` (the app's parser): quoted and unquoted words,
``//`` and ``/* */`` comments, nested objects, duplicate keys kept in order. Lookups are case-insensitive and return
the last occurrence, matching Valve's override behaviour. Directives such as ``#base`` stay ordinary pairs.
"""

from __future__ import annotations

from dataclasses import dataclass, field


class KvParseError(ValueError):
    def __init__(self, offset: int, message: str):
        super().__init__(f"KeyValues parse error at offset {offset}: {message}")
        self.offset = offset
        self.message = message


@dataclass
class KvObject:
    entries: list[tuple[str, "str | KvObject"]] = field(default_factory=list)

    def get(self, key: str) -> "str | KvObject | None":
        lowered = key.lower()
        for name, value in reversed(self.entries):
            if name.lower() == lowered:
                return value
        return None

    def scalar(self, key: str) -> str | None:
        value = self.get(key)
        return value if isinstance(value, str) else None

    def object(self, key: str) -> "KvObject | None":
        value = self.get(key)
        return value if isinstance(value, KvObject) else None

    def items(self):
        return list(self.entries)

    def to_plain(self) -> dict:
        """Last-wins plain dict (case preserved from the last occurrence)."""
        out: dict = {}
        seen: dict[str, str] = {}
        for name, value in self.entries:
            plain = value.to_plain() if isinstance(value, KvObject) else value
            previous = seen.get(name.lower())
            if previous is not None:
                out.pop(previous, None)
            seen[name.lower()] = name
            out[name] = plain
        return out


_OPEN, _CLOSE, _END = object(), object(), object()
_ESCAPES = {'"': '"', "\\": "\\", "n": "\n", "r": "\r", "t": "\t"}


class _Lexer:
    def __init__(self, text: str):
        self.text = text
        self.pos = 1 if text.startswith("﻿") else 0

    def _skip(self) -> None:
        text, n = self.text, len(self.text)
        while self.pos < n:
            ch = text[self.pos]
            if ch.isspace():
                self.pos += 1
            elif text.startswith("//", self.pos):
                end = text.find("\n", self.pos)
                self.pos = n if end < 0 else end + 1
            elif text.startswith("/*", self.pos):
                end = text.find("*/", self.pos + 2)
                if end < 0:
                    raise KvParseError(self.pos, "unterminated block comment")
                self.pos = end + 2
            else:
                return

    def next(self):
        self._skip()
        text = self.text
        if self.pos >= len(text):
            return _END
        ch = text[self.pos]
        if ch == "{":
            self.pos += 1
            return _OPEN
        if ch == "}":
            self.pos += 1
            return _CLOSE
        if ch == '"':
            return self._quoted()
        return self._unquoted()

    def _quoted(self) -> str:
        start = self.pos
        self.pos += 1
        out: list[str] = []
        text, n = self.text, len(self.text)
        while self.pos < n:
            ch = text[self.pos]
            self.pos += 1
            if ch == '"':
                return "".join(out)
            if ch == "\\":
                if self.pos >= n:
                    break
                nxt = text[self.pos]
                self.pos += 1
                out.append(_ESCAPES.get(nxt, "\\" + nxt))
            else:
                out.append(ch)
        raise KvParseError(start, "unterminated quoted string")

    def _unquoted(self) -> str:
        start = self.pos
        text, n = self.text, len(self.text)
        while self.pos < n:
            ch = text[self.pos]
            if ch.isspace() or ch in "{}" or text.startswith("//", self.pos):
                break
            self.pos += 1
        if self.pos == start:
            raise KvParseError(start, "expected token")
        return text[start:self.pos]


def parse(text: str) -> KvObject:
    lexer = _Lexer(text)
    return _parse_object(lexer, nested=False)


def _parse_object(lexer: _Lexer, nested: bool) -> KvObject:
    obj = KvObject()
    while True:
        key = lexer.next()
        if key is _END:
            if nested:
                raise KvParseError(lexer.pos, "unterminated object")
            return obj
        if key is _CLOSE:
            if nested:
                return obj
            raise KvParseError(lexer.pos, "unexpected closing brace")
        if key is _OPEN:
            raise KvParseError(lexer.pos, "expected key before opening brace")
        value = lexer.next()
        if value is _OPEN:
            obj.entries.append((key, _parse_object(lexer, nested=True)))
        elif isinstance(value, str):
            obj.entries.append((key, value))
        elif value is _END:
            raise KvParseError(lexer.pos, "missing value after key")
        else:
            raise KvParseError(lexer.pos, "missing value before closing brace")
