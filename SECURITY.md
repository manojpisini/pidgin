# Security Policy

## Reporting a Vulnerability

If you discover a security issue in Pidgin — including safety-gate (`SG-1`–`SG-9`) bypasses, path-traversal escapes (`SG-4`), approval-binding flaws (`SG-9`), receipt/signature verification bugs, or parser panics — please report it responsibly:

- **Email**: `manojpisini.dev@gmail.com`
- **GitHub**: Open a private Security Advisory on the repository rather than a public issue.

Please include:
1. A minimal `.pgn` packet or host `.pidgin/` configuration reproducing the issue.
2. Expected vs. actual exit code, rule ID, and expanded output.
3. Your platform (OS, Rust toolchain, `pgn --version --json`).

## Security Design Guarantees

- **Fail-closed core**: Ambiguous, malformed, or unresolvable packets never produce executable output.
- **Zero-network core**: `pidgin-protocol` makes no outbound network calls.
- **Note isolation (`SG-7`)**: The `note` field is treated as opaque data and never interpreted by validation, safety, or routing stages.
- **Cryptographic receipts**: Receipts commit to raw packet hash, `policy_sha256`, and resolved file digests, with optional HMAC-SHA256 and Ed25519 (`ed25519-dalek`) signatures.
- **Supply chain**: Python releases use GitHub Actions OIDC Trusted Publishing and PEP 740 build attestations.
