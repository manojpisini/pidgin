# pidgin-python (`pidgin_runtime`)

Thin, zero-dependency Python runtime wrapper around the `pgn` protocol core.

## Installation

```sh
uv add pidgin-python
```

Requires the `pgn` CLI binary on `PATH` or via `PGN_BIN`.

## Usage

```python
from pidgin_runtime import Pidgin, SafetyBlocked

pgn = Pidgin(host=".")
try:
    verdict = pgn.check(packet_text)
    expanded = pgn.expand(packet_text)
except SafetyBlocked as exc:
    print(f"Blocked by {exc.rule}: {exc}")
```

`AsyncPidgin` provides the same surface using `asyncio` subprocesses. Every call passes packets over `stdin` (`-`) with scrubbed environment variables and raises typed exceptions (`ValidationFailed`, `SafetyBlocked`, `UnresolvedReference`, `ConfigError`, `RuntimeFailure`) on non-zero exits.
