from __future__ import annotations

import json
import os
import shutil
import subprocess
from pathlib import Path

from .errors import IncompatibleCore, PidginError

SUPPORTED_CORE_RANGE = ">=0.2.0,<0.3.0"


def _parse_semver(ver: str) -> tuple[int, int, int]:
    parts = ver.strip().split("-")[0].split(".")
    if len(parts) < 3:
        raise IncompatibleCore(f"unparseable core version: {ver!r}")
    return (int(parts[0]), int(parts[1]), int(parts[2]))


def locate_pgn(binary: str | Path | None = None) -> Path:
    if binary is not None:
        p = Path(binary)
        if p.is_file():
            return p
        found = shutil.which(str(binary))
        if found:
            return Path(found)
        raise PidginError(f"pgn binary not found: {binary}")

    env_bin = os.environ.get("PGN_BIN")
    if env_bin:
        p = Path(env_bin)
        if p.is_file():
            return p

    which = shutil.which("pgn")
    if which:
        return Path(which)
    raise PidginError("pgn binary not found on PATH or PGN_BIN")


def check_core_version(pgn_path: Path) -> tuple[str, str]:
    proc = subprocess.run(
        [str(pgn_path), "version", "--json"],
        capture_output=True,
        text=True,
        timeout=5.0,
        check=False,
    )
    if proc.returncode != 0:
        raise IncompatibleCore(f"pgn version --json failed (exit {proc.returncode})")
    try:
        data = json.loads(proc.stdout)
    except json.JSONDecodeError as exc:
        raise IncompatibleCore(f"invalid version JSON from pgn: {exc}") from exc

    core_ver = str(data.get("core_version", ""))
    proto_ver = str(data.get("protocol_version", ""))
    major, minor, _ = _parse_semver(core_ver)
    if major != 0 or minor < 2 or minor >= 3:
        raise IncompatibleCore(
            f"pgn {core_ver} outside supported range {SUPPORTED_CORE_RANGE}"
        )
    return core_ver, proto_ver
