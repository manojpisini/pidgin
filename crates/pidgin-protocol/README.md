# pidgin-protocol

Core Rust library for the **Pidgin** agent handoff protocol (`rlib` + C `cdylib` + `wasm32-unknown-unknown`).

## Features

- **Lexer & Parser (`winnow`)**: Strict `.pgn` parsing with hard bounds (1 MiB, 100 fields, 10,000 chars/field) and deterministic `canonicalize()` / `canonical_sha256()`.
- **Fail-Closed Safety Gate (`SG-1`–`SG-9`)**: Blocks contradictory actions, unapproved human-gated actions, private paths (`.env`, `.ssh/`, `*.pem`, Windows junctions/ADS/8.3 names), unknown workflows/modes, and unapproved `risk=crit` packets.
- **Anti-TOCTOU Receipts**: `issue_receipt` / `verify_receipt` with HMAC-SHA256 and Ed25519 (`ed25519-dalek`) signatures.
- **Zero-Network, Cached Core**: `RegistryCache` (`global_registry_cache()`) for `mtime`-invalidated `.pidgin/*.yaml` loading, RFC 8949 CBOR encoder, `.pgnb` bundles, and C ABI (`include/pidgin.h`).

## Usage

```rust
use pidgin_protocol::parser::parse_packet;
use pidgin_protocol::validator::syntax::validate_syntax;

let pkt = parse_packet("@run t.1\nwf=generic_review\nmode=draft\nin=[file:docs/a.md]\nout=[notes]\ndo=[draft]\ndeny=[publish]\nrisk=low\nhuman=yes")?;
assert!(validate_syntax(&pkt).is_empty());
println!("canonical sha256 = {}", pkt.canonical_sha256());
```

See the [repository documentation](https://github.com/manojpisini/pidgin) for the full protocol reference and security model.
