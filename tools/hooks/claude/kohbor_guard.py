#!/usr/bin/env python3
"""Kohbor workflow guard v0: a Claude Code PreToolUse and SessionStart hook (standard library only).

    python -I -B kohbor_guard.py pretool         < hook JSON
    python -I -B kohbor_guard.py session-start   < hook JSON

It acts only for a Kohbor checkout (git common directory = <primary>/.git), the coordination ledger or the cargo
lanes; for everything else it exits 0 without a word. Installed by install-guard.ps1, which writes
kohbor_guard_config.json next to the installed copy. It reads files only and starts no process.

It is a guard against forgetting, not a security boundary: a script file, an interpreter or a tool that the hook
matcher does not list reaches the same effect unseen (docs/delivery/AGENT-WORKFLOW.md section 11).
"""

from __future__ import annotations

import datetime as dt
import json
import os
import re
import sys

CONFIG_NAME = "kohbor_guard_config.json"
DEFAULTS = {
    "primary": "F:/kohbor",
    "coord_dir": "F:/kohbor-coord",
    "lanes_dir": "F:/cargo-lanes",
    "home_dir": None,
    "protected_dirs": ["C:/Program Files/ClaudeCode"],
    "install_dir": None,
    "enforce_after": None,
}
BUILD_DESK = "kohbor-build-desk"
MAIN_BRANCH = "main"
EXCERPT_LIMIT = 200
MAX_DEPTH = 4
# Subagent calls (CHK-1). Current docs name the tool `Agent`; `Task` is its older name and is matched too.
AGENT_TOOLS = ("Agent", "Task")
MODEL_IN_DEFINITION = ("kohbor-implementer", "kohbor-reader")
TOP_MODELS = ("opus", "fable")
WORK_MODEL = re.compile(r"(claude-)?(haiku|sonnet)(-\d+)*")
TASK_ID = re.compile(r"T-\d{6}-[0-9a-f]{4}")

DENY_TEXT = {
    "primary-checkout": (
        "{primary} is the primary checkout; sessions do not change it ({detail}). Work in a worktree: your app "
        "worktree, or `git worktree add F:\\kohbor-wt\\<name> -b <branch> origin/main`. Allowed here: fetch, "
        "pull --ff-only, read-only git, .claude\\launch.json."
    ),
    "protected-path": (
        "{detail} belongs to the guard or to the Claude settings; sessions do not write it. Change the guard's "
        "source in your worktree (tools/hooks/claude/) or ask the owner to do the change."
    ),
    "build-release": (
        "release and bundled desktop builds are made by the kohbor-build-desk session only. Use a debug build "
        "or tools/gate.py, or ask the build desk for a test exe."
    ),
    "agent-model": "{detail} (docs/governance/AGENT-ROUTING.md sections 4 and 6.1).",
    "guard-error": (
        "the guard failed on this call and it looks like a protected write or a history rewrite, so it is "
        "stopped. Tell the owner; see guard-log in the coordination ledger."
    ),
}


# ---------------------------------------------------------------- paths


def real(path: str) -> str:
    try:
        return os.path.realpath(path)
    except (OSError, ValueError):
        return os.path.normpath(path)


def same(first: str, second: str) -> bool:
    return os.path.normcase(first) == os.path.normcase(second)


def under(path: str, root: str) -> bool:
    path, root = os.path.normcase(path), os.path.normcase(root).rstrip("\\/")
    return path == root or path.startswith(root + os.sep)


def resolve(text: object, base: str | None, home: str, shell: bool = False) -> str | None:
    """The real absolute path of `text`; None when it cannot be known. `shell` expands what a shell would."""
    if not isinstance(text, str) or not text.strip():
        return None
    path = text.strip()
    if path.startswith("\\\\?\\"):
        path = path[4:]
    path = re.sub(r"^~(?=$|[\\/])", lambda _: home, path)
    if shell:
        path = re.sub(
            r"(?i)^(\$HOME|\$\{HOME\}|\$env:USERPROFILE|\$\{env:USERPROFILE\}|%USERPROFILE%)(?=$|[\\/])",
            lambda _: home,
            path,
        )
        path = re.sub(
            r"(?i)^(\$env:ProgramFiles|\$\{env:ProgramFiles\}|%ProgramFiles%)(?=$|[\\/])",
            lambda _: os.environ.get("ProgramFiles", "C:/Program Files"),
            path,
        )
        if "$" in path or "%" in path:
            return None
    if os.name == "nt":
        drive = re.match(r"^/(?:cygdrive/|mnt/)?([A-Za-z])(?=$|/)", path)
        if drive:
            path = drive.group(1) + ":/" + path[drive.end():].lstrip("/")
    if not os.path.isabs(path):
        if base is None:
            return None
        path = os.path.join(base, path)
    return real(path)


