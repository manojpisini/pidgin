# Contributing to Pidgin

Contributions are welcome. Every change to the protocol, safety rules, CLI, or SDKs must preserve determinism, fail-closed safety, and conformance across targets.

## Development Setup

1. **Rust** (MSYS2 UCRT64 on Windows 11):
   ```powershell
   $env:PATH = "C:\msys64\ucrt64\bin;$env:PATH"
   cargo clippy --workspace -- -D warnings
   cargo test --workspace
   ```
2. **Conformance Suite (`pidgin-testbed`)**:
   ```powershell
   cd pidgin-testbed
   cargo run -- cases --target cli --pgn ..\target\debug\pgn.exe
   cargo run -- cases --target pysdk --pgn ..\target\debug\pgn.exe
   ```
3. **Python Packages** (use `uv`, never `pip`):
   ```powershell
   cd python/pidgin-python
   uv run pytest
   ```
4. **Go & TypeScript SDKs**:
   ```powershell
   cd sdk/go && go test ./... && go vet ./...
   cd sdk/typescript && pnpm exec tsc
   ```

## Pull Request Guidelines

- Keep protocol parsing and safety logic in `crates/pidgin-protocol`; adapters and SDKs must remain thin wrappers.
- Add a regression case under `pidgin-testbed/cases/` for any bug fix in parsing, validation, resolution, or safety rules.
- Ensure `cargo clippy --workspace -- -D warnings` and `pgn-sim cases` pass before submitting.
