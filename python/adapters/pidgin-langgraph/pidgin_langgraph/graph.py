from __future__ import annotations

from typing import Any, Callable

from pidgin_pydantic import PgnPacket

try:
    from langgraph.graph import StateGraph as _BaseStateGraph
except ImportError:  # pragma: no cover - optional extra
    class _BaseStateGraph:  # type: ignore[no-redef]
        def __init__(self, schema: Any = None) -> None:
            self._nodes: dict[str, Callable[[dict[str, Any]], dict[str, Any]]] = {}
            self._entry: str | None = None
            self._edges: dict[str, str] = {}
            self._cond_edges: dict[str, tuple[Callable[[dict[str, Any]], str], dict[str, str]]] = {}

        def add_node(self, name: str, fn: Callable[[dict[str, Any]], dict[str, Any]]) -> None:
            self._nodes[name] = fn

        def set_entry_point(self, name: str) -> None:
            self._entry = name

        def add_edge(self, src: str, dst: str) -> None:
            self._edges[src] = dst

        def add_conditional_edges(
            self, src: str, cond: Callable[[dict[str, Any]], str], mapping: dict[str, str] | None = None
        ) -> None:
            self._cond_edges[src] = (cond, mapping or {})

        def compile(self) -> Any:
            graph = self

            class _Compiled:
                def invoke(self, state: dict[str, Any]) -> dict[str, Any]:
                    cur = dict(state)
                    node_name = graph._entry
                    while node_name and node_name != "__end__":
                        fn = graph._nodes[node_name]
                        cur.update(fn(cur))
                        if node_name in graph._cond_edges:
                            cond, mapping = graph._cond_edges[node_name]
                            nxt = cond(cur)
                            node_name = mapping.get(nxt, nxt)
                        else:
                            node_name = graph._edges.get(node_name)
                    return cur

            return _Compiled()


PgnStateSchema = dict[str, Any]


class PgnGraph(_BaseStateGraph):
    """A StateGraph that stores and safety-gates its PGN packet."""

    def __init__(
        self,
        pgn_key: str = "pgn",
        pgn_text_key: str = "pgn_text",
    ) -> None:
        super().__init__(PgnStateSchema)
        self.pgn_key = pgn_key
        self.pgn_text_key = pgn_text_key

    def add_parse_node(self, name: str = "parse_pgn") -> None:
        """Add a node that parses pgn_text into a PgnPacket."""

        def parse_node(state: PgnStateSchema) -> PgnStateSchema:
            text = state.get(self.pgn_text_key, "")
            if text and not state.get(self.pgn_key):
                return {self.pgn_key: PgnPacket.from_pgn(text)}
            return {self.pgn_key: state.get(self.pgn_key)} if state.get(self.pgn_key) else {}

        self.add_node(name, parse_node)

    def add_check_node(self, name: str = "check_pgn", host: str = ".") -> None:
        """Add a safety-gate node that validates the PGN packet via pidgin_runtime."""
        self.add_node(name, check_pgn_node(pgn_key=self.pgn_key, host=host))

    def add_resolve_node(self, name: str = "resolve_pgn", host: str = ".") -> None:
        """Resolve references in the PGN packet via pidgin_runtime."""
        self.add_node(name, resolve_pgn_node(pgn_key=self.pgn_key, host=host))


def check_pgn_node(
    pgn_key: str = "pgn",
    host: str = ".",
) -> Callable[[PgnStateSchema], PgnStateSchema]:
    """Returns a node function that runs `Pidgin.check_result` and records the verdict."""

    def node(state: PgnStateSchema) -> PgnStateSchema:
        pkt = state.get(pgn_key)
        if pkt is None:
            return {"pgn_blocked": True, "pgn_errors": ("missing PGN packet",)}
        from pidgin_runtime import Pidgin

        raw = pkt.to_pgn() if hasattr(pkt, "to_pgn") else str(pkt)
        verdict = Pidgin(host=host).check_result(raw)
        return {
            "pgn_verdict": verdict,
            "pgn_blocked": not verdict.ok,
            "pgn_errors": verdict.errors,
        }

    return node


def pgn_gate_edge(
    allow_node: str = "execute",
    block_node: str = "__end__",
) -> Callable[[PgnStateSchema], str]:
    """Conditional edge that routes blocked handoffs away from execution."""

    def router(state: PgnStateSchema) -> str:
        if state.get("pgn_blocked", True):
            return block_node
        return allow_node

    return router


def pgn_route_edge(
    pgn_key: str = "pgn",
    default: str = "__end__",
) -> Callable[[PgnStateSchema], str]:
    """Conditional edge function that routes by PGN workflow field (only if not blocked)."""

    def router(state: PgnStateSchema) -> str:
        if state.get("pgn_blocked"):
            return default
        pkt: PgnPacket | None = state.get(pgn_key)
        if pkt is None:
            return default
        return str(pkt.fields.get("wf", default))

    return router


def resolve_pgn_node(
    pgn_key: str = "pgn",
    host: str = ".",
) -> Callable[[PgnStateSchema], PgnStateSchema]:
    """Returns a node function that resolves references via pidgin_runtime."""

    def node(state: PgnStateSchema) -> PgnStateSchema:
        pkt = state.get(pgn_key)
        if pkt is None:
            return {}
        from pidgin_runtime import Pidgin, PidginError

        raw = pkt.to_pgn() if hasattr(pkt, "to_pgn") else str(pkt)
        try:
            refs = Pidgin(host=host).resolve(raw)
            return {"pgn_resolved_refs": refs, "pgn_blocked": False}
        except PidginError as exc:
            return {"pgn_resolved_refs": [], "pgn_blocked": True, "pgn_errors": (str(exc),)}

    return node
