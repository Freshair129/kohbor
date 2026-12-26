#!/usr/bin/env python3
"""JSON work of install-guard.ps1 (standard library only): managed-settings.json, the guard config, the self-test.

Windows PowerShell 5.1 reshapes JSON when it rewrites it, so the installer leaves all of it to this file.
Every write is: temporary file next to the target, parse it back, then one atomic replace.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile

MARKER = "kohbor_guard.py"
MATCHER = (
    r"^(Bash|PowerShell|Monitor|Edit|Write|NotebookEdit|Agent|Task|mcp__terminal__run_in_terminal|"  # Task: old name of Agent
    r"mcp__.+__(write_file|edit_file|edit_block|create_directory|move_file|write_pdf|start_process|"
    r"interact_with_process))$"
)
EVENTS = {"PreToolUse": (MATCHER, "pretool"), "SessionStart": (None, "session-start")}


class Refused(Exception):
    pass


def read_settings(path: str) -> dict:
    """{} for an absent or empty file; Refused for anything this installer must not rewrite."""
    try:
        with open(path, encoding="utf-8-sig") as stream:
            text = stream.read()
    except FileNotFoundError:
        return {}
    if not text.strip():
        return {}
    try:
        data = json.loads(text)
    except ValueError as error:
        raise Refused(f"{path} is not valid JSON ({error}); nothing was changed. Repair it first.") from error
    hooks = data.get("hooks", {}) if isinstance(data, dict) else None
    if not isinstance(hooks, dict) or not all(isinstance(groups, list) for groups in hooks.values()):
        raise Refused(f"{path} does not have the expected shape (object, hooks of lists); nothing was changed.")
    return data


def write_json(path: str, data: dict) -> None:
    temporary = f"{path}.tmp-{os.getpid()}"
    with open(temporary, "w", encoding="utf-8", newline="\n") as stream:
        json.dump(data, stream, indent=2)
        stream.write("\n")
    try:
        with open(temporary, encoding="utf-8") as stream:
            if json.load(stream) != data:
                raise Refused(f"{temporary} did not read back as written; {path} was not replaced")
        os.replace(temporary, path)
    finally:
        if os.path.exists(temporary):
            os.remove(temporary)


def backup(path: str) -> str | None:
    if not os.path.exists(path):
        return None
    stamp = dt.datetime.now().strftime("%Y%m%d-%H%M%S-%f")
    target = f"{path}.bak-{stamp}"
    shutil.copy2(path, target)
    return target


def without_ours(data: dict) -> dict:
    """A copy of the settings without this guard's handlers; other hooks and keys stay as they are."""
    result = json.loads(json.dumps(data))
    hooks = result.get("hooks", {})
    for event in list(hooks):
        groups = []
        for group in hooks[event]:
            handlers = group.get("hooks") if isinstance(group, dict) else None
            if isinstance(handlers, list):
                kept = [
                    handler
                    for handler in handlers
                    if MARKER not in json.dumps([handler.get("command"), handler.get("args")])
                ]
                if not kept and handlers:
                    continue
                group["hooks"] = kept
            groups.append(group)
        if groups:
            hooks[event] = groups
        else:
            del hooks[event]
    if "hooks" in result and not result["hooks"]:
        del result["hooks"]
    return result


def with_ours(data: dict, python: str, guard: str) -> dict:
    result = without_ours(data)
    hooks = result.setdefault("hooks", {})
    for event, (matcher, subcommand) in EVENTS.items():
        group: dict = {} if matcher is None else {"matcher": matcher}
        # Exec form (no shell). No onFailure: a missing interpreter must not block every project on the machine.
        group["hooks"] = [
            {"type": "command", "command": python, "args": ["-I", "-B", guard, subcommand], "timeout": 10}
        ]
        hooks.setdefault(event, []).append(group)
    return result


def command_merge(options: argparse.Namespace) -> None:
    data = read_settings(options.settings)
    saved = backup(options.settings)
    write_json(options.settings, with_ours(data, options.python, options.guard))
    print(f"wrote {options.settings}" + (f" (backup: {saved})" if saved else " (new file)"))


