from pathlib import Path

import pytest

from pidgin_runtime import (
    AsyncPidgin,
    Pidgin,
    SafetyBlocked,
    ValidationFailed,
    check,
    expand,
    explain,
    resolve,
    verify_ledger,
)

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
EXAMPLES = REPO / "examples"
FIXTURE = EXAMPLES / "fixture_workspace"


@pytest.fixture(scope="module")
def pgn_built() -> None:
    """Skip if pgn binary is not on PATH."""
    import shutil

    if shutil.which("pgn") is None:
        pytest.skip("pgn binary not found on PATH")


def test_check_passes(pgn_built: None) -> None:
    result = check(EXAMPLES / "basic" / "generic_task.pgn", host=REPO)
    assert result.allowed is True
    assert result.blocked is False


def test_check_blocks_no_human(pgn_built: None) -> None:
    result = check(EXAMPLES / "basic" / "unsafe_no_human.pgn", host=REPO)
    assert result.allowed is False
    assert "SG-2" in result.fired_rules


def test_check_blocks_contradiction(pgn_built: None) -> None:
    result = check(EXAMPLES / "basic" / "unsafe_contradiction.pgn", host=REPO)
    assert result.blocked is True
    assert "SG-1" in result.fired_rules


def test_expand_resolvable_task(pgn_built: None) -> None:
    packet = expand(EXAMPLES / "basic" / "resolvable_task.pgn", host=FIXTURE)
    assert packet.run_id == "resolvable.task"
    assert packet.workflow == "generic_review"
    assert packet.mode == "draft"


def test_resolve_resolvable_task(pgn_built: None) -> None:
    refs = resolve(EXAMPLES / "basic" / "resolvable_task.pgn", host=FIXTURE)
    file_refs = [r for r in refs if r.namespace == "file"]
    assert len(file_refs) == 1
    assert file_refs[0].status == "Resolved"
    assert file_refs[0].resolved_path is not None


def test_explain_and_verify_ledger(pgn_built: None) -> None:
    res = explain(EXAMPLES / "basic" / "unsafe_contradiction.pgn", host=REPO)
    assert res["would_pass"] is False
    assert any(f["code"] == "SG-1" for f in res["findings"])
    ledger = verify_ledger(host=REPO)
    assert "valid" in ledger


def test_pidgin_client_stdin_and_typed_errors(pgn_built: None) -> None:
    client = Pidgin(host=FIXTURE)
    doc = client.doctor()
    assert doc["ok"] is True

    # Valid raw packet via stdin (no temp file)
    verdict = client.check_result(
        "@run py.ok\nwf=generic_review\nmode=draft\nin=[file:primary_subject.md]\nout=[review_notes]\ndo=[draft]"
    )
    assert verdict.ok is True
    assert verdict.exit_code == 0

    # SG-1 raises SafetyBlocked with .rule
    with pytest.raises(SafetyBlocked) as exc_info:
        client.check(
            "@run py.sg1\nwf=generic_review\nmode=draft\nin=[file:primary_subject.md]\nout=[review_notes]\ndo=[publish]\ndeny=[publish]\nhuman=yes"
        )
    assert exc_info.value.rule == "SG-1"

    # Syntax error raises ValidationFailed
    with pytest.raises(ValidationFailed):
        client.check("@run py.bad\nwf=generic_review\n")


async def test_async_pidgin_client(pgn_built: None) -> None:
    client = AsyncPidgin(host=FIXTURE)
    verdict = await client.check_result(
        "@run py.async\nwf=generic_review\nmode=draft\nin=[file:primary_subject.md]\nout=[review_notes]\ndo=[draft]"
    )
    assert verdict.ok is True