def git_info(path: str) -> tuple[str, str, str] | None:
    """(top level, git directory, common git directory) of the checkout that holds `path`; no process is started."""
    current = path
    while True:
        dot = os.path.join(current, ".git")
        if os.path.isdir(dot):
            return current, dot, dot
        if os.path.isfile(dot):
            try:
                with open(dot, encoding="utf-8", errors="replace") as stream:
                    target = stream.read(4096).partition("gitdir:")[2].strip()
                git_dir = real(target if os.path.isabs(target) else os.path.join(current, target))
                common = git_dir
                pointer = os.path.join(git_dir, "commondir")
                if os.path.isfile(pointer):
                    with open(pointer, encoding="utf-8", errors="replace") as stream:
                        common = real(os.path.join(git_dir, stream.read(4096).strip()))
                return current, git_dir, common
            except (OSError, ValueError):
                return current, dot, dot
        parent = os.path.dirname(current)
        if parent == current:
            return None
        current = parent


# ---------------------------------------------------------------- configuration, ledger, rules


def load_config(path: str) -> dict:
    config = dict(DEFAULTS)
    try:
        with open(path, encoding="utf-8-sig") as stream:
            data = json.load(stream)
        config.update({key: value for key, value in data.items() if key in DEFAULTS and value})
    except FileNotFoundError:
        pass
    except (OSError, ValueError, AttributeError):
        config["broken"] = True
    return config


def parse_time(text: object) -> dt.datetime | None:
    try:
        value = dt.datetime.fromisoformat(str(text))
        return value if value.tzinfo else value.astimezone()
    except (TypeError, ValueError):
        return None


def redact(text: str) -> str:
    text = re.sub(
        r"(?i)([\w$:{}-]*(?:password|passwd|token|secret|key|credential|authorization)[\w}-]*\s*[=: ]\s*)"
        r"(\"[^\"]*\"|'[^']*'|\S+)",
        r"\1***",
        text,
    )
    text = re.sub(r"(?i)(bearer\s+)\S+", r"\1***", text)
    return re.sub(r"(://)[^/\s:@]+:[^/\s@]+@", r"\1***@", text)


class Guard:
    def __init__(self, config: dict):
        self.config = config
        self.home = real(config["home_dir"] or os.path.expanduser("~"))
        self.primary = real(config["primary"])
        self.coord = real(config["coord_dir"])
        self.lanes = real(config["lanes_dir"])
        self.primary_git = os.path.join(self.primary, ".git")
        self.log_dir = os.path.join(self.coord, "guard-log")
        self.off_file = os.path.join(self.coord, "GUARD-OFF")
        protected = list(config["protected_dirs"]) + ([config["install_dir"]] if config["install_dir"] else [])
        self.protected_dirs = [real(path) for path in protected]
        self.settings_files = {
            os.path.normcase(os.path.join(self.home, ".claude", name))
            for name in ("settings.json", "settings.local.json")
        }
        self.marks = [os.path.basename(path).lower() for path in (self.primary, self.coord, self.lanes)]

    def off(self) -> bool:
        return os.path.exists(self.off_file)

    def in_scope(self, path: str) -> bool:
        if under(path, self.coord) or under(path, self.lanes) or under(path, self.primary):
            return True
        info = git_info(path)
        return info is not None and same(info[2], self.primary_git)

    def in_primary_checkout(self, directory: str) -> bool:
        info = git_info(directory)
        return info is not None and same(info[1], self.primary_git)

    def primary_file(self, path: str) -> bool:
        """A file of the primary checkout itself; linked worktrees inside it and launch.json are not."""
        if not under(path, self.primary) or same(path, os.path.join(self.primary, ".claude", "launch.json")):
            return False
        info = git_info(path)
        return info is None or same(info[1], self.primary_git)

    def protected(self, path: str) -> bool:
        return (
            same(path, self.off_file)
            or under(path, self.log_dir)
            or os.path.normcase(path) in self.settings_files
            or any(under(path, root) for root in self.protected_dirs)
        )

    def log(self, data: dict, rule: str, decision: str, excerpt: str) -> None:
        try:
            if not os.path.isdir(self.coord):
                return
            os.makedirs(self.log_dir, exist_ok=True)
            now = dt.datetime.now().astimezone()
            row = {
                "time": now.isoformat(timespec="seconds"),
                "rule": rule,
                "decision": decision,
                "tool": str(data.get("tool_name", ""))[:120],
                "cwd": str(data.get("cwd", ""))[:300],
                "excerpt": redact(excerpt[:2000])[:EXCERPT_LIMIT],
                "agent_type": data.get("agent_type"),
                "session_id": data.get("session_id"),
            }
            name = os.path.join(self.log_dir, now.strftime("%Y%m%d") + ".jsonl")
            with open(name, "a", encoding="utf-8", newline="\n") as stream:
                stream.write(json.dumps(row) + "\n")
        except (OSError, TypeError, ValueError):
            pass  # a ledger that cannot be written must not change the decision

    def desk_identified(self) -> bool:
        """True once a build from a session identified as the build desk is in the log."""
        try:
            names = sorted(os.listdir(self.log_dir), reverse=True)
        except OSError:
            return False
        for name in names:
            if not name.endswith(".jsonl"):
                continue
            try:
                with open(os.path.join(self.log_dir, name), encoding="utf-8", errors="replace") as stream:
                    for line in stream:
                        if '"allow-desk"' not in line:
                            continue
                        try:
                            row = json.loads(line)
                        except ValueError:
                            continue
                        if row.get("rule") == "build-release" and row.get("decision") == "allow-desk":
                            return True
            except OSError:
                continue
        return False

    def build_state(self) -> tuple[str, dt.datetime | None]:
        deadline = parse_time(self.config["enforce_after"])
        if deadline is None:
            return "no-date", None
        if dt.datetime.now(dt.timezone.utc) < deadline:
            return "window", deadline
        return ("blocking" if self.desk_identified() else "no-proof"), deadline

    def claims(self, branch: str) -> list[str]:
        folder = os.path.join(self.coord, "claims")
        found = []
        try:
            names = sorted(os.listdir(folder))
        except OSError:
            return found
        for name in names:
            if not name.endswith(".json"):
                continue
            try:
                with open(os.path.join(folder, name), encoding="utf-8-sig") as stream:
                    claim = json.load(stream)
                if claim.get("status") != "active" or claim.get("branch") != branch:
                    continue
            except (OSError, ValueError, AttributeError):
                continue
            expires = parse_time(claim.get("expires"))
            state = "EXPIRED" if expires and expires < dt.datetime.now(dt.timezone.utc) else "active, expires"
            found.append(f"{name[:-5]} ({state} {claim.get('expires')})")
        return found


