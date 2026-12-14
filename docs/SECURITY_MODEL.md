# Pidgin Security Model

Pidgin is designed as a **fail-closed, zero-network** enforcement boundary between untrusted LLM-generated handoffs and privileged host execution.

---

## 1. Pipeline Stage Ordering & Isolation

1. **Lexer & Parser**: Pure in-memory tokenization with hard bounds (1 MiB, 100 fields, 10,000 chars/field).
2. **Syntax & Schema Validators**: Pure structural and registry-membership checks (`exit 1` on failure). Never reads target files.
3. **Safety Gate (`SG-1`–`SG-9`)**: Evaluates policy and action tiers (`exit 2` on block).
4. **Reference Resolver + Post-Resolution `SG-4`**: Canonicalizes paths, resolves symlinks/junctions, enforces host-root containment, and re-runs `SG-4` on every resolved path (`exit 2` on private path, `exit 3` on missing required input).
5. **Expander & Receipt Issuer**: Emits executable YAML only when all prior stages pass. Any error produces empty executable output.

---

## 2. Safety Rules (`SG-1` through `SG-9`)

| Rule | Guarantee |
|------|-----------|
| `SG-1` | **Contradiction**: Blocks if any action appears in both `do` and `deny`. |
| `SG-2` | **Human-Gated Action**: Blocks `human_gated` actions unless `human=yes`. |
| `SG-3` | **Forced Human Review**: Forces `human_required=true` when `risk=high` or `risk=crit`; blocks `human=no`. |
| `SG-4` | **Private Path Access**: Blocks `.env`, `.ssh/`, `*.pem`, and configured private patterns across `in`, `out`, and optional refs. |
| `SG-5` | **Unknown Workflow**: Blocks workflows not declared in `WORKFLOW_REGISTRY.yaml`. |
| `SG-6` | **Invalid Mode**: Blocks modes not listed in the workflow's `allowed_modes`. |
| `SG-7` | **Note Isolation**: `note` is opaque data; no pipeline stage parses or acts on its contents. |
| `SG-8` | **Unresolved Required Input**: Blocks expansion if any required input ref cannot be resolved (`exit 3`). |
| `SG-9` | **Critical-Risk Separation of Duty**: `risk=crit` requires a separate `@approval` packet bound to the exact `canonical_sha256` of the `@run` packet. |

---

## 3. Windows Path Hardening (`SG-4`)

`SG-4` normalizes and canonicalizes paths before matching private patterns, blocking:
- Traversal sequences (`docs/../.env`, `%2e%2e`)
- Symlinks and directory junctions pointing to private targets
- Case-insensitive variants (`.ENV`, `Docs/.env`)
- Windows 8.3 short names (e.g., `SECRET~1.ENV`)
- NTFS Alternate Data Streams (`.env::$DATA`)
- UNC / verbatim prefixes (`\\?\`, `\\.\`) and trailing dots/spaces

---

## 4. Monotonic Capability Attenuation & Receipts

- **Delegation (`@delegate`)**: Child packets cannot hold actions outside their parent's `do` set or drop parent `deny` constraints.
- **Anti-TOCTOU Receipts**: `HandoffReceipt` commits to `packet_sha256`, `policy_sha256`, and all resolved input SHA-256 digests, signed with HMAC-SHA256 and/or Ed25519 (`ed25519-dalek`). Any file modification between `check` and execution invalidates the receipt.
