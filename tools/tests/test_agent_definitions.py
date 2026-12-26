"""The Claude Code agent definitions in .claude/agents (role, fixed model, tool list, short prompt)."""

from __future__ import annotations

import re
import unittest
from pathlib import Path

AGENTS_DIR = Path(__file__).resolve().parents[2] / ".claude" / "agents"
EXPECTED = {"kohbor-implementer": "sonnet", "kohbor-reader": "haiku", "kohbor-build-desk": "sonnet"}


def read_definition(path: Path) -> tuple[dict, str]:
    """(front matter, body); ``tools`` is split on commas into a list."""
    text = path.read_text(encoding="utf-8-sig")
    head, body = re.match(r"(?s)---\r?\n(.*?)\r?\n---\r?\n(.*)", text).groups()
    meta: dict = dict((key, value.strip()) for key, _, value in (line.partition(":") for line in head.splitlines()))
    if "tools" in meta:
        meta["tools"] = [tool.strip() for tool in meta["tools"].split(",") if tool.strip()]
    return meta, body


class AgentDefinitionTests(unittest.TestCase):
    def test_each_definition_fixes_name_and_model(self) -> None:
        for name, model in EXPECTED.items():
            meta, _ = read_definition(AGENTS_DIR / f"{name}.md")
            self.assertEqual((meta["name"], meta["model"]), (name, model))
            self.assertTrue(meta.get("description"), name)

    def test_no_definition_can_start_agents(self) -> None:
        for name in EXPECTED:
            meta, _ = read_definition(AGENTS_DIR / f"{name}.md")
            self.assertNotIn("Agent", meta["tools"])  # tools is required, never inherited
            self.assertNotIn("Task", meta["tools"])

    def test_reader_cannot_write(self) -> None:
        meta, _ = read_definition(AGENTS_DIR / "kohbor-reader.md")
        self.assertEqual(set(meta["tools"]), {"Read", "Grep", "Glob"})

    def test_body_cites_its_procedure_and_is_short(self) -> None:
        for name in EXPECTED:
            _, body = read_definition(AGENTS_DIR / f"{name}.md")
            self.assertIn(f"procedures/{name.removeprefix('kohbor-')}.md", body)
            self.assertLessEqual(len(body.splitlines()), 40)


if __name__ == "__main__":
    unittest.main()