def command_remove(options: argparse.Namespace) -> None:
    data = read_settings(options.settings)
    if not os.path.exists(options.settings):
        print(f"{options.settings} is not there; nothing to remove")
        return
    saved = backup(options.settings)
    result = without_ours(data)
    if result:
        write_json(options.settings, result)
        print(f"removed the guard's hooks from {options.settings} (backup: {saved})")
    else:
        os.remove(options.settings)
        print(f"removed {options.settings}, which held only the guard (backup: {saved})")


def command_check(options: argparse.Namespace) -> None:
    read_settings(options.settings)


def command_config(options: argparse.Namespace) -> None:
    previous: dict = {}
    try:
        with open(options.previous or options.config, encoding="utf-8-sig") as stream:
            previous = json.load(stream)
    except (OSError, ValueError):
        pass
    enforce_after = previous.get("enforce_after") if isinstance(previous, dict) else None
    if options.reset_window or not enforce_after:
        deadline = dt.datetime.now().astimezone() + dt.timedelta(hours=options.hours)
        enforce_after = deadline.isoformat(timespec="seconds")
    with open(options.guard, "rb") as stream:
        digest = hashlib.sha256(stream.read()).hexdigest()
    write_json(
        options.config,
        {
            "primary": options.primary,
            "coord_dir": options.coord,
            "lanes_dir": options.lanes,
            "home_dir": options.home,
            "protected_dirs": [options.root],
            "install_dir": os.path.dirname(os.path.abspath(options.config)),
            "enforce_after": enforce_after,
            "guard_sha256": digest,
            "installed_at": dt.datetime.now().astimezone().isoformat(timespec="seconds"),
        },
    )
    print(f"test-build rule: log-only until {enforce_after}, then blocks once a build desk build is recorded")


def command_selftest(options: argparse.Namespace) -> None:
    """Run the copied guard on a throwaway layout; the real ledger and checkout are not touched."""
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as temporary:
        primary = os.path.join(temporary, "kohbor")
        for folder in (os.path.join(primary, ".git"), os.path.join(temporary, "coord"), os.path.join(temporary, "o")):
            os.makedirs(folder)
        with open(options.config, encoding="utf-8") as stream:
            config = json.load(stream)
        config.update(primary=primary, coord_dir=os.path.join(temporary, "coord"))
        test_config = os.path.join(temporary, "config.json")
        write_json(test_config, config)

        def call(subcommand: str, cwd: str, config_path: str, **payload: object) -> str:
            done = subprocess.run(
                [options.python, "-I", "-B", options.guard, subcommand, "--config", config_path],
                input=json.dumps({"cwd": cwd, **payload}).encode("utf-8"),
                capture_output=True,
                timeout=30,
            )
            if done.returncode != 0:
                raise Refused(f"self-test: the guard exited {done.returncode}: {done.stderr.decode(errors='replace')}")
            return done.stdout.decode("utf-8")

        write_call = {"tool_name": "Write", "tool_input": {"file_path": os.path.join(primary, "x"), "content": ""}}
        if '"deny"' not in call("pretool", primary, test_config, **write_call):
            raise Refused("self-test: a write into the primary checkout was not denied")
        other = os.path.join(temporary, "o")
        if call("pretool", other, test_config, tool_name="Bash", tool_input={"command": "git commit -m x"}):
            raise Refused("self-test: another project was not left alone")
        if "guard: ON" not in call("session-start", primary, test_config):
            raise Refused("self-test: session-start did not report")
    print("self-test: passed (deny in the primary checkout, silence elsewhere, session-start)")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    for name, function, arguments in (
        ("check", command_check, ["settings"]),
        ("merge", command_merge, ["settings", "python", "guard"]),
        ("remove", command_remove, ["settings"]),
        ("config", command_config, ["config", "guard", "root", "primary", "coord", "lanes", "home"]),
        ("selftest", command_selftest, ["python", "guard", "config"]),
    ):
        command = commands.add_parser(name)
        command.set_defaults(function=function)
        for argument in arguments:
            command.add_argument("--" + argument, required=True)
        if name == "config":
            command.add_argument("--previous", help="earlier config whose deadline is kept")
            command.add_argument("--hours", type=int, default=48)
            command.add_argument("--reset-window", action="store_true")
    options = parser.parse_args(argv)
    try:
        options.function(options)
    except (Refused, OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"refused: {error}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
