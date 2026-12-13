from __future__ import annotations

import os
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

from .errors import RuntimeFailure

_NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0) if sys.platform == "win32" else 0
DEFAULT_TIMEOUT_S = 10.0
DEFAULT_MAX_OUT = 10 * 1024 * 1024


@dataclass(frozen=True, slots=True)
class Completed:
    returncode: int
    stdout: bytes
    stderr: bytes


def scrubbed_env() -> dict[str, str]:
    keep = ("PATH", "PATHEXT", "SYSTEMROOT", "TEMP", "TMP", "HOME", "USERPROFILE", "PIDGIN_RECEIPT_KEY")
    return {k: v for k, v in os.environ.items() if k in keep}


def run_pgn(
    pgn_path: Path,
    args: list[str],
    *,
    stdin: bytes = b"",
    cwd: Path,
    timeout: float = DEFAULT_TIMEOUT_S,
    max_out: int = DEFAULT_MAX_OUT,
) -> Completed:
    try:
        proc = subprocess.run(
            [str(pgn_path), *args],
            input=stdin,
            cwd=cwd,
            timeout=timeout,
            capture_output=True,
            env=scrubbed_env(),
            creationflags=_NO_WINDOW,
            check=False,
        )
    except subprocess.TimeoutExpired as exc:
        raise RuntimeFailure(f"pgn timed out after {timeout}s", exit_code=5) from exc
    except OSError as exc:
        raise RuntimeFailure(f"failed to spawn pgn: {exc}", exit_code=5) from exc

    if len(proc.stdout) > max_out:
        raise RuntimeFailure("pgn stdout exceeded max_out limit", exit_code=5)
    return Completed(proc.returncode, proc.stdout, proc.stderr)
