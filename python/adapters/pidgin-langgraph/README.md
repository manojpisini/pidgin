# pidgin-langgraph

LangGraph gate nodes and conditional routing helpers backed by `pidgin-python` (`pgn` core).

```sh
uv add pidgin-langgraph
```

Enforces that no graph edge transitions past a Pidgin gate node unless `pgn` returns `ok=True` (`exit=0`).
