from __future__ import annotations

import json
import sys

from .client import Pidgin


def main() -> int:
    if len(sys.argv) >= 2 and sys.argv[1] == "doctor":
        host = sys.argv[2] if len(sys.argv) >= 3 else "."
        pgn = Pidgin(host=host)
        print(json.dumps(pgn.doctor(), indent=2))
        return 0
    print("usage: python -m pidgin_runtime doctor [host]", file=sys.stderr)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
