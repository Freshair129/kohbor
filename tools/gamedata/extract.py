"""E of ELT: copy the input files out of the installed game, unchanged, into ``<run>/raw`` with a hash manifest.

Read only: the game folder is opened with mode ``rb`` and nothing is written there. The install is located the same
way as ``apps/desktop/src-tauri/src/intake.rs::locate_game`` (HKCU\\Software\\Valve\\Steam SteamPath, then every
library in ``steamapps/libraryfolders.vdf``, then ``appmanifest_570.acf`` installdir with ``game/dota/cfg``).
"""

from __future__ import annotations

import hashlib
import json
import subprocess
import sys
import zlib
from datetime import datetime, timezone
from pathlib import Path

from vpk import Vpk

FETCHER = "kohbor-gamedata-extract 1"
PAK = "game/dota/pak01_dir.vpk"
MAP_VPK = "game/dota/maps/dota.vpk"
STEAM_INF = "game/dota/steam.inf"

PAK_FILES = [
    "scripts/npc/npc_units.txt",
    "scripts/npc/npc_abilities.txt",
    "scripts/npc/npc_ability_ids.txt",
    "scripts/npc/items.txt",
    "resource/localization/abilities_thai.txt",
    "resource/localization/dota_thai.txt",
    "resource/localization/abilities_english.txt",
    "resource/localization/dota_english.txt",
]
HERO_SCRIPTS = "scripts/npc/heroes"  # AbilityDefinitions of abilities some neutrals share with heroes
MAP_FILES = ["maps/dota/entities/default_ents.vents_c"]
PORTRAIT_FOLDERS = {
    "selection": "panorama/images/heroes/selection/",
    "landscape": "panorama/images/heroes/",
    "icon": "panorama/images/heroes/icons/",
}


RAW_DIRS = {"install": "install", PAK: "pak01", MAP_VPK: "map"}  # short folder per container (Windows path length)


class ExtractError(RuntimeError):
    pass


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> tuple[str, int]:
    h = hashlib.sha256()
    size = 0
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
            size += len(chunk)
    return h.hexdigest(), size


def _steam_path() -> Path | None:
    if sys.platform != "win32":
        return None
    import winreg

    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Valve\Steam") as key:
            return Path(winreg.QueryValueEx(key, "SteamPath")[0])
    except OSError:
        return None


def find_game(libraries: list[Path]) -> Path | None:
    for lib in libraries:
        if not lib.is_absolute():
            continue
        try:
            text = (lib / "steamapps/appmanifest_570.acf").read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        installdir = None
        for line in text.splitlines():
            line = line.strip()
            if line.startswith('"installdir"'):
                installdir = line[len('"installdir"'):].strip().strip('"')
                break
        if not installdir or "/" in installdir or "\\" in installdir or installdir in (".", ".."):
            continue
        game = lib / "steamapps/common" / installdir
        if (game / "game/dota/cfg").is_dir():
            return game.resolve()
    return None


def locate_game() -> Path | None:
    steam = _steam_path()
    if steam is None:
        return None
    libs = [steam]
    try:
        for line in (steam / "steamapps/libraryfolders.vdf").read_text(encoding="utf-8", errors="replace").splitlines():
            line = line.strip()
            if line.startswith('"path"'):
                value = line[len('"path"'):].strip().strip('"').replace("\\\\", "\\")
                if value:
                    libs.append(Path(value))
    except OSError:
        pass
    return find_game(libs)


def dota_running() -> bool:
    if sys.platform != "win32":
        return False
    out = subprocess.run(["tasklist", "/FI", "IMAGENAME eq dota2.exe", "/NH"], capture_output=True, text=True)
    return "dota2.exe" in out.stdout.lower()


def parse_steam_inf(text: str) -> dict:
    out = {}
    for line in text.splitlines():
        if "=" in line:
            key, value = line.split("=", 1)
            out[key.strip()] = value.strip()
    return out