# ---------------------------------------------------------------- shell command reading


def strip_embedded(text: str, shell: str) -> str:
    """Drop here-strings and heredoc bodies: they are data, not commands."""
    if shell == "ps":
        text = re.sub(r"(?ms)@(['\"])[ \t]*\r?\n.*?^\1@", " HERESTRING ", text)
        return re.sub(r"(?s)<#.*?#>", " ", text)
    kept: list[str] = []
    waiting: list[str] = []
    for line in text.split("\n"):
        if waiting:
            if line.strip() == waiting[0]:
                waiting.pop(0)
            continue
        kept.append(line)
        waiting = re.findall(r"(?<!<)<<(?!<)-?[ \t]*[\\'\"]?([A-Za-z_]\w*)", line)
    return "\n".join(kept)


def lex(text: str, shell: str) -> list[tuple[str, str]]:
    """Words ('w') and operators ('op') of a Bash or PowerShell command line, quotes removed."""
    ps = shell == "ps"
    tokens: list[tuple[str, str]] = []
    buffer: list[str] = []
    braces: list[bool] = []
    started = False
    index, length = 0, len(text)

    def flush() -> None:
        nonlocal started
        if started:
            tokens.append(("w", "".join(buffer)))
        buffer.clear()
        started = False

    def operator(value: str) -> None:
        flush()
        tokens.append(("op", value))

    while index < length:
        char = text[index]
        following = text[index + 1:index + 2]
        if char == "'":
            started = True
            index += 1
            while index < length:
                if text[index] == "'":
                    if ps and text[index + 1:index + 2] == "'":
                        buffer.append("'")
                        index += 2
                        continue
                    break
                buffer.append(text[index])
                index += 1
            index += 1
            continue
        if char == '"':
            started = True
            index += 1
            while index < length:
                inner, after = text[index], text[index + 1:index + 2]
                if inner == '"':
                    if ps and after == '"':
                        buffer.append('"')
                        index += 2
                        continue
                    break
                if after and ((ps and inner == "`") or (not ps and inner == "\\" and after in '"\\$`')):
                    buffer.append(after)
                    index += 2
                    continue
                buffer.append(inner)
                index += 1
            index += 1
            continue
        if ps and char == "`":
            if following in ("\r", "\n"):
                index += 3 if text[index + 1:index + 3] == "\r\n" else 2
                continue
            started = True
            buffer.append(following)
            index += 2
            continue
        if not ps and char == "\\":
            if following == "\n":
                index += 2
                continue
            started = True
            if following and following in " \t'\";&|()<>`#\\":
                buffer.append(following)
                index += 2
            else:
                buffer.append(char)  # keep Windows paths written without quotes
                index += 1
            continue
        if char in " \t\r":
            flush()
        elif char == "\n" or (char == "`" and not ps):
            operator(";")
        elif char == "#" and not started:
            end = text.find("\n", index)
            index = length if end < 0 else end
            continue
        elif char in ";()":
            operator(char)
        elif char in "&|":
            if char == "&" and following == ">":
                flush()
            elif following == char:
                operator(char + char)
                index += 1
            else:
                operator(char)
        elif char == ">":
            if started and re.fullmatch(r"\d|\*", "".join(buffer)):
                buffer.clear()
                started = False
            flush()
            index += 2 if following == ">" else 1
            merged = re.match(r"&(\d|-)", text[index:index + 2])
            if merged:
                index += 2
            else:
                tokens.append(("op", ">"))
            continue
        elif char == "<":
            flush()
            while index < length and text[index] == "<":
                index += 1
            tokens.append(("op", "<"))
            continue
        elif char == "{" and not started:
            braces.append(True)
            operator(char)
        elif char == "}" and braces and braces.pop():
            operator(char)
        else:
            if char == "{":
                braces.append(False)
            started = True
            buffer.append(char)
        index += 1
    flush()
    return tokens


