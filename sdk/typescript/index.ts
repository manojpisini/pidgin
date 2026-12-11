import { execFileSync } from "node:child_process";

export interface SafetyResult {
  allowed: boolean;
  blocked: boolean;
  fired_rules: string[];
  human_required: boolean;
  effective_risk: string;
}

export class PidginClient {
  constructor(private readonly binary = "pgn", private readonly host = ".") {}

  private runJson<T>(args: string[]): T {
    const out = execFileSync(this.binary, args, { encoding: "utf-8" });
    return JSON.parse(out) as T;
  }

  check(packetPath: string): { valid: boolean; errors: string[]; safety: SafetyResult } {
    return this.runJson(["check", packetPath, "--host", this.host, "--json"]);
  }

  explain(packetPath: string): { would_pass: boolean; policy_sha256: string; findings: unknown[] } {
    return this.runJson(["explain", packetPath, "--host", this.host, "--json"]);
  }

  negotiate(): Record<string, unknown> {
    return this.runJson(["negotiate", "--json"]);
  }

  verifyLedger(): { valid: boolean; entries: number; head_hash: string } {
    return this.runJson(["verify-ledger", "--host", this.host, "--json"]);
  }
}
