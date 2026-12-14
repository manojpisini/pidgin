# pidgin-pydantic

Typed Pydantic v2 models (`PgnPacket`, `PgnBaseModel`) and canonical `.pgn` serializer that delegate authoritative validation and safety gating to `pidgin_runtime.Pidgin`.

```sh
uv add pidgin-pydantic
```

```python
from pidgin_pydantic.model import PgnPacket

pkt = PgnPacket.from_pgn(packet_text)
verdict = pkt.validate_with_core(host=".")
```