def portrait_paths(vpk: Vpk, unit_names: list[str]) -> list[tuple[str, str, str]]:
    found = []
    for unit in unit_names:
        for kind, folder in PORTRAIT_FOLDERS.items():
            path = f"{folder}{unit}_png.vtex_c"
            if vpk.find(path) is not None:
                found.append((unit, kind, path))
    return found


def extract(game: Path, raw_dir: Path, unit_names_for_portraits) -> dict:
    """Copy inputs into raw_dir. ``unit_names_for_portraits`` is called with the parsed npc_units text to pick units."""
    if dota_running():
        raise ExtractError("Dota 2 is running; stop and retry when it is closed")
    raw_dir.mkdir(parents=True, exist_ok=False)
    now = datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")
    files: list[dict] = []

    def store(container: str, path: str, data: bytes, crc: int | None) -> None:
        target = raw_dir / RAW_DIRS[container] / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        row = {"source": "valve.install", "container": container, "path": path, "sha256": sha256(data),
               "bytes": len(data), "fetched_at": now, "fetcher": FETCHER}
        if crc is not None:
            row["vpk_crc32"] = f"{crc:08x}"
        files.append(row)

    steam_inf = (game / STEAM_INF).read_bytes()
    store("install", STEAM_INF, steam_inf, None)
    info = parse_steam_inf(steam_inf.decode("utf-8", errors="replace"))
    try:
        build = int(info.get("ClientVersion", ""))
    except ValueError as exc:
        raise ExtractError("steam.inf has no ClientVersion") from exc

    containers = []
    for rel in (PAK, MAP_VPK):
        digest, size = sha256_file(game / rel)
        containers.append({"path": rel, "sha256": digest, "bytes": size, "role": "vpk_directory"})

    pak = Vpk(game / PAK)
    for path in PAK_FILES:
        entry = pak.find(path)
        if entry is None:
            raise ExtractError(f"{path} is not in {PAK}")
        store(PAK, path, pak.read(entry), entry.crc)
    for entry in pak.list_prefix(HERO_SCRIPTS, "txt"):
        store(PAK, entry.path, pak.read(entry), entry.crc)
    mp = Vpk(game / MAP_VPK)
    for path in MAP_FILES:
        entry = mp.find(path)
        if entry is None:
            raise ExtractError(f"{path} is not in {MAP_VPK}")
        store(MAP_VPK, path, mp.read(entry), entry.crc)

    units_text = (raw_dir / RAW_DIRS[PAK] / "scripts/npc/npc_units.txt").read_text(encoding="utf-8")
    portraits = []
    for unit, kind, path in portrait_paths(pak, unit_names_for_portraits(units_text)):
        entry = pak.find(path)
        store(PAK, path, pak.read(entry), entry.crc)
        portraits.append({"unit_name": unit, "kind": kind, "path": path})

    manifest = {"layer": "raw", "build": build, "steam_inf": info, "game_root": str(game), "extracted_at": now,
                "containers": containers, "files": files, "portraits": portraits}
    if dota_running():
        raise ExtractError("Dota 2 started during extraction; discard this run")
    (raw_dir / "manifest.json").write_text(json.dumps(manifest, indent=1, ensure_ascii=False), encoding="utf-8")
    return manifest


def raw_file(raw_dir: Path, container: str, path: str) -> bytes:
    return (raw_dir / RAW_DIRS[container] / path).read_bytes()


def verify_raw(raw_dir: Path) -> dict:
    """Re-hash every raw file against the manifest before a transform uses it."""
    manifest = json.loads((raw_dir / "manifest.json").read_text(encoding="utf-8"))
    for row in manifest["files"]:
        if sha256(raw_file(raw_dir, row["container"], row["path"])) != row["sha256"]:
            raise ExtractError(f"raw file changed since extraction: {row['path']}")
        crc = row.get("vpk_crc32")
        if crc and f"{zlib.crc32(raw_file(raw_dir, row['container'], row['path'])) & 0xFFFFFFFF:08x}" != crc:
            raise ExtractError(f"raw file CRC differs from the VPK entry: {row['path']}")
    return manifest
