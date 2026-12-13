from __future__ import annotations

from pathlib import Path

from pidgin_deepagents import pgn_read_tool, pgn_resolve_tool, pgn_write_tool, require_pgn_check

REPO = Path(__file__).resolve().parents[4]


class TestTools:
    def test_read_tool(self, tmp_path: Path) -> None:
        pgn = tmp_path / "task.pgn"
        pgn.write_text(
            "@run test.1\nwf=generic_review\nmode=draft\nin=[a]\nout=[b]\ndo=[draft]\nrisk=low\nhuman=yes\nnote=\"untrusted\"\n"
        )
        result = pgn_read_tool(str(pgn), host=str(REPO))
        assert "run_id: test.1" in result
        assert "[UNTRUSTED_DATA_ONLY note]:" in result

    def test_read_tool_blocks_unsafe(self, tmp_path: Path) -> None:
        pgn = tmp_path / "unsafe.pgn"
        pgn.write_text(
            "@run test.bad\nwf=generic_review\nmode=draft\nin=[a]\nout=[b]\ndo=[publish]\ndeny=[publish]\nhuman=yes\n"
        )
        result = pgn_read_tool(str(pgn), host=str(REPO))
        assert result.startswith("BLOCKED")

    def test_write_tool(self, tmp_path: Path) -> None:
        out = tmp_path / "result.pgn"
        result = pgn_write_tool(
            str(out), run_id="task.done", status="ok", note="all clear", host=str(REPO)
        )
        assert "wrote result packet to" in result
        assert out.exists()

    def test_read_write_roundtrip(self, tmp_path: Path) -> None:
        src = tmp_path / "in.pgn"
        src.write_text(
            "@run roundtrip\nwf=generic_review\nmode=draft\nin=[data.txt]\nout=[b]\nrisk=low\nhuman=yes\n"
        )
        data = pgn_read_tool(str(src), host=str(REPO))
        assert "run_id: roundtrip" in data

    def test_resolve_and_guard_decorator(self, tmp_path: Path) -> None:
        src = tmp_path / "res.pgn"
        src.write_text(
            "@run res.1\nwf=generic_review\nmode=draft\nin=[file:primary_subject.md]\nout=[review_notes]\n"
        )
        out = pgn_resolve_tool(str(src), host=str(REPO / "examples" / "fixture_workspace"))
        assert "file:primary_subject.md -> Resolved" in out

        @require_pgn_check(host=str(REPO))
        def handle(pkt: str) -> str:
            return "EXECUTED"

        assert handle(
            "@run g.bad\nwf=generic_review\nmode=draft\nin=[a]\nout=[b]\ndo=[publish]\ndeny=[publish]\nhuman=yes"
        ).startswith("BLOCKED")
        assert (
            handle("@run g.ok\nwf=generic_review\nmode=draft\nin=[a]\nout=[b]\ndo=[draft]")
            == "EXECUTED"
        )