def command_name(word: str) -> str:
    name = re.split(r"[\\/]", word)[-1].lower()
    name = re.sub(r"\.(exe|cmd|bat|ps1)$", "", name)
    return name if name.startswith("@") else name.partition("@")[0]


def option_values(args: list[str], *names: str) -> list[str]:
    values = []
    for index, arg in enumerate(args):
        for name in names:
            if arg == name and index + 1 < len(args):
                values.append(args[index + 1])
            elif arg.startswith(name + "="):
                values.append(arg[len(name) + 1:])
            elif len(name) == 2 and arg.startswith(name) and len(arg) > 2:
                values.append(arg[2:])
    return values


def changes_primary(sub: str, rest: list[str], where: str | None, ff_only: bool, home: str) -> bool:
    """Would `git <sub> <rest>` change the branch or the content of the checkout it runs in?"""
    before = rest[:rest.index("--")] if "--" in rest else rest
    flags = {arg.partition("=")[0] for arg in before if arg.startswith("-")}
    words = [arg for arg in before if not arg.startswith("-")]

    def short(letter: str) -> bool:
        return any(re.fullmatch(r"-[A-Za-z]+", arg) and letter in arg for arg in before)

    if flags & {"--help", "-h"}:
        return False
    if sub == "commit":
        return "--dry-run" not in flags
    if sub == "switch":
        if flags & {"-c", "-C", "--create", "--force-create", "--orphan", "-d", "--detach", "-f", "--force", "-"}:
            return True
        return bool(words) and words != [MAIN_BRANCH]
    if sub == "checkout":
        if flags & {"-b", "-B", "--orphan", "--detach", "-p", "--patch", "-f", "--force", "-"} or "--" in rest:
            return True
        return bool(words) and words not in ([MAIN_BRANCH], ["HEAD"])
    if sub == "rebase":
        return not flags & {"--abort", "--quit", "--show-current-patch"}
    if sub == "merge":
        return not flags & {"--abort", "--quit", "--ff-only"}
    if sub in ("am", "cherry-pick", "revert"):
        return not flags & {"--abort", "--quit", "--show-current-patch"}
    if sub == "apply":
        return "--apply" in flags or not flags & {"--check", "--stat", "--numstat", "--summary"}
    if sub == "stash":
        action = "push" if not rest or rest[0].startswith("-") else rest[0]  # bare `git stash` empties the checkout
        return action in ("push", "save", "pop", "apply", "branch")
    if sub == "pull":
        return "--ff-only" not in flags and not ff_only
    if sub == "reset":
        if flags & {"--hard", "--merge", "--keep", "--soft"}:
            return True
        if "--" in rest or not words or words[0] == "HEAD":
            return False
        target = resolve(words[0], where, home, shell=True)
        return not (target and os.path.exists(target))  # a revision moves the branch, a path only unstages
    if sub == "restore":
        return not flags & {"--staged", "-S"} or bool(flags & {"--worktree", "-W"})
    if sub == "clean":
        if "--dry-run" in flags or short("n"):
            return False
        return "--force" in flags or short("f")
    if sub in ("rm", "mv"):
        return not ("--dry-run" in flags or short("n"))
    if sub == "update-ref":
        return any(word in ("HEAD", "refs/heads/" + MAIN_BRANCH) for word in words)
    if sub == "symbolic-ref":
        return len(words) > 1
    if sub == "bisect":
        return bool(words) and words[0] not in ("log", "view", "visualize", "terms")
    return sub in ("filter-branch", "filter-repo")


def python_script(args: list[str]) -> str:
    """The script or module a `python ...` command line runs ("" for -c or none)."""
    index = 0
    while index < len(args):
        arg = args[index]
        if arg == "-c":
            return ""
        if arg == "-m":
            return args[index + 1].replace(".", "/") + ".py" if index + 1 < len(args) else ""
        if arg in ("-W", "-X"):
            index += 2
        elif arg.startswith("-"):
            index += 1
        else:
            return arg
    return ""


def tauri_build(args: list[str]) -> bool:
    sub = next((arg for arg in args if not arg.startswith("-")), None)
    if {"--help", "-h"} & set(args):
        return False
    if sub in ("build", "bundle"):
        return not {"--debug", "-d"} & set(args)
    return sub == "dev" and "--release" in args


