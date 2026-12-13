from __future__ import annotations

from pathlib import Path
from typing import Any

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


class PgnReadTool:
    """Read, safety-check, and parse a PGN packet from a file (with SG-7 note isolation)."""

    name: str = "pgn_read"
    description: str = (
        "Read and safety-check a .pgn packet file and return structured fields. "
        "Input: path to a .pgn file and optional host directory."
    )

    def _run(self, file_path: str, host: str = ".") -> str:
        raw = Path(file_path).read_text(encoding="utf-8")
        ok, err = _check_with_core(raw, host=host)
        if not ok:
            return err
        pkt = PgnPacket.from_pgn(raw)
        lines = [f"run_id: {pkt.run_id}", f"directive: {pkt.directive}"]
        for k, v in pkt.fields.items():
            if k == "note":
                # SG-7 stance: never pass `note` as unisolated instruction text
                lines.append(f"[UNTRUSTED_DATA_ONLY note]: {v}")
            else:
                lines.append(f"{k}: {v}")
        return "\n".join(lines)


class PgnWriteTool:
    """Validate via safety gate and write a PGN result packet to a file."""

    name: str = "pgn_write"
    description: str = (
        "Validate and write a PGN result packet to a .pgn file. "
        "Input: path, run_id, workflow, status, and optional note."
    )

    def _run(
        self,
        path: str,
        run_id: str = "",
        status: str = "ok",
        wf: str = "generic_review",
        out: list[str] | None = None,
        note: str = "",
        host: str = ".",
    ) -> str:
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


class PgnResolveTool:
    """Resolve references in a PGN packet and report their status."""

    name: str = "pgn_resolve"
    description: str = (
        "Resolve file/alias references in a PGN packet. "
        "Input: path to a .pgn file and optional host directory."
    )

    def _run(self, file_path: str, host: str = ".") -> str:
        from pidgin_runtime import Pidgin, PidginError

        try:
            refs = Pidgin(host=host).resolve(Path(file_path))
        except PidginError as exc:
            return f"BLOCKED: {exc}"
        out = [f"  {r.reference} -> {r.status} at {r.resolved_path or '?'}" for r in refs]
        return "\n".join(out) if out else "no references found"


def as_crewai_tool(pgn_tool: PgnReadTool | PgnWriteTool | PgnResolveTool) -> Any:
    """Wrap a pidgin-crewai tool as a crewai.BaseTool for use in a Crew."""
    try:
        from crewai.tools import BaseTool
    except ImportError as exc:
        raise ImportError("crewai is not available; install `pidgin-crewai[crewai]`") from exc

    class _CrewaiWrapper(BaseTool):  # type: ignore[misc]
        name: str = pgn_tool.name
        description: str = pgn_tool.description

        def _run(self, *args: Any, **kwargs: Any) -> str:
            return pgn_tool._run(*args, **kwargs)

    return _CrewaiWrapper()
