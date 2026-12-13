from __future__ import annotations

import asyncio
from pathlib import Path
from typing import Any

from ._binary import check_core_version, locate_pgn
from ._proc import DEFAULT_MAX_OUT, DEFAULT_TIMEOUT_S, scrubbed_env
from .client import _packet_bytes, _parse_json, _raise_for_exit
from .errors import RuntimeFailure
from .models import ExpandedRunPacket, SafetyResult, TokenReport, Verdict


class AsyncPidgin:
    """Asyncio subprocess wrapper around `pgn` (safe for LangGraph / async runtimes)."""

    def __init__(self, host: str | Path = ".", binary: str | Path | None = None) -> None:
        self.host = Path(host)
        self.binary = locate_pgn(binary)
        self.core_version, self.protocol_version = check_core_version(self.binary)

    async def _exec(
        self,
        args: list[str],
        *,
        stdin: bytes = b"",
        timeout: float = DEFAULT_TIMEOUT_S,
        max_out: int = DEFAULT_MAX_OUT,
    ) -> tuple[int, Any, str]:
        proc = await asyncio.create_subprocess_exec(
            str(self.binary),
            *args,
            stdin=asyncio.subprocess.PIPE,
            stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.PIPE,
            cwd=str(self.host),
            env=scrubbed_env(),
        )
        try:
            stdout_b, stderr_b = await asyncio.wait_for(proc.communicate(stdin), timeout=timeout)
        except TimeoutError as exc:
            proc.kill()
            raise RuntimeFailure(f"pgn timed out after {timeout}s", exit_code=5) from exc
        if len(stdout_b) > max_out:
            raise RuntimeFailure("pgn stdout exceeded max_out limit", exit_code=5)
        code = proc.returncode if proc.returncode is not None else -1
        stderr = stderr_b.decode("utf-8", errors="replace")
        data = _parse_json(stdout_b) if stdout_b.strip() else {}
        return code, data, stderr

    async def check_result(self, packet: str | Path) -> Verdict:
        code, data, stderr = await self._exec(
            ["check", "-", "--host", str(self.host), "--json"],
            stdin=_packet_bytes(packet),
        )
        safety = SafetyResult.from_mapping(data["safety"]) if "safety" in data else None
        errors = tuple(str(e) for e in data.get("errors", ()))
        return Verdict(ok=(code == 0), exit_code=code, errors=errors, safety=safety)

    async def check(self, packet: str | Path) -> SafetyResult:
        code, data, stderr = await self._exec(
            ["check", "-", "--host", str(self.host), "--json"],
            stdin=_packet_bytes(packet),
        )
        _raise_for_exit(code, stderr, data if isinstance(data, dict) else None)
        return SafetyResult.from_mapping(data["safety"])

    async def expand(self, packet: str | Path) -> ExpandedRunPacket:
        code, data, stderr = await self._exec(
            ["expand", "-", "--host", str(self.host), "--json"],
            stdin=_packet_bytes(packet),
        )
        _raise_for_exit(code, stderr, data if isinstance(data, dict) else None)
        return ExpandedRunPacket.from_mapping(data["packet"])

    async def measure(self, packet: str | Path) -> TokenReport:
        code, data, stderr = await self._exec(["measure", "-", "--json"], stdin=_packet_bytes(packet))
        _raise_for_exit(code, stderr, data if isinstance(data, dict) else None)
        return TokenReport.from_mapping(data)