class Analysis:
    """Follows a command line statement by statement, keeping track of the directory it runs in."""

    VALUE_PARAMS = {
        "-path", "-literalpath", "-filepath", "-destination", "-name", "-value", "-itemtype",
        "-encoding", "-filter", "-include", "-exclude", "-outfile", "-type",
    }

    def __init__(self, guard: Guard, cwd: str | None, session_in_scope: bool):
        self.guard = guard
        self.cwd = cwd
        self.session_in_scope = session_in_scope
        self.stack: list[str | None] = []
        self.pushed: list[str | None] = []
        self.primary_hit: str | None = None
        self.protected_hit: str | None = None
        self.build_hit = False

    def path(self, text: str, base: str | None = None) -> str | None:
        return resolve(text, base if base is not None else self.cwd, self.guard.home, shell=True)

    def script(self, text: str, shell: str, depth: int = 0) -> None:
        if depth > MAX_DEPTH:
            return
        words: list[str] = []
        redirects: list[str] = []
        pending = ""
        for kind, value in lex(strip_embedded(text, shell), shell) + [("op", ";")]:
            if kind == "w":
                if pending == ">":
                    redirects.append(value)
                elif pending != "<":
                    words.append(value)
                pending = ""
            elif value in ("<", ">"):
                pending = value
            else:
                self.statement(words, redirects, depth)
                words, redirects, pending = [], [], ""
                if value == "(":
                    self.stack.append(self.cwd)
                elif value == ")" and self.stack:
                    self.cwd = self.stack.pop()

    def statement(self, words: list[str], redirects: list[str], depth: int) -> None:
        for target in redirects:
            self.write_target(target)
        index = 0
        skip = {"!", "if", "then", "else", "elif", "do", "while", "until", ".", "command", "builtin",
                "exec", "time", "nohup", "sudo", "env", "xargs"}
        while index < len(words):
            word = words[index]
            if word.lower() in skip or re.match(r"[A-Za-z_]\w*=", word) or (word.startswith("$") and "=" in word):
                index += 1
            elif word.startswith("$") and index + 1 < len(words) and words[index + 1].startswith(("=", "+=")):
                index += 2
            else:
                break
        if index >= len(words):
            return
        name, args = command_name(words[index]), words[index + 1:]
        lowered = [arg.lower() for arg in args]

        if name in ("cd", "chdir", "pushd", "set-location", "sl", "push-location"):
            operands = [arg for arg in args if arg == "-" or (not arg.startswith("-") and arg.lower() != "/d")]
            if name in ("pushd", "push-location"):
                self.pushed.append(self.cwd)
            if not operands:
                self.cwd = self.guard.home
            else:
                self.cwd = None if operands[0] == "-" else self.path(operands[0])
        elif name in ("popd", "pop-location"):
            if self.pushed:
                self.cwd = self.pushed.pop()
        elif name in ("bash", "sh", "zsh"):
            for position, arg in enumerate(args[:-1]):
                if re.fullmatch(r"-\w*c", arg):
                    self.script(args[position + 1], "bash", depth + 1)
                    break
        elif name in ("powershell", "pwsh", "cmd"):
            switches = ("/c", "/k", "//c") if name == "cmd" else ("-c", "-command", "-com", "/c")
            for position, arg in enumerate(lowered):
                if arg in switches:
                    self.script(" ".join(args[position + 1:]), "ps", depth + 1)
                    break
        elif name in ("start-process", "saps"):
            program, rest, mode = None, [], ""
            for arg in args:
                if arg.lower() in ("-filepath", "-argumentlist", "-args", "-workingdirectory"):
                    mode = arg.lower()
                elif arg.startswith("-"):
                    mode = ""
                elif mode == "-filepath" or (program is None and not mode):
                    program, mode = arg, ""
                elif mode != "-workingdirectory":
                    rest.append(arg)
            if program and depth < MAX_DEPTH:
                self.statement([program] + " ".join(rest).replace(",", " ").split(), [], depth + 1)
        elif name == "git":
            self.git(args)
        elif name == "gh":
            if args[:2] == ["pr", "checkout"] and self.cwd and self.guard.in_primary_checkout(self.cwd):
                self.primary_hit = "gh pr checkout"
        self.build(name, args)
        self.writes(name, args)

    def git(self, args: list[str]) -> None:
        where, git_dir, ff_only, index = self.cwd, None, False, 0
        with_value = ("--git-dir", "--work-tree", "--namespace", "--super-prefix", "--config-env")
        while index < len(args) and args[index].startswith("-"):
            option, value, step = args[index], None, 1
            if option in ("-C", "-c") + with_value and index + 1 < len(args):
                value, step = args[index + 1], 2
            elif "=" in option:
                option, _, value = option.partition("=")
            if value is not None:
                if option == "-C":
                    where = self.path(value, where)
                elif option == "--work-tree":
                    where = self.path(value, where)
                elif option == "--git-dir":
                    git_dir = self.path(value, where)
                elif option == "-c" and value.lower() == "pull.ff=only":
                    ff_only = True
            index += step
        if index >= len(args):
            return
        sub, rest = args[index], args[index + 1:]
        if not changes_primary(sub, rest, where, ff_only, self.guard.home):
            return
        if git_dir is not None:
            primary = same(git_dir, self.guard.primary_git)
        else:
            primary = where is not None and self.guard.in_primary_checkout(where)
        if primary:
            self.primary_hit = f"git {sub}"

    def build(self, name: str, args: list[str]) -> None:
        """Recognise a command that produces a release-profile or bundled desktop exe."""
        where, hit = self.cwd, False
        if name == "cargo":
            hit, where = self.cargo(args)
        elif name in ("tauri", "cargo-tauri"):
            hit = tauri_build(args[1:] if args[:1] == ["tauri"] else args)
        elif name in ("pnpm", "npm", "npx", "yarn", "bun", "bunx", "pnpx", "corepack", "node"):
            for position, arg in enumerate(args):
                if command_name(arg) in ("tauri", "tauri.js") or arg.startswith("@tauri-apps/cli"):
                    hit = tauri_build(args[position + 1:])
                    for folder in option_values(args[:position], "-C", "--dir", "--prefix"):
                        where = self.path(folder, where)
                    break
        elif re.fullmatch(r"python[\d.]*|py|build_candidate\.py", name):
            script = name == "build_candidate.py" or command_name(python_script(args)) == "build_candidate.py"
            hit = script and not {"--dry-run", "--help", "-h"} & set(args)
        if hit and (self.guard.in_scope(where) if where else self.session_in_scope):
            self.build_hit = True

    def cargo(self, args: list[str]) -> tuple[bool, str | None]:
        where, index = self.cwd, 0
        while index < len(args) and args[index].startswith(("-", "+")):
            if args[index] in ("-C", "--config", "-Z", "--color") and index + 1 < len(args):
                if args[index] == "-C":
                    where = self.path(args[index + 1], where)
                index += 2
            else:
                index += 1
        if index >= len(args):
            return False, where
        sub, rest = args[index], args[index + 1:]
        if sub == "tauri":
            return tauri_build(rest), where
        if sub not in ("build", "b", "run", "r", "rustc", "install"):
            return False, where
        own = rest[:rest.index("--")] if "--" in rest else rest
        profile = option_values(own, "--profile")
        if sub == "install":
            desktop = any("src-tauri" in arg or "kohbor-desktop" in arg for arg in own)
            return desktop and "--debug" not in own and "dev" not in profile, where
        if not ({"--release", "-r"} & set(own) or "release" in profile):
            return False, where
        for manifest in option_values(own, "--manifest-path"):
            full = self.path(manifest, where)
            where = os.path.dirname(full) if full else where
        packages = option_values(own, "-p", "--package")
        whole = bool({"--workspace", "--all"} & set(own))
        if packages and not whole:
            if not any(re.search(r"kohbor[-_]desktop|\*", package) for package in packages):
                return False, where
        elif not whole and where:
            info = git_info(where)
            if info and os.path.relpath(where, info[0]).split(os.sep)[0] == "crates":
                return False, where  # a library or tool crate, not the desktop app
        bins = option_values(own, "--bin")
        if bins:
            return any(binary.startswith("kohbor-desktop") for binary in bins), where
        only_others = {"--lib", "--example", "--examples", "--test", "--tests", "--bench", "--benches"}
        return not only_others & {arg.partition("=")[0] for arg in own}, where

    def write_target(self, text: str) -> None:
        path = self.path(text)
        if path and self.guard.protected(path) and (self.session_in_scope or self.guard.in_scope(path)):
            self.protected_hit = path

    def writes(self, name: str, args: list[str]) -> None:
        """The usual file-writing commands, checked against the protected paths only."""
        named: dict[str, str] = {}
        plain: list[str] = []
        index = 0
        while index < len(args):
            arg = args[index]
            if arg.lower() in self.VALUE_PARAMS and index + 1 < len(args):
                named[arg.lower()] = args[index + 1]
                index += 2
                continue
            if not arg.startswith("-"):
                plain.append(arg)
            index += 1
        paths = [named[key] for key in ("-path", "-literalpath", "-filepath") if key in named]
        destination = [named["-destination"]] if "-destination" in named else []
        targets: list[str] = []
        if name in ("rm", "del", "erase", "rmdir", "rd", "ri", "remove-item", "touch", "mkdir", "md", "tee",
                    "tee-object", "truncate", "unlink", "shred"):
            targets = plain + paths
        elif name in ("mv", "move", "move-item", "mi", "ren", "rename-item", "rni"):
            targets = plain + paths + destination
        elif name in ("cp", "copy", "copy-item", "cpi", "xcopy", "install", "ln"):
            targets = destination or (plain[-1:] if len(plain) + len(paths) > 1 else [])
        elif name == "robocopy":
            targets = plain[1:2]
        elif name in ("set-content", "sc", "add-content", "ac", "out-file", "new-item", "ni", "clear-content",
                      "clc", "export-csv"):
            targets = paths or plain[:1]
            if "-name" in named:
                targets = [os.path.join(targets[0] if targets else ".", named["-name"])]
        elif name in ("sed", "perl") and any(re.match(r"-[a-z]*i", arg) for arg in args):
            targets = plain
        elif name == "dd":
            targets = [arg[3:] for arg in args if arg.startswith("of=")]
        if "-outfile" in named:
            targets.append(named["-outfile"])
        if name in ("curl", "wget"):
            targets += option_values(args, "-o", "--output")
        for target in targets:
            self.write_target(target)


