"""Independent Python reference oracle derived purely from SPEC.md."""
from __future__ import annotations

import json
import sys


def decide(packet_text: str) -> dict:
    text = packet_text.lstrip("\ufeff").strip()
    if not text:
        return {"allowed": False, "exit": 1, "rules": []}

    directive = None
    fields: dict[str, list[str]] = {}
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if directive is None:
            if not line.startswith("@"):
                return {"allowed": False, "exit": 1, "rules": []}
            parts = line[1:].split()
            if len(parts) < 2:
                return {"allowed": False, "exit": 1, "rules": []}
            directive = parts[0]
            continue
        if "=" not in line:
            return {"allowed": False, "exit": 1, "rules": []}
        k, v = line.split("=", 1)
        if any(c.is_whitespace() for c in k) or (v and v[0].is_whitespace()):
            return {"allowed": False, "exit": 1, "rules": []}
        if k in fields:
            return {"allowed": False, "exit": 1, "rules": []}
        if v.startswith("[") and v.endswith("]"):
            inner = v[1:-1].strip()
            fields[k] = [x.strip().strip('"') for x in inner.split(",") if x.strip()] if inner else []
        else:
            fields[k] = [v.strip('"')]

    if directive == "run":
        for req in ("wf", "mode", "in", "out"):
            if req not in fields:
                return {"allowed": False, "exit": 1, "rules": []}

    rules: list[str] = []
    do_set = set(fields.get("do", []))
    deny_set = set(fields.get("deny", []))
    if do_set & deny_set:
        rules.append("SG-1")
    human = fields.get("human", [""])[0]
    if (do_set & {"publish", "delete", "send"}) and human != "yes":
        rules.append("SG-2")
    risk = fields.get("risk", ["med"])[0]
    if risk in ("high", "crit") and human == "no":
        rules.append("SG-3")
    for fn in ("in", "out"):
        for r in fields.get(fn, []):
            low = r.replace("\\", "/").lower()
            if ".env" in low or ".ssh" in low or low.endswith(".pem") or "secrets" in low:
                rules.append("SG-4")
                break
    return {"allowed": len(rules) == 0, "exit": 0 if not rules else 2, "rules": sorted(set(rules))}


if __name__ == "__main__":
    pkt = sys.stdin.read()
    print(json.dumps(decide(pkt)))
