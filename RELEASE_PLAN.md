# Pidgin Release Plan

This checklist covers releasing Pidgin across GitHub, crates.io, PyPI, Go, C/C++, and WASM.

## 1. Pre-Release Verification Gate

```powershell
$env:PATH = "C:\msys64\ucrt64\bin;$env:PATH"
cargo clippy --workspace -- -D warnings
cargo test --workspace
cargo build --release -p pidgin-protocol -p pidgin-cli
cargo build --release -p pidgin-protocol --target wasm32-unknown-unknown

cd pidgin-testbed
cargo run -- cases --target cli --pgn ..\target\release\pgn.exe
cargo run -- cases --target pysdk --pgn ..\target\release\pgn.exe

cd ..\sdk\go && go test ./... && go vet ./...
cd ..\typescript && pnpm exec tsc
```

## 2. GitHub Push & Tagging

```powershell
git status
git push origin master
git tag -a v0.2.1 -m "Release v0.2.1"
git push origin v0.2.1
```

## 3. crates.io Publish Order

Publish `pidgin-protocol` first, wait for index propagation, then publish `pidgin-server` and `pidgin-cli`:

```powershell
cargo publish -p pidgin-protocol
cargo publish -p pidgin-server --manifest-path wrappers/pidgin-server/Cargo.toml
cargo publish -p pidgin-cli
```

## 4. PyPI Trusted Publishing (`pidgin-python` + Adapters)

1. On `pypi.org`, configure Trusted Publisher (GitHub Actions) for each package pointing to `.github/workflows/publish-python.yml` in `manojpisini/pidgin` with environment `pypi`:
   - `pidgin-python`
   - `pidgin-pydantic`
   - `pidgin-langgraph`
   - `pidgin-crewai`
   - `pidgin-deepagents`
2. Create a GitHub Release for `v0.2.1` (or dispatch `publish-python.yml` manually). The workflow builds wheels/sdists with `uv build` and publishes with PEP 740 attestations (`attestations: true`).
3. For manual local publishing with `uv` (never `pip`), set `UV_PUBLISH_TOKEN` in your environment (or Windows User Environment Variables) and run:
   ```powershell
   $env:UV_PUBLISH_TOKEN = "<your-pypi-token>"
   uv build
   uv publish
   ```
4. Build native wheels in `crates/pidgin-pyo3` with `maturin build --release` once `pyo3` is fetched.

## 5. Go Module & C/WASM Release Artifacts

- **Go**: Pushing tag `sdk/go/v0.1.0` (or `v0.2.1`) makes `github.com/manojpisini/pidgin/sdk/go` resolvable via `proxy.golang.org`.
- **C / C++**: Attach `include/pidgin.h` + `target/release/pidgin_protocol.dll` / `libpidgin_protocol.so` / `libpidgin_protocol.dylib` to the GitHub Release.
- **WASM**: Attach `target/wasm32-unknown-unknown/release/pidgin_protocol.wasm` to the GitHub Release.