# ---------------------------------------------------------------- decisions


def command_of(tool: str, tool_input: dict, cwd: str | None, guard: Guard) -> tuple[str, str, str | None] | None:
    """(command line, shell, start directory) for the tools that run one."""
    key, shell, start = "command", "ps", cwd
    if tool in ("Bash", "Monitor"):
        shell = "bash"
    elif tool == "PowerShell":
        pass
    elif tool == "mcp__terminal__run_in_terminal":
        if tool_input.get("cwd"):
            start = resolve(tool_input.get("cwd"), cwd, guard.home)
        elif tool_input.get("tab_id"):
            start = None  # an earlier command may have moved that shell
    elif tool.startswith("mcp__") and tool.endswith(("__start_process", "__interact_with_process")):
        start = None  # it runs in the server's directory, not the session's
        if tool.endswith("__interact_with_process"):
            key = "input"
    else:
        return None
    command = tool_input.get(key)
    return (command, shell, start) if isinstance(command, str) else None


def file_targets(tool_input: dict) -> list[str]:
    keys = ["file_path", "notebook_path", "path", "source", "destination", "outputPath"]
    if tool_input.get("outputPath"):
        keys.remove("path")  # write_pdf reads `path` and writes `outputPath`
    return [tool_input[key] for key in keys if isinstance(tool_input.get(key), str)]


