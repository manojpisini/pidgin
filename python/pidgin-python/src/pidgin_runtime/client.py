from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from ._binary import check_core_version, locate_pgn
from ._proc import run_pgn
from .errors import (
    ConfigError,
    RuntimeFailure,
    SafetyBlocked,
    UnresolvedReference,
    ValidationFailed,
)
from .models import (
    ContextPlan,
    ExpandedRunPacket,
    ResolvedRef,
    SafetyResult,
    TokenReport,
    Verdict,
)


def _packet_bytes(packet: str | Path) -> bytes:
    if isinstance(packet, Path):
        return packet.read_bytes()
    # If it looks like a single-line file path that exists on disk, read it; otherwise treat as raw PGN text
    if "\n" not in packet and "@" not in packet and Path(packet).is_file():
        return Path(packet).read_bytes()
    return packet.encode("utf-8")


def _parse_json(stdout: bytes) -> Any:
    if not stdout.strip():
        return {}
    try:
        return json.loads(stdout.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise RuntimeFailure(f"invalid JSON from pgn: {exc}", exit_code=5) from exc


def _raise_for_exit(code: int, stderr: str, data: dict[str, Any] | None = None) -> None:
    if code == 0:
        return
    if code == 1:
        errs = tuple(str(e) for e in (data or {}).get("errors", ()))
        raise ValidationFailed(stderr.strip() or "validation failed", codes=errs, stderr=stderr)
    if code == 2:
        rules = tuple(str(r) for r in ((data or {}).get("safety") or {}).get("fired_rules", ()))
        raise SafetyBlocked(stderr.strip() or "safety blocked", rules=rules, stderr=stderr)
    if code == 3:
        raise UnresolvedReference(stderr.strip() or "unresolved required reference", stderr=stderr, exit_code=3)
    if code == 4:
        raise ConfigError(stderr.strip() or "configuration error", stderr=stderr, exit_code=4)
    raise RuntimeFailure(stderr.strip() or f"pgn failed with exit {code}", stderr=stderr, exit_code=code)


class Pidgin:
    """Thin, zero-dependency synchronous wrapper around the `pgn` binary."""

    def __init__(self, host: str | Path = ".", binary: str | Path | None = None) -> None:
        self.host = Path(host)
        self.binary = locate_pgn(binary)
        self.core_version, self.protocol_version = check_core_version(self.binary)

    def _exec(self, args: list[str], *, stdin: bytes = b"") -> tuple[int, Any, str]:
        comp = run_pgn(self.binary, args, stdin=stdin, cwd=self.host)
        stderr = comp.stderr.decode("utf-8", errors="replace")
        data = _parse_json(comp.stdout) if comp.stdout.strip() else {}
        return comp.returncode, data, stderr

    def check_result(self, packet: str | Path) -> Verdict:
        code, data, stderr = self._exec(
            ["check", "-", "--host", str(self.host), "--json"],
            stdin=_packet_bytes(packet),
        )
        if code not in (0, 1, 2, 3, 4, 5):
            raise RuntimeFailure(f"unknown exit code {code}: {stderr}", stderr=stderr, exit_code=code)
        safety = SafetyResult.from_mapping(data["safety"]) if "safety" in data else None
        errors = tuple(str(e) for e in data.get("errors", ()))
        if not errors and stderr.strip() and code != 0:
            errors = (stderr.strip(),)
        return Verdict(ok=(code == 0), exit_code=code, errors=errors, safety=safety)

    def check(self, packet: str | Path) -> SafetyResult:
        code, data, stderr = self._exec(
            ["check", "-", "--host", str(self.host), "--json"],
            stdin=_packet_bytes(packet),
        )
        _raise_for_exit(code, stderr, data if isinstance(data, dict) else None)
        return SafetyResult.from_mapping(data["safety"])

    def expand(self, packet: str | Path) -> ExpandedRunPacket:
        code, data, stderr = self._exec(
            ["expand", "-", "--host", str(self.host), "--json"],
            stdin=_packet_bytes(packet),
        )
        _raise_for_exit(code, stderr, data if isinstance(data, dict) else None)
        return ExpandedRunPacket.from_mapping(data["packet"])

    def resolve(self, packet: str | Path) -> list[ResolvedRef]:
        code, data, stderr = self._exec(
            ["resolve", "-", "--host", str(self.host), "--json"],
            stdin=_packet_bytes(packet),
        )
        _raise_for_exit(code, stderr, data if isinstance(data, dict) else None)
        return [ResolvedRef.from_mapping(r) for r in data]

    def measure(self, packet: str | Path) -> TokenReport:
        code, data, stderr = self._exec(["measure", "-", "--json"], stdin=_packet_bytes(packet))
        _raise_for_exit(code, stderr, data if isinstance(data, dict) else None)
        return TokenReport.from_mapping(data)

    def context_plan(self, packet: str | Path) -> ContextPlan:
        code, data, stderr = self._exec(
            ["context-plan", "-", "--host", str(self.host), "--json"],
            stdin=_packet_bytes(packet),
        )
        _raise_for_exit(code, stderr, data if isinstance(data, dict) else None)
        return ContextPlan.from_mapping(data)

    def doctor(self) -> dict[str, Any]:
        code, data, stderr = self._exec(["doctor", "--host", str(self.host), "--json"])
        _raise_for_exit(code, stderr, data if isinstance(data, dict) else None)
        return dict(data)

    def check_many(self, packets: list[str | Path]) -> list[Verdict]:
        return [self.check_result(p) for p in packets]


# --- Backward-compatible module-level helpers ---

def parse(packet_path: str | Path) -> dict[str, Any]:
    client = Pidgin()
    code, data, stderr = client._exec(["parse", "-", "--json"], stdin=_packet_bytes(packet_path))
    _raise_for_exit(code, stderr)
    return dict(data.get("packet", data))


def validate(packet_path: str | Path, host: str | Path = ".") -> list[dict[str, str]]:
    client = Pidgin(host=host)
    code, data, stderr = client._exec(
        ["validate", "-", "--host", str(host), "--json"],
        stdin=_packet_bytes(packet_path),
    )
    if code not in (0, 1):
        _raise_for_exit(code, stderr)
    return list(data.get("errors", data))


def check(packet_path: str | Path, host: str | Path = ".") -> SafetyResult:
    client = Pidgin(host=host)
    return client.check_result(packet_path).safety or SafetyResult(
        allowed=False, blocked=True, fired_rules=(), human_required=False, effective_risk="unknown"
    )


def expand(packet_path: str | Path, host: str | Path = ".") -> ExpandedRunPacket:
    return Pidgin(host=host).expand(packet_path)


def resolve(packet_path: str | Path, host: str | Path = ".") -> list[ResolvedRef]:
    return Pidgin(host=host).resolve(packet_path)


def measure(packet_path: str | Path) -> TokenReport:
    return Pidgin().measure(packet_path)


def context_plan(packet_path: str | Path, host: str | Path = ".") -> ContextPlan:
    return Pidgin(host=host).context_plan(packet_path)


def explain(packet_path: str | Path, host: str | Path = ".") -> dict[str, Any]:
    client = Pidgin(host=host)
    _, data, _ = client._exec(
        ["explain", "-", "--host", str(host), "--json"],
        stdin=_packet_bytes(packet_path),
    )
    return dict(data)


def verify_ledger(host: str | Path = ".") -> dict[str, Any]:
    client = Pidgin(host=host)
    _, data, _ = client._exec(["verify-ledger", "--host", str(host), "--json"])
    return dict(data)


def bundle_verify(bundle_path: str | Path) -> dict[str, Any]:
    client = Pidgin()
    _, data, _ = client._exec(["bundle", "verify", str(bundle_path), "--json"])
    return dict(data)


def replay(run_id: str, host: str | Path = ".", otel: bool = False) -> Any:
    client = Pidgin(host=host)
    args = ["replay", run_id, "--host", str(host)]
    if otel:
        args.append("--otel")
        _, data, _ = client._exec(args)
        return data
    comp = run_pgn(client.binary, args, cwd=Path(host))
    return [json.loads(line) for line in comp.stdout.decode("utf-8").splitlines() if line.strip()]
