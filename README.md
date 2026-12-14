# Pidgin

<div align="center">

| Category | Packages & Status |
| :--- | :--- |
| **CI & Release** | [![CI](https://github.com/manojpisini/pidgin/actions/workflows/ci.yml/badge.svg)](https://github.com/manojpisini/pidgin/actions/workflows/ci.yml) [![Release](https://img.shields.io/github/v/release/manojpisini/pidgin)](https://github.com/manojpisini/pidgin/releases) [![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT) |
| **Crates.io** | [![pidgin-protocol](https://img.shields.io/crates/v/pidgin-protocol?label=pidgin-protocol&cacheSeconds=300&v=0.2.0)](https://crates.io/crates/pidgin-protocol) [![docs.rs](https://img.shields.io/docsrs/pidgin-protocol?cacheSeconds=300&v=0.2.0)](https://docs.rs/pidgin-protocol) [![pidgin-cli](https://img.shields.io/crates/v/pidgin-cli?label=pidgin-cli&cacheSeconds=300&v=0.2.3)](https://crates.io/crates/pidgin-cli) [![pidgin-server](https://img.shields.io/crates/v/pidgin-server?label=pidgin-server&cacheSeconds=300&v=0.2.2)](https://crates.io/crates/pidgin-server) |
| **PyPI** | [![pidgin-python](https://img.shields.io/pypi/v/pidgin-python?label=pidgin-python&cacheSeconds=300&v=0.2.2)](https://pypi.org/project/pidgin-python/) [![pidgin-pydantic](https://img.shields.io/pypi/v/pidgin-pydantic?label=pydantic&cacheSeconds=300&v=0.2.2)](https://pypi.org/project/pidgin-pydantic/) [![pidgin-langgraph](https://img.shields.io/pypi/v/pidgin-langgraph?label=langgraph&cacheSeconds=300&v=0.2.2)](https://pypi.org/project/pidgin-langgraph/) [![pidgin-crewai](https://img.shields.io/pypi/v/pidgin-crewai?label=crewai&cacheSeconds=300&v=0.2.2)](https://pypi.org/project/pidgin-crewai/) [![pidgin-deepagents](https://img.shields.io/pypi/v/pidgin-deepagents?label=deepagents&cacheSeconds=300&v=0.2.2)](https://pypi.org/project/pidgin-deepagents/) |
| **npm & Go** | [![pidgin-sdk](https://img.shields.io/npm/v/pidgin-sdk?label=pidgin-sdk&cacheSeconds=300&v=0.2.0)](https://www.npmjs.com/package/pidgin-sdk) [![Go Reference](https://pkg.go.dev/badge/github.com/manojpisini/pidgin/sdk/go.svg)](https://pkg.go.dev/github.com/manojpisini/pidgin/sdk/go) |
| **Tooling** | [![Rust 2024](https://img.shields.io/badge/rust-2024-orange.svg?logo=rust)](https://www.rust-lang.org/) [![uv](https://img.shields.io/badge/uv-python%203.11%2B-3776AB.svg?logo=python&logoColor=white)](https://docs.astral.sh/uv/) [![Go](https://img.shields.io/badge/go-1.22%2B-00ADD8.svg?logo=go&logoColor=white)](sdk/go) [![TypeScript](https://img.shields.io/badge/ts-strict-3178C6.svg?logo=typescript&logoColor=white)](sdk/typescript) [![C ABI](https://img.shields.io/badge/C-pidgin.h-A8B9CC.svg?logo=c&logoColor=white)](include/pidgin.h) [![WASM](https://img.shields.io/badge/wasm32-ok-654FF0.svg?logo=webassembly&logoColor=white)](crates/pidgin-protocol) |

</div>

**A deterministic, local-first agent handoff protocol and verifiable execution substrate.**

Pidgin replaces fragile natural-language agent handoffs with a compact, human-readable `.pgn` packet (typically 9 lines) that is parsed, syntax- and schema-validated, gated by 9 fail-closed safety rules (`SG-1` through `SG-9`), resolved against canonical host registries, and expanded into an executable specification — without calling an LLM or opening a network socket in the core runtime.

---

## Core Capabilities

- **Zero-network, deterministic Rust core (`pidgin-protocol`)**: `winnow` parser, syntax/schema validators, 9 fail-closed safety rules (`SG-1`–`SG-9`), canonical `.pgn` form, RFC 8949 CBOR encoder, and `wasm32-unknown-unknown` target support.
- **Anti-TOCTOU cryptographic receipts & Ed25519 signing**: `issue_receipt` and `verify_receipt` commit to the raw packet, `policy_sha256`, and resolved file hashes using HMAC-SHA256 and/or Ed25519 (`ed25519-dalek`) via `pgn keygen`.
- **Large handoffs & CAS**: Content-addressed blob store (`blob:sha256:<hex>`, `blake3:<hex>`), tiered disclosure (`L0`/`L1`/`L2`), byte/line ranges, hard token/file/byte budgets, and portable `.pgnb` archives.
- **State machine, lineage & memory**: Run lifecycle state machine, hash-chained audit ledger (`pgn verify-ledger`), idempotency keys, lineage DAG (`parent=`, `trace=`, `hop=`), monotonic capability attenuation, and tiered memory (`working`, `episodic`, `semantic`) with write-gating.
- **Zero-spawn performance paths**:
  - `RegistryCache` (`mtime`-invalidated in-memory `.pidgin/` registry cache)
  - `pgn stdio-server --host <dir>` (persistent newline-delimited JSON stdin/stdout server)
  - Full C ABI (`include/pidgin.h` + `pidgin_protocol` `cdylib`)
  - `crates/pidgin-pyo3` native Python wheel bindings (`maturin`)
- **Multi-language SDKs & Framework Adapters**:
  - **C / C++**: `include/pidgin.h` (`pidgin_check_json`, `pidgin_expand_json`, `pidgin_parse_json`, `pidgin_canonical_pgn`, `pidgin_cbor_encode`, `pidgin_validate_packet`)
  - **Go**: `sdk/go` (`Client` with file & `Text` stdin methods, typed `PidginError`)
  - **TypeScript**: `sdk/typescript` (`PidginClient` with file & `Text` stdin methods, typed `PidginError` subclasses)
  - **Python**: `python/pidgin-python` (`Pidgin` & `AsyncPidgin`), `pidgin-pydantic`, `pidgin-langgraph`, `pidgin-crewai`, `pidgin-deepagents`
  - **HTTP Server**: `wrappers/pidgin-server` (`pgn serve` when built with `--features server`)
- **Independent Testbed (`pidgin-testbed` / `pgn-sim`)**: 43 golden, adversarial, fault, probe, and regression scenarios running differentially against both `pgn` CLI and `pidgin-python` (`--target cli` and `--target pysdk`).

---

## Quick Start

### 1. Build the CLI & Core Library (Windows 11 + MSYS2 / Linux / macOS)

```powershell
# Windows 11 with MSYS2 UCRT64 toolchain:
$env:PATH = "C:\msys64\ucrt64\bin;$env:PATH"
cargo build --release -p pidgin-cli -p pidgin-protocol
```

### 2. Initialize a Host `.pidgin/` Policy Directory

```powershell
pgn init --host .
pgn keygen --host .        # generates .pidgin/RECEIPT_ED25519_SK and RECEIPT_ED25519_PK
pgn doctor --host .
```

### 3. Validate, Check & Expand a Packet

```text
@run t.1
wf=generic_review
mode=draft
in=[file:docs/a.md]
out=[review_notes]
do=[draft,review]
deny=[publish,send,delete]
risk=med
human=yes
```

```powershell
pgn check packet.pgn --host . --format json
pgn expand packet.pgn --host . --format json
pgn explain packet.pgn --host . --format json
```

### 4. Persistent Zero-Spawn Stdio Mode

```powershell
pgn stdio-server --host .
# stdin:  {"op":"check","packet":"@run t.1\nwf=generic_review\n..."}
# stdout: {"schema":1,"ok":true,"exit":0,"stage":"ok",...}
```

---

## Exit Codes

| Exit Code | Meaning |
|-----------|---------|
| `0` | Success / Allowed |
| `1` | Parse, syntax, or schema validation error |
| `2` | Blocked by Safety Gate (`SG-1`–`SG-9`) or policy rule |
| `3` | Unresolved required input reference (`SG-8`) |
| `4` | Host `.pidgin/` configuration error |
| `5` | Runtime / I/O error |

---

## Packages, SDKs & Adapters

| Package | Version | Surface / Purpose | Registry / Source |
| :--- | :---: | :--- | :--- |
| `pidgin-protocol` | `0.2.0` | Core Rust parser, safety gate (`SG-1`–`SG-9`), Ed25519 receipts, C ABI, WASM *(replaces deprecated `pidgin-lang`)* | [crates.io](https://crates.io/crates/pidgin-protocol) · [docs.rs](https://docs.rs/pidgin-protocol) · [crates/pidgin-protocol](crates/pidgin-protocol) |
| `pidgin-cli` (`pgn`) | `0.2.3` | CLI, `pgn keygen`, `pgn stdio-server`, `pgn explain`, `pgn verify-receipt` | [crates.io](https://crates.io/crates/pidgin-cli) · [crates/pidgin-cli](crates/pidgin-cli) |
| `pidgin-server` | `0.2.2` | Axum HTTP server (`/api/v1/check`, `/expand`, `/run`) | [crates.io](https://crates.io/crates/pidgin-server) · [wrappers/pidgin-server](wrappers/pidgin-server) |
| `pidgin-native` (`pidgin-pyo3`) | `0.1.0` | Native `cp311-abi3` Python bindings (`maturin`) | [v0.2.5 Release](https://github.com/manojpisini/pidgin/releases/tag/v0.2.5) · [crates/pidgin-pyo3](crates/pidgin-pyo3) |
| `pidgin-python` | `0.2.2` | Zero-dependency Python sync/async runtime (`Pidgin`, `AsyncPidgin`) | [PyPI](https://pypi.org/project/pidgin-python/) · [python/pidgin-python](python/pidgin-python) |
| `pidgin-pydantic` | `0.2.2` | Typed Pydantic v2 models (`PgnPacket`, `PgnBaseModel`) | [PyPI](https://pypi.org/project/pidgin-pydantic/) · [python/adapters/pidgin-pydantic](python/adapters/pidgin-pydantic) |
| `pidgin-langgraph` | `0.2.2` | LangGraph gate nodes and conditional routing | [PyPI](https://pypi.org/project/pidgin-langgraph/) · [python/adapters/pidgin-langgraph](python/adapters/pidgin-langgraph) |
| `pidgin-crewai` | `0.2.2` | CrewAI tool wrappers and handoff guards | [PyPI](https://pypi.org/project/pidgin-crewai/) · [python/adapters/pidgin-crewai](python/adapters/pidgin-crewai) |
| `pidgin-deepagents` | `0.2.2` | Deep Agents handoff guard and tool wrappers | [PyPI](https://pypi.org/project/pidgin-deepagents/) · [python/adapters/pidgin-deepagents](python/adapters/pidgin-deepagents) |
| `pidgin-sdk` (TypeScript) | `0.2.0` | Node/TypeScript `PidginClient` with strict types & typed errors | [npm](https://www.npmjs.com/package/pidgin-sdk) · [sdk/typescript](sdk/typescript) |
| `sdk/go` | `sdk/go/v0.1.0` | Go `Client` (`CheckText`, `ExpandText`, `PidginError`) | [pkg.go.dev](https://pkg.go.dev/github.com/manojpisini/pidgin/sdk/go) · [sdk/go](sdk/go) |
| C / C++ ABI | `0.2.0` | `include/pidgin.h` + `pidgin_protocol.dll` / `.so` / `.dylib` | [include/pidgin.h](include/pidgin.h) · [v0.2.5 Release](https://github.com/manojpisini/pidgin/releases/tag/v0.2.5) |
| `pidgin-testbed` (`pgn-sim`) | `0.1.0` | Independent conformance & differential testbed (43 cases) | [pidgin-testbed](pidgin-testbed) |

---

## SDKs

- **C / C++**: Include [include/pidgin.h](include/pidgin.h) and link against `pidgin_protocol` (`target/release/pidgin_protocol.dll`, `libpidgin_protocol.so`, or `libpidgin_protocol.dylib`).
- **Go**: `import "github.com/manojpisini/pidgin/sdk/go"` — supports `Check`, `CheckText`, `Expand`, `ExpandText`, `Resolve`, `Measure`, `Explain`, `Version`, `Doctor`, `Negotiate`, `VerifyLedger`.
- **TypeScript**: See [sdk/typescript/index.ts](sdk/typescript/index.ts) — `PidginClient` with typed `ValidationFailedError`, `SafetyBlockedError`, `UnresolvedReferenceError`, `ConfigError`, `RuntimeFailureError`.
- **Python**: See [python/pidgin-python](python/pidgin-python) (`uv` managed) and adapters in [python/adapters](python/adapters).

---

## Documentation & Guides

- [Operator & SDK Integration Guide](docs/GUIDE.md) — host setup, `stdio-server`, Ed25519 receipts, C/Go/TypeScript/Python examples
- [Protocol Reference (`v1`)](docs/PROTOCOL.md) — `.pgn` grammar, canonical form, namespaces, `schema: 1` JSON contract, exit codes
- [Security Model](docs/SECURITY_MODEL.md) — pipeline isolation, `SG-1`–`SG-9`, Windows `SG-4` hardening, capability attenuation
- [Release Plan](RELEASE_PLAN.md) & [Changelog](CHANGELOG.md)

---

## Help & FAQ

**Q: Why did `pgn` return exit code `2` with `SG-9`?**
`risk=crit` packets require a separate `@approval <run_id>` packet with `status=ok` bound to the packet's `canonical_sha256` before `check` or `expand` will allow execution.

**Q: Why did `pgn` return exit code `2` with `SG-4` on Windows?**
`SG-4` canonicalizes paths, resolves symlinks/junctions, and blocks `.env`, `.ssh/`, `*.pem`, `..` traversal, case variants, Windows 8.3 short names, alternate data streams (`::$DATA`), and UNC paths in any input or output ref list.

**Q: How do I eliminate subprocess startup latency in Python, Go, or TypeScript?**
Use `pgn stdio-server --host .` for persistent newline-delimited JSON calls (backed by `RegistryCache`), link directly to the C ABI in `include/pidgin.h`, or build `crates/pidgin-pyo3` with `maturin build --release`.

**Q: Why does `cargo` fail with `schannel: SEC_E_UNTRUSTED_ROOT` on Windows?**
If you are behind a TLS proxy or offline, use `cargo test --workspace --offline` once dependencies are cached, or configure `[http] cainfo` / `check-revoke = false` in `%USERPROFILE%\.cargo\config.toml`.

**Q: How do I run the conformance suite?**
```powershell
cd pidgin-testbed
cargo run -- cases --target cli --pgn ..\target\debug\pgn.exe
cargo run -- cases --target pysdk --pgn ..\target\debug\pgn.exe
```

**Q: Which Python package manager should I use?**
This repository standardizes on `uv` (`uv sync`, `uv run pytest`, `uv build`). Do not use `pip`.