def deny(guard: Guard, data: dict, rule: str, detail: str, excerpt: str) -> str:
    guard.log(data, rule, "deny", excerpt)
    reason = DENY_TEXT[rule].format(primary=guard.primary, detail=detail)
    return json.dumps(
        {
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": f"Kohbor guard [{rule}]: {reason}",
            }
        }
    )


def agent_call_problem(guard: Guard, tool_input: dict) -> str:
    """Why this subagent call may not run ("" = allowed). Only the call's own fields are read."""
    kind = str(tool_input.get("subagent_type") or "")
    model = str(tool_input.get("model") or "").strip().lower()
    if kind == "fork":
        return "a fork keeps the caller's model; write a brief and name another subagent_type and a model"
    if any(top in model for top in TOP_MODELS):
        for task in TASK_ID.findall(str(tool_input.get("prompt") or "")):
            if os.path.isfile(os.path.join(guard.coord, "approvals", "top", task + ".md")):
                return ""
        return (
            f"model {model} is a top model: the owner approves it per task. Name the task id (T-yymmdd-xxxx) in "
            "the prompt after approvals/top/<task id>.md in the ledger holds the owner's words"
        )
    if WORK_MODEL.fullmatch(model) or (not model and kind in MODEL_IN_DEFINITION):
        return ""
    return "a subagent call without a named model inherits this session's model; pass model: haiku or sonnet"


def evaluate(guard: Guard, data: dict) -> str:
    """The PreToolUse decision: a deny document, or "" to leave the call to the normal permission flow."""
    tool = str(data.get("tool_name") or "")
    tool_input = data.get("tool_input") if isinstance(data.get("tool_input"), dict) else {}
    cwd = resolve(data.get("cwd"), None, guard.home)
    in_scope = cwd is not None and guard.in_scope(cwd)
    if tool in AGENT_TOOLS:
        problem = agent_call_problem(guard, tool_input) if in_scope and not guard.off() else ""
        excerpt = f"subagent_type={tool_input.get('subagent_type')} model={tool_input.get('model')}"
        return deny(guard, data, "agent-model", problem, excerpt) if problem else ""
    shell_call = command_of(tool, tool_input, cwd, guard)

    if shell_call is None:
        paths = [resolve(text, cwd, guard.home) for text in file_targets(tool_input)]
        paths = [path for path in paths if path and (in_scope or guard.in_scope(path))]
        if not paths or guard.off():
            return ""
        for path in paths:
            if guard.protected(path):
                return deny(guard, data, "protected-path", path, path)
        for path in paths:
            if guard.primary_file(path):
                return deny(guard, data, "primary-checkout", path, path)
        return ""

    command, shell, start = shell_call
    lowered = command.lower()
    if not in_scope and not any(mark in lowered for mark in guard.marks):
        if start is None or start == cwd or not guard.in_scope(start):
            return ""
    if guard.off():
        return ""
    found = Analysis(guard, start, in_scope)
    found.script(command, shell)
    if found.protected_hit:
        return deny(guard, data, "protected-path", found.protected_hit, command)
    if found.primary_hit:
        return deny(guard, data, "primary-checkout", found.primary_hit, command)
    if found.build_hit:
        if data.get("agent_type") == BUILD_DESK and not data.get("agent_id"):
            guard.log(data, "build-release", "allow-desk", command)
        elif guard.build_state()[0] == "blocking":
            return deny(guard, data, "build-release", "", command)
        else:
            guard.log(data, "build-release", "log-only", command)
    return ""


