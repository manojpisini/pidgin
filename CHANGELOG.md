# Changelog

All notable changes to Pidgin are documented in this file.

## [Unreleased]

### Added
- `ed25519-dalek` asymmetric receipt signing and fail-closed verification in `pidgin-protocol::receipt`, plus `pgn keygen` CLI command.
- `pgn stdio-server` persistent newline-delimited JSON stdin/stdout mode backed by `global_registry_cache()`.
- Expanded C ABI in `crates/pidgin-protocol/src/ffi.rs` and `include/pidgin.h` (`pidgin_version`, `pidgin_canonical_pgn`, `pidgin_parse_json`, `pidgin_check_json`, `pidgin_expand_json`, `pidgin_cbor_encode`, `pidgin_free_bytes`).
- Expanded Go SDK (`sdk/go/pidgin.go`, `pidgin_test.go`) and TypeScript SDK (`sdk/typescript/index.ts`, `tsconfig.json`) with stdin `*Text` methods and typed errors.
- `PySdkTarget` in `pidgin-testbed` (`pgn-sim cases --target pysdk`) with 43/43 passing conformance cases.
- `--format json` aliases and `schema: 1` envelopes across `pgn` CLI commands.
- `pidgin-server` end-to-end HTTP tests for `/api/v1/run` and `SG-4` enforcement.
- PyPI Trusted Publishing + PEP 740 attestation workflow (`.github/workflows/publish-python.yml`) and expanded CI matrix (`.github/workflows/ci.yml`).
- `crates/pidgin-pyo3` native Python wheel crate scaffold (`_pidgin_native`).
- `pyrightconfig.json` and strict `TypedDict` / `Self` typing in `pidgin-pydantic`.

### Fixed
- Removed redundant `homepage` fields in `pidgin-protocol`, `pidgin-cli`, and `pidgin-server` `Cargo.toml` manifests.
- Fixed `SG-4` enforcement for non-required file/output references and Windows path normalization edge cases.
