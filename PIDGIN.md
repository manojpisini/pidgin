# Pidgin — The Agent Handoff Protocol

**A compact protocol runtime for structured, validated, and safe handoffs between AI agents.** Pidgin is the narrow waist between whatever produces a task and whatever executes it — parsing, validating, safety-checking, resolving, and expanding a 9-line packet format into executable YAML. No LLM in the hot path, no network calls in core, single-digit milliseconds end to end.

---

## Identity

| Attribute | Value |
|-----------|-------|
| Full Name | **Pidgin — The Agent Handoff Protocol** |
| Tagline | *A compact protocol runtime for agent-to-agent handoffs* |
| Creator | Manoj Pisini |
| License | MIT OR Apache-2.0 (dual license) |
| Language | Rust (core), Python (SDK & adapters) |
| Repository | https://github.com/manojpisini/pidgin |
| Package | crates.io: [`pidgin-protocol`](https://crates.io/crates/pidgin-protocol) |

### What Pidgin Is

- A **deterministic packet processor** — lex, parse, validate, safety-check, resolve, expand, and log structured agent-to-agent messages
- A **safety gate** — 9 fail-closed rules (SG-1 through SG-9) that block contradictory instructions, private file access, missing human approval, and more
- A **reference resolver** — resolves short-name aliases and file references to canonical paths/IDs
- An **audit logger** — every pipeline stage writes to a structured log, every handoff is replayable
- A **configurable runtime** — per-project `.pidgin/` directory with workflow registries, action tiers, safety rules, and alias files

### What Pidgin Is NOT

- Not an agent framework (runs no agents, makes no decisions)
- Not an orchestrator (no LangGraph/CrewAI/Deep Agents replacement)
- Not an LLM (calls no models, opens no sockets)
- Not a transport layer (no MCP/A2A replacement — Pidgin validates *inside* your trust boundary, MCP/A2A carries across it)

---

## Architecture

```
.pgn file (9 lines of key=value text)
    │
    ▼
┌────────────────┐
│    Lexer       │  winnow tokenizer, input limits
├────────────────┤
│    Parser      │  typed AST (PgnPacket)
├────────────────┤
│ Syntax Valid.  │  required fields present? types correct?
├────────────────┤
│ Schema Valid.  │  workflow/mode/risk legal against registries?
├────────────────┤
│  Safety Gate   │  9 rules (SG-1–SG-9), fail closed
├────────────────┤
│  Ref Resolver  │  short refs → canonical paths/IDs
├────────────────┤
│ Packet Expander│  fully-specified executable YAML
├────────────────┤
│ Context Plan.  │  what to retrieve and how
├────────────────┤
│ Token Est.     │  packet + context token cost
├────────────────┤
│ Router Plan.   │  recommended executor
├────────────────┤
│   Logger       │  every step writes structured log
└────────────────┘
    │
    ▼
Expanded packet, ready for: dry-run report | execution | human approval queue
```

### Pipeline Stages (All Deterministic, All Local)

1. **Lexer** — winnow-based tokenizer with input length limits
2. **Parser** — produces typed `PgnPacket` AST (run_id, directive, fields)
3. **Syntax Validator** — required fields (wf, mode), list-vs-scalar correctness, directive-specific rules
4. **Schema Validator** — workflow/mode/risk checked against `WORKFLOW_REGISTRY.yaml`
5. **Safety Gate** — SG-1 through SG-9, each fail-closed
6. **Reference Resolver** — file, alias, and namespace refs resolved against host filesystem
7. **Packet Expander** — produces fully-specified executable YAML run packet
8. **Context Planner** — retrieval plan based on required inputs
9. **Token Estimator** — character count, estimated tokens, field breakdown
10. **Router Planner** — recommended executor based on workflow config + safety result

---

## Packet Format (PGN)

Nine lines. Every field machine-verified. No ambiguity.

```pgn
@run task.example               # header: directive + run_id
wf=generic_review               # workflow (must be in WORKFLOW_REGISTRY)
mode=draft                      # execution mode
in=[primary_subject,source_refs] # input references (scalar or [list])
out=[review_notes]              # expected outputs
do=[draft,review]               # requested actions
deny=[publish,send,delete]      # explicit deny list (always wins)
risk=med                        # low | med | high | crit
human=yes                       # human approval required
```

### Grammar

- **Directive**: `@run`, `@result`, `@context`, `@approval`
- **Scalar fields**: `key=value`
- **List fields**: `key=[item1, item2, ...]`
- **Comments**: `#` to end of line
- **Run ID**: namespace-style identifier (e.g. `task.example`)

---

## Safety Rules (SG-1 through SG-9)

Every rule fails closed — when uncertain, block.

| Rule | What It Catches | Default |
|------|----------------|---------|
| SG-1 | Same action in both `do` and `deny` (contradiction) | **Block** |
| SG-2 | Human-gated action (`do` contains human-gated action) without `human=yes` | **Block** |
| SG-3 | High/critical risk with explicit `human=no` | **Block** |
| SG-4 | Reference resolves to a private path (`.env`, `.ssh/`, secrets) | **Block** |
| SG-5 | Unknown workflow identifier | **Block** |
| SG-6 | Mode not in workflow's allowed modes | **Block** |
| SG-7 | `note` field is never parsed for instructions (injection surface closed) | **Block** |
| SG-8 | Required input reference failed to resolve | **Block** |
| SG-9 | Critical risk package without an approval packet | **Block** |

---

## Package Structure

```
pidgin/
├── Cargo.toml                      # Workspace root (pidgin-protocol, pidgin-cli)
├── CLAUDE.md / AGENTS.md           # Agent instructions
├── CONTRIBUTING.md                 # Contributor guide
├── LICENSE                         # MIT
├── SECURITY.md                     # Security policy
├── PIDGIN.md                       # This file
│
├── crates/
│   ├── pidgin-protocol/               # Core protocol runtime (library)
│   │   ├── Cargo.toml             # v0.1.12, edition 2024
│   │   └── src/
│   │       ├── lib.rs              # Crate root, pipeline docs
│   │       ├── ast.rs              # PgnPacket AST types
│   │       ├── lexer.rs            # winnow tokenizer
│   │       ├── parser.rs           # text → AST
│   │       ├── validator/          # syntax + schema validation
│   │       │   ├── mod.rs
│   │       │   ├── syntax.rs       # field presence, types, directive rules
│   │       │   └── schema.rs       # workflow/mode/risk against registries
│   │       ├── registry.rs         # YAML config loaders (workflows, actions, safety, aliases)
│   │       ├── resolver.rs         # reference resolution (file, alias, namespace)
│   │       ├── safety.rs           # safety gate (SG-1–SG-9)
│   │       ├── expander.rs         # packet → executable YAML
│   │       ├── router.rs           # executor recommendation
│   │       ├── metrics.rs          # token estimation
│   │       ├── logger.rs           # structured audit logging
│   │       └── tests/              # 73 unit + 3 proptest + 1 doctest
│   │
│   └── pidgin-cli/                # CLI binary (pgn command)
│       ├── Cargo.toml             # v0.2.1, depends on pidgin-protocol
│       │                           # optional: pidgin-server + tokio
│       └── src/
│           ├── main.rs             # clap CLI entry point (~87 lines)
│           └── commands/           # Extracted command handlers
│               ├── mod.rs          # Shared helpers
│               ├── parse.rs, validate.rs, check.rs, resolve.rs,
│               │   expand.rs, measure.rs, run.rs, context_plan.rs,
│               │   doctor.rs, init.rs, docs.rs, serve.rs, watch.rs
│               └── ...
│
├── wrappers/
│   └── pidgin-server/             # Optional HTTP server (axum)
│       ├── Cargo.toml             # v0.2.0, features = ["server"]
│       └── src/
│           ├── lib.rs              # Router: parse, validate, check, expand, status, logs SSE
│           └── dashboard.html      # Minimal live dashboard (~210 lines)
│
├── python/
│   ├── pidgin-python/             # Python SDK (CLI wrapper + PyO3 native fallback)
│   │   ├── pyproject.toml         # name="pidgin-python", v0.1.0
│   │   ├── pidgin_runtime/
│   │   │   ├── __init__.py        # Exports: check, expand, resolve, measure, parse, validate
│   │   │   ├── client.py          # CLI subprocess wrapper + optional pidgin-pyo3 native
│   │   │   └── models.py          # Pydantic models: SafetyResult, ExpandedRunPacket, etc.
│   │   └── tests/
│   │       └── test_client.py     # Integration tests (requires pgn binary)
│   │
│   ├── adapters/                  # Original pre-existing adapter stubs
│   │   ├── pidgin-pydantic/       # (original stub)
│   │   ├── pidgin-langgraph/      # (original stub)
│   │   ├── pidgin-crewai/         # (original stub)
│   │   └── pidgin-deepagents/     # (original stub)
│   │
│   ├── pidgin-pydantic/           # Pydantic v2 PGN models (standalone publishable)
│   │   ├── pyproject.toml         # name="pidgin-pydantic", v0.1.0
│   │   └── pidgin_pydantic/
│   │       ├── __init__.py
│   │       ├── parser.py          # Pure-Python PGN parser/serializer
│   │       └── model.py           # PgnPacket, PgnBaseModel
│   │
│   ├── pidgin-langgraph/          # LangGraph StateGraph integration
│   │   ├── pyproject.toml         # name="pidgin-langgraph", v0.1.0
│   │   └── pidgin_langgraph/
│   │       ├── __init__.py
│   │       └── graph.py           # PgnGraph, pgn_route_edge, resolve_pgn_node
│   │
│   ├── pidgin-crewai/             # CrewAI tools
│   │   ├── pyproject.toml         # name="pidgin-crewai", v0.1.0
│   │   └── pidgin_crewai/
│   │       ├── __init__.py
│   │       └── tools.py           # PgnReadTool, PgnWriteTool, PgnResolveTool, as_crewai_tool
│   │
│   └── pidgin-deepagents/         # Deep Agents tools
│       ├── pyproject.toml         # name="pidgin-deepagents", v0.1.0
│       └── pidgin_deepagents/
│           ├── __init__.py
│           └── tools.py           # pgn_read_tool, pgn_write_tool, pgn_resolve_tool
│
├── examples/
│   ├── basic/                     # Teaching examples
│   │   ├── generic_task.pgn
│   │   ├── resolvable_task.pgn
│   │   ├── unsafe_contradiction.pgn
│   │   ├── unsafe_no_human.pgn
│   │   └── unsafe_private_path.pgn
│   ├── expanded/                  # Example expanded output
│   │   └── RUN_PACKET.example.yaml
│   └── fixture_workspace/         # Test fixture project
│       ├── .pidgin/               # Full host config
│       ├── primary_subject.md     # Resolvable file
│       └── .env                   # Private path (blocked by SG-4)
│
├── .pidgin/                       # Default host config for repo
│   ├── PIDGIN_RUNTIME_CONFIG.yaml
│   ├── WORKFLOW_REGISTRY.yaml
│   ├── ACTION_REGISTRY.yaml
│   ├── SAFETY_RULES.yaml
│   ├── REFERENCE_ALIASES.yaml
│   └── logs/                      # Structured audit logs
│
├── docs/                          # Full protocol documentation
├── schemas/                       # YAML/JSON config schemas
├── benches/                       # Rust benchmarks
└── tests/                         # Integration tests
```

---

## Commands (`pgn` CLI)

| Command | What It Does |
|---------|-------------|
| `init` | Scaffold `.pidgin/` directory with default configs |
| `parse` | Parse a `.pgn` file and print the AST |
| `validate` | Syntax + schema validation against registries |
| `check` | Validate → safety gate → resolve (end-to-end check) |
| `resolve` | Expand all short references to real paths/IDs |
| `expand` | Produce fully-specified executable YAML packet |
| `run` | Full pipeline: parse → validate → safety → resolve → expand |
| `measure` | Estimate token cost of a packet |
| `context-plan` | Build a context retrieval plan |
| `doctor` | Check host configuration health |
| `docs` | Print full protocol documentation as markdown |
| `serve` | Optional HTTP API/SSE dashboard (feature = "server") |

### Exit Codes

| Code | Meaning |
|------|---------|
| 0 | Success |
| 1 | Validation error |
| 2 | Safety blocked |
| 3 | Unresolved required reference |
| 4 | Configuration error |
| 5 | Runtime error |

---

## Host Configuration (`.pidgin/`)

Generated by `pgn init`:

| File | Purpose |
|------|---------|
| `PIDGIN_RUNTIME_CONFIG.yaml` | Runtime settings, paths, defaults |
| `WORKFLOW_REGISTRY.yaml` | Workflow definitions with modes and executors |
| `ACTION_REGISTRY.yaml` | Action tiers: safe / controlled / human-gated |
| `SAFETY_RULES.yaml` | Deny list, private paths, human approval rules |
| `REFERENCE_ALIASES.yaml` | Short-name aliases for file/namespace refs |

---

## Python Ecosystem

### `pidgin-python` (SDK)
- Wraps `pgn` CLI via subprocess, returns typed Pydantic models
- Optional fast-path via `pidgin-pyo3` native bindings (`import pidgin_pyo3`)
- Functions: `parse`, `validate`, `check`, `resolve`, `expand`, `measure`, `context_plan`

### Framework Adapters

| Package | Framework | Provides |
|---------|-----------|----------|
| `pidgin-pydantic` | Standalone | `PgnPacket`, `PgnBaseModel`, pure-Python PGN parser/serializer |
| `pidgin-langgraph` | LangGraph | `PgnGraph` (StateGraph subclass), `pgn_route_edge()`, `resolve_pgn_node()` |
| `pidgin-crewai` | CrewAI | `PgnReadTool`, `PgnWriteTool`, `PgnResolveTool`, `as_crewai_tool()` |
| `pidgin-deepagents` | Deep Agents | `pgn_read_tool()`, `pgn_write_tool()`, `pgn_resolve_tool()` callables |

---

## Design Principles

1. **No LLM in the hot path.** Every pipeline stage is deterministic. If a feature would require a model call, it doesn't belong in core.
2. **Fail closed.** When uncertain, block. No "warn but proceed" paths.
3. **Flat over nested.** The packet grammar is flat `key=value` lines. Config YAML is shallow.
4. **Audit everything.** Every pipeline stage writes to the log. If it's not logged, it didn't happen.
5. **Minimal dependencies.** No HTTP clients, async runtimes, or TLS in core.

---

## Test Stats

- **Rust**: 77 tests (73 unit + 3 proptest + 1 doctest), zero warnings, zero audit advisories
- **Python**: 6 integration + 20 unit across all packages, all passing
- **CI enforced**: `cargo test && cargo clippy -- -D warnings && cargo audit`

---

## Quick Start

```bash
cargo install pidgin-protocol
pgn init                       # scaffold .pidgin/ config
pgn parse examples/basic/generic_task.pgn
pgn run examples/basic/generic_task.pgn

# Safety gate in action
pgn check examples/basic/unsafe_contradiction.pgn
pgn check examples/basic/unsafe_no_human.pgn
pgn check examples/basic/unsafe_private_path.pgn

# Token cost estimation
pgn measure examples/basic/generic_task.pgn
```

---

## Philosophy

> "Every serious study of multi-agent token cost converges on the same finding: the communication layer is the dominant cost and failure surface, not the reasoning layer."

Pidgin formalizes the narrow waist between agents into a typed, validated, safety-checked wire format. It sits between whatever produces a task (a LangGraph node, a CrewAI agent, a human at a terminal) and whatever executes it (Claude, Codex, a shell script), and ensures the handoff is parseable, safe, and logged — in single-digit milliseconds.