def session_start(guard: Guard, data: dict) -> str:
    cwd = resolve(data.get("cwd"), None, guard.home)
    if cwd is None or not guard.in_scope(cwd):
        return ""
    lines = ["Kohbor workflow guard v0 (local rules for Claude sessions; docs/delivery/AGENT-WORKFLOW.md section 11)"]
    info = git_info(cwd)
    if info:
        top, git_dir, _ = info
        primary = same(git_dir, guard.primary_git)
        kind = "PRIMARY checkout: sessions do not write, commit or switch here" if primary else "worktree"
        try:
            with open(os.path.join(git_dir, "HEAD"), encoding="utf-8", errors="replace") as stream:
                head = stream.read(512).strip()
        except OSError:
            head = ""
        branch = head.partition("refs/heads/")[2]
        lines.append(f"- checkout: {top} ({kind})")
        lines.append(f"- branch: {branch or 'detached ' + head[:12]}")
        claims = guard.claims(branch) if branch else []
        lines.append("- claim: " + (", ".join(claims) or "no active claim for this branch; open one before writing"))
    else:
        lines.append(f"- checkout: {cwd} (not a git checkout)")
    if guard.off():
        lines.append(f"- guard: OFF ({guard.off_file} exists): nothing is blocked or logged")
    else:
        lines.append("- guard: ON")
    state, deadline = guard.build_state()
    stamp = deadline.isoformat(timespec="minutes") if deadline else ""
    lines.append(
        "- test-build rule: "
        + {
            "no-date": "log-only (no enforcement date is configured)",
            "window": f"log-only until {stamp}; after that release/bundled builds are for {BUILD_DESK} only",
            "blocking": f"BLOCKING: release/bundled builds only from the {BUILD_DESK} session",
            "no-proof": f"log-only: {stamp} has passed but no build from {BUILD_DESK} is recorded, so it does NOT "
            "block",
        }[state]
    )
    if data.get("agent_type") == BUILD_DESK:
        lines.append(f"- this session is the build desk (agent_type {BUILD_DESK})")
    if guard.config.get("broken"):
        lines.append("- WARNING: the guard's config file cannot be read; defaults are in use")
    return json.dumps(
        {"hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": "\n".join(lines)}}
    )


# Used only when the guard itself fails.
DANGEROUS_GIT = (
    r"(?i)\bgit\b[^\n;|&]*?\s(push\b[^\n;|&]*?\s(--force(-with-lease)?\b|-f\b)|rebase\b|reset\b[^\n;|&]*?--hard|"
    r"commit\b[^\n;|&]*?--amend|filter-branch|filter-repo|update-ref)"
)
PROTECTED_NAME = r"(GUARD-OFF|guard-log|Program Files[\\/]+ClaudeCode|\.claude[\\/]+settings(\.local)?\.json)"
DANGEROUS_WRITE = (
    r"(?i)(>|\b(rm|del|remove-item|ri|mv|move-item|cp|copy-item|set-content|add-content|out-file|new-item|ni|tee|"
    r"touch|sed)\b)[^\n]*" + PROTECTED_NAME
)


def fail_safe(raw: bytes, guard: Guard | None, error: Exception, subcommand: str) -> str:
    """After an internal error: deny the short dangerous list, allow the rest, and record the error."""
    try:
        data = json.loads(raw.decode("utf-8-sig"))
        tool_input = data.get("tool_input") or {}
        command = str(tool_input.get("command") or tool_input.get("input") or "")
        paths = [text.replace("\\", "/") for text in file_targets(tool_input)]
        marks = guard.marks if guard else ["kohbor", "cargo-lanes"]
        seen = " ".join([str(data.get("cwd", "")), command] + paths).lower()
        if not any(mark in seen for mark in marks) or (guard and guard.off()):
            return ""
        guard = guard or Guard(dict(DEFAULTS))
        detail = f"{type(error).__name__}: {error}"
        primary = guard.primary.replace("\\", "/").lower() + "/"
        dangerous = bool(re.search(DANGEROUS_GIT, command) or re.search(DANGEROUS_WRITE, command)) or any(
            re.search("(?i)" + PROTECTED_NAME, path)
            or (
                path.lower().startswith(primary)
                and "/.claude/worktrees/" not in path.lower()
                and not path.lower().endswith("/.claude/launch.json")
            )
            for path in paths
        )
        excerpt = f"{detail} | {command or ' '.join(paths)}"
        if dangerous and subcommand == "pretool":
            return deny(guard, data, "guard-error", "", excerpt)
        guard.log(data, "guard-error", "allow", excerpt)
    except Exception:  # nothing left to try: never break an unrelated session
        pass
    return ""


def run(argv: list[str], raw: bytes) -> str:
    subcommand = argv[0] if argv else ""
    guard = None
    try:
        if "--config" in argv:
            config_path = argv[argv.index("--config") + 1]
        else:
            config_path = os.path.join(os.path.dirname(os.path.abspath(__file__)), CONFIG_NAME)
        guard = Guard(load_config(config_path))
        data = json.loads(raw.decode("utf-8-sig"))
        if not isinstance(data, dict):
            return ""
        if subcommand == "pretool":
            return evaluate(guard, data)
        if subcommand == "session-start":
            return session_start(guard, data)
        return ""
    except Exception as error:  # a crashing hook would fail open silently
        return fail_safe(raw, guard, error, subcommand)


def main() -> int:
    output = run(sys.argv[1:], sys.stdin.buffer.read())
    if output:
        sys.stdout.write(output)
    return 0


if __name__ == "__main__":
    sys.exit(main())
