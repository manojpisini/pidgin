# pidgin-cli (`pgn`)

Deterministic, local-first CLI for validating, safety-gating, resolving, expanding, and signing Pidgin `.pgn` agent handoff packets.

## Installation

```sh
cargo install pidgin-cli
```

## Quick Start

```sh
pgn init --host .
pgn keygen --host .
pgn check packet.pgn --host . --format json
pgn expand packet.pgn --host . --format json
pgn explain packet.pgn --host . --format json
```

## Persistent Zero-Spawn Mode

```sh
pgn stdio-server --host .
```

Reads newline-delimited JSON requests (`{"op":"check"|"expand"|"parse"|"canonical","packet":"..."}`) from `stdin` and writes one JSON response per line.

## Exit Codes

- `0`: Allowed / Expanded
- `1`: Parse, syntax, or schema validation error
- `2`: Blocked by Safety Gate (`SG-1`–`SG-9`)
- `3`: Unresolved required reference (`SG-8`)
- `4`: Host `.pidgin/` configuration error
- `5`: Runtime or I/O error
