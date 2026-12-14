# pidgin-sdk

TypeScript / Node.js SDK for the **Pidgin** agent handoff protocol (`pgn` CLI).

```ts
import { PidginClient, SafetyBlockedError } from "pidgin-sdk";

const client = new PidginClient("pgn", ".");
const res = client.checkText(packetText);
const expanded = client.expandText(packetText);
```
