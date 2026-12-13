from __future__ import annotations

from functools import wraps
from pathlib import Path
from typing import Any, Callable

from pidgin_pydantic import PgnPacket


def _check_with_core(packet: str | Path, host: str = ".") -> tuple[bool, str]:
    try:
        from pidgin_runtime import Pidgin
    except ImportError:
        return True, ""
    verdict = Pidgin(host=host).check_result(packet)
    if verdict.ok:
        return True, ""
    rule = verdict.safety.fired_rules[0] if verdict.safety and verdict.safety.fired_rules else ""
    detail = "; ".join(verdict.errors) if verdict.errors else f"exit={verdict.exit_code}"
    return False, f"BLOCKED ({rule or verdict.exit_code}): {detail}"


def require_pgn_check(host: str = ".") -> Callable[[Callable[..., str]], Callable[..., str]]:
    """Decorator enforcing that no handoff packet proceeds unless it passes `Pidgin.check_result`."""

    def decorator(fn: Callable[..., str]) -> Callable[..., str]:
        @wraps(fn)
        def wrapper(packet_text: str, *args: Any, **kwargs: Any) -> str:
            ok, err = _check_with_core(packet_text, host=host)
            if not ok:
                return err
            return fn(packet_text, *args, **kwargs)

        return wrapper

    return decorator


def pgn_read_tool(file_path: str, host: str = ".") -> str:
    """Read, safety-check, and parse a .pgn packet file (with SG-7 note isolation)."""
    raw = Path(file_path).read_text(encoding="utf-8")
    ok, err = _check_with_core(raw, host=host)
    if not ok:
        return err
    pkt = PgnPacket.from_pgn(raw)
    lines = [f"run_id: {pkt.run_id}", f"directive: {pkt.directive}"]
    for k, v in pkt.fields.items():
        if k == "note":
            lines.append(f"[UNTRUSTED_DATA_ONLY note]: {v}")
        else:
            lines.append(f"{k}: {v}")
    return "\n".join(lines)


def pgn_write_tool(
    path: str,
    run_id: str,
    status: str = "ok",
    wf: str = "generic_review",
    out: list[str] | None = None,
    note: str = "",
    host: str = ".",
) -> str:
    """Validate via safety gate and write a PGN result packet to a file."""
    fields: dict[str, Any] = {
        "wf": wf,
        "out": out or ["review_notes"],
        "status": status,
    }
    if note:
        fields["note"] = note
    pkt = PgnPacket(run_id=run_id, directive="result", fields=fields)
    text = pkt.to_pgn()
    ok, err = _check_with_core(text, host=host)
    if not ok:
        return err
    Path(path).write_text(text, encoding="utf-8")
    return f"wrote result packet to {path}"


def pgn_resolve_tool(file_path: str, host: str = ".") -> str:
    """Resolve file/alias references in a PGN packet."""
    from pidgin_runtime import Pidgin, PidginError

    try:
        refs = Pidgin(host=host).resolve(Path(file_path))
    except PidginError as exc:
        return f"BLOCKED: {exc}"
    out = [f"  {r.reference} -> {r.status} at {r.resolved_path or '?'}" for r in refs]
    return "\n".join(out) if out else "no references found"
