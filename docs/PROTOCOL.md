# Pidgin Protocol Reference (`v1`)

## 1. Packet Grammar

A `.pgn` packet is UTF-8 line-oriented text starting with a directive header followed by `key=value` fields:

```text
packet      := (comment | blank)* header (kv | comment | blank)*
header      := directive WS ident NL
directive   := "@run" | "@result" | "@approval" | "@context" | "@delegate" | "@batch" | "@cancel" | "@progress" | "@error"
kv          := key "=" value NL         # no spaces around '='; no inline comments
key         := [a-z][a-z0-9_]*
value       := bare | quoted | number | bool | list
bare        := [A-Za-z0-9_.:/#@-]+
quoted      := '"' (char | escape)* '"'
number      := [0-9]+
bool        := "yes" | "no"
list        := "[" (value ("," value)*)? "]"
comment     := "#" any* NL              # full-line comments only
```

### Structural Constraints (Enforced by Lexer & Parser)
- Maximum packet size: `1 MiB`
- Maximum fields: `100`
- Maximum field length: `10,000` characters
- Duplicate keys are rejected (`exit 1`)
- Spaces around `=`, nested lists, inline `#` comments, NUL bytes, and unterminated quotes are rejected (`exit 1`)

---

## 2. Canonical Form & Hashing

`PgnPacket::canonicalize()` produces a deterministic byte representation for hashing and signature binding:
- Preserves header `@<directive> <run_id>`
- Sorts fields lexicographically by key (`BTreeMap` order)
- Strips comments and blank lines
- Normalizes list spacing (`[a,b,c]`)

`canonical_sha256()` computes the lowercase hex SHA-256 of `canonicalize()`.

---

## 3. Built-in Reference Namespaces

| Namespace | Purpose |
|-----------|---------|
| `file:` | Host-relative file path (canonicalized & checked against `SG-4` and `SG-8`) |
| `folder:` | Host-relative directory path (canonicalized & checked against `SG-4`) |
| `blob:` | Content-addressed blob (`blob:sha256:<hex>` or `blake3:<hex>`) |
| `ep:` | Entity pointer |
| `rb:` | Rollback snapshot reference |
| `ledger:` | Audit ledger entry |
| `claim:` | Config/property claim |
| `policy:` | Policy document reference |
| `skill:` | Skill/capability definition |
| `wf:` | Workflow reference |
| `dash:` | Dashboard/view reference |
| `queue:` | Named queue reference |
| `mem:` | Tiered memory reference (`working`, `episodic`, `semantic`) |

---

## 4. Machine-Readable JSON Contract (`schema: 1`)

All `pgn` CLI commands support `--format json` (or `--json`) and `-` for stdin input.

### `pgn version --format json`
```json
{
  "core": "0.1.12",
  "cli": "0.2.1",
  "protocol": 1,
  "core_version": "0.1.12",
  "protocol_version": "1.0"
}
```

### `pgn check <file|-> --host <dir> --format json`
```json
{
  "schema": 1,
  "ok": true,
  "exit": 0,
  "stage": "ok",
  "rule": null,
  "valid": true,
  "errors": [],
  "safety": {
    "allowed": true,
    "blocked": false,
    "fired_rules": [],
    "human_required": false,
    "effective_risk": "low"
  }
}
```

### `pgn expand <file|-> --host <dir> --format json`
```json
{
  "schema": 1,
  "ok": true,
  "exit": 0,
  "expanded": { "...": "..." }
}
```

---

## 5. Exit Code Contract

| Exit Code | Stage / Meaning |
|-----------|-----------------|
| `0` | Allowed / Expanded |
| `1` | Lex, Parse, Syntax, or Schema Validation Error |
| `2` | Safety Gate (`SG-1`–`SG-9`) or Policy Block |
| `3` | Unresolved Required Reference (`SG-8`) |
| `4` | Host Configuration Error (`.pidgin/*.yaml`) |
| `5` | Runtime, Audit Log, or I/O Failure |
