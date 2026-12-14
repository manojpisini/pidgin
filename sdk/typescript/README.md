# pidgin-sdk

TypeScript / Node.js SDK for the **Pidgin** deterministic agent handoff protocol (`pgn` CLI).

Pidgin replaces fragile natural-language agent handoffs with a compact `.pgn` packet that is parsed, schema-validated, and checked against 9 fail-closed safety rules (`SG-1`–`SG-9`) before execution — with zero LLM calls and zero network sockets in the core runtime.

## Installation

```sh
npm install pidgin-sdk
```

Requires the `pgn` CLI binary on `PATH` (install via `cargo install pidgin-cli` or download from [GitHub Releases](https://github.com/manojpisini/pidgin/releases)).

## Usage

```ts
import {
  PidginClient,
  SafetyBlockedError,
  ValidationFailedError,
} from "pidgin-sdk";

const client = new PidginClient("pgn", ".");

try {
  const verdict = client.checkText(packetText);
  const expanded = client.expandText(packetText);
  console.log(verdict.policy_sha256, expanded.expanded);
} catch (err) {
  if (err instanceof SafetyBlockedError) {
    console.error(`Blocked by ${err.rule}: ${err.message}`);
  } else if (err instanceof ValidationFailedError) {
    console.error(`Invalid packet: ${err.errors.join(", ")}`);
  }
}
```

## API Surface

- `check(path)` / `checkText(pgn)` — validate & run `SG-1`–`SG-9` safety gate
- `expand(path)` / `expandText(pgn)` — full pipeline expansion to executable JSON
- `resolve(path)` / `resolveText(pgn)` — resolve file/alias references
- `measure(path)` / `measureText(pgn)` — token & context budget estimate
- `explain(path)` / `explainText(pgn)` — policy diagnostics & minimal fix hints
- `version()`, `doctor()`, `negotiate()`, `verifyLedger()`

## Links

- [GitHub Repository](https://github.com/manojpisini/pidgin)
- [Protocol Reference](https://github.com/manojpisini/pidgin/blob/master/docs/PROTOCOL.md)
- [Security Model](https://github.com/manojpisini/pidgin/blob/master/docs/SECURITY_MODEL.md)
