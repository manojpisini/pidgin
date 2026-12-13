from __future__ import annotations

from dataclasses import dataclass
from typing import Any


@dataclass(frozen=True, slots=True)
class SafetyResult:
    allowed: bool
    blocked: bool
    fired_rules: tuple[str, ...]
    human_required: bool
    effective_risk: str

    @classmethod
    def from_mapping(cls, data: dict[str, Any]) -> SafetyResult:
        return cls(
            allowed=bool(data["allowed"]),
            blocked=bool(data["blocked"]),
            fired_rules=tuple(str(r) for r in data.get("fired_rules", ())),
            human_required=bool(data["human_required"]),
            effective_risk=str(data["effective_risk"]),
        )


@dataclass(frozen=True, slots=True)
class Verdict:
    ok: bool
    exit_code: int
    errors: tuple[str, ...]
    safety: SafetyResult | None = None


@dataclass(frozen=True, slots=True)
class ResolvedRef:
    reference: str
    namespace: str
    ref_id: str
    resolved_path: str | None
    confidence: float
    required: bool
    status: str

    @classmethod
    def from_mapping(cls, data: dict[str, Any]) -> ResolvedRef:
        return cls(
            reference=str(data.get("reference", data.get("original", ""))),
            namespace=str(data["namespace"]),
            ref_id=str(data["ref_id"]),
            resolved_path=data.get("resolved_path"),
            confidence=float(data["confidence"]),
            required=bool(data["required"]),
            status=str(data["status"]),
        )


@dataclass(frozen=True, slots=True)
class ExpandedRef:
    reference: str
    status: str
    confidence: float
    path: str | None

    @classmethod
    def from_mapping(cls, data: dict[str, Any]) -> ExpandedRef:
        return cls(
            reference=str(data["reference"]),
            status=str(data["status"]),
            confidence=float(data["confidence"]),
            path=data.get("path"),
        )


@dataclass(frozen=True, slots=True)
class ExpandedRunPacket:
    spec_version: str
    run_id: str
    workflow: str
    mode: str
    inputs: tuple[ExpandedRef, ...]
    outputs: tuple[ExpandedRef, ...]
    do_actions: tuple[str, ...]
    deny_actions: tuple[str, ...]
    effective_risk: str
    human_required: bool
    recommended_executor: str
    fallback_executor: str
    ttl: str
    note: str | None

    @classmethod
    def from_mapping(cls, data: dict[str, Any]) -> ExpandedRunPacket:
        return cls(
            spec_version=str(data["spec_version"]),
            run_id=str(data["run_id"]),
            workflow=str(data["workflow"]),
            mode=str(data["mode"]),
            inputs=tuple(ExpandedRef.from_mapping(r) for r in data.get("inputs", ())),
            outputs=tuple(ExpandedRef.from_mapping(r) for r in data.get("outputs", ())),
            do_actions=tuple(str(x) for x in data.get("do_actions", ())),
            deny_actions=tuple(str(x) for x in data.get("deny_actions", ())),
            effective_risk=str(data["effective_risk"]),
            human_required=bool(data["human_required"]),
            recommended_executor=str(data["recommended_executor"]),
            fallback_executor=str(data["fallback_executor"]),
            ttl=str(data["ttl"]),
            note=data.get("note"),
        )


@dataclass(frozen=True, slots=True)
class TokenReport:
    char_count: int
    estimated_tokens: int
    line_count: int
    field_count: int

    @classmethod
    def from_mapping(cls, data: dict[str, Any]) -> TokenReport:
        return cls(
            char_count=int(data["char_count"]),
            estimated_tokens=int(data["estimated_tokens"]),
            line_count=int(data["line_count"]),
            field_count=int(data["field_count"]),
        )


@dataclass(frozen=True, slots=True)
class ContextRef:
    reference: str
    resolved: bool
    path: str | None
    bytes: int | None
    retrieval_method: str

    @classmethod
    def from_mapping(cls, data: dict[str, Any]) -> ContextRef:
        return cls(
            reference=str(data["reference"]),
            resolved=bool(data["resolved"]),
            path=data.get("path"),
            bytes=data.get("bytes"),
            retrieval_method=str(data["retrieval_method"]),
        )


@dataclass(frozen=True, slots=True)
class ContextPlan:
    run_id: str
    primary_refs: tuple[ContextRef, ...]
    retrieval_methods: tuple[str, ...]
    token_budget: int
    compression_allowed: bool
    total_bytes: int
    estimated_tokens: int

    @classmethod
    def from_mapping(cls, data: dict[str, Any]) -> ContextPlan:
        return cls(
            run_id=str(data["run_id"]),
            primary_refs=tuple(ContextRef.from_mapping(r) for r in data.get("primary_refs", ())),
            retrieval_methods=tuple(str(m) for m in data.get("retrieval_methods", ())),
            token_budget=int(data["token_budget"]),
            compression_allowed=bool(data["compression_allowed"]),
            total_bytes=int(data["total_bytes"]),
            estimated_tokens=int(data["estimated_tokens"]),
        )
