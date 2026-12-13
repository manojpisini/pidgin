from __future__ import annotations


class PidginError(Exception):
    """Base error for Pidgin runtime failures."""

    exit_code: int = -1

    def __init__(self, message: str, *, stderr: str = "", exit_code: int = -1) -> None:
        super().__init__(message)
        self.stderr = stderr
        self.exit_code = exit_code


class ValidationFailed(PidginError):
    """Packet failed syntax or schema validation (exit 1)."""

    exit_code = 1

    def __init__(self, message: str, *, codes: tuple[str, ...] = (), stderr: str = "") -> None:
        super().__init__(message, stderr=stderr, exit_code=1)
        self.codes = codes


class SafetyBlocked(PidginError):
    """Packet blocked by safety gate SG-1..SG-9 (exit 2)."""

    exit_code = 2

    def __init__(
        self,
        message: str,
        *,
        rule: str | None = None,
        rules: tuple[str, ...] = (),
        stderr: str = "",
    ) -> None:
        super().__init__(message, stderr=stderr, exit_code=2)
        self.rule = rule or (rules[0] if rules else None)
        self.rules = rules


class UnresolvedReference(PidginError):
    """Required reference could not be resolved (exit 3)."""

    exit_code = 3


class ConfigError(PidginError):
    """Host .pidgin/ configuration is missing or malformed (exit 4)."""

    exit_code = 4


class RuntimeFailure(PidginError):
    """Unexpected core runtime or subprocess failure (exit 5)."""

    exit_code = 5


class IncompatibleCore(PidginError):
    """Installed `pgn` binary version is outside the supported range."""
