import { execFileSync } from "node:child_process";

export interface SafetyResult {
  allowed: boolean;
  blocked: boolean;
  fired_rules: string[];
  human_required: boolean;
  effective_risk: string;
}

export interface CheckResponse {
  schema: number;
  ok: boolean;
  exit: number;
  stage?: string;
  rule?: string | null;
  valid: boolean;
  errors: string[];
  safety: SafetyResult;
  policy_sha256?: string;
}

export interface ExpandResponse {
  schema: number;
  ok: boolean;
  exit: number;
  expanded: Record<string, unknown>;
  route?: Record<string, unknown>;
}

export interface ExplainResponse {
  would_pass: boolean;
  policy_sha256: string;
  findings: unknown[];
}

export interface VersionInfo {
  core: string;
  cli: string;
  protocol: number;
  core_version: string;
  protocol_version: string;
}

export interface LedgerVerifyResponse {
  valid: boolean;
  entries: number;
  head_hash: string;
}

export class PidginError extends Error {
  constructor(
    public readonly exitCode: number,
    message: string,
    public readonly stage?: string,
    public readonly rule?: string | null,
    public readonly errors: string[] = [],
  ) {
    super(message);
    this.name = "PidginError";
  }
}

export class ValidationFailedError extends PidginError {}
export class SafetyBlockedError extends PidginError {}
export class UnresolvedReferenceError extends PidginError {}
export class ConfigError extends PidginError {}
export class RuntimeFailureError extends PidginError {}

function mapError(exitCode: number, payload: Record<string, unknown>): PidginError {
  const stage = typeof payload.stage === "string" ? payload.stage : undefined;
  const rule = typeof payload.rule === "string" ? payload.rule : null;
  const errs = Array.isArray(payload.errors) ? payload.errors.map(String) : [];
  const msg = errs.join("; ") || (rule ? `blocked by ${rule}` : `pgn failed with exit ${exitCode}`);

  switch (exitCode) {
    case 1:
      return new ValidationFailedError(exitCode, msg, stage, rule, errs);
    case 2:
      return new SafetyBlockedError(exitCode, msg, stage, rule, errs);
    case 3:
      return new UnresolvedReferenceError(exitCode, msg, stage, rule, errs);
    case 4:
      return new ConfigError(exitCode, msg, stage, rule, errs);
    default:
      return new RuntimeFailureError(exitCode, msg, stage, rule, errs);
  }
}

export class PidginClient {
  constructor(
    private readonly binary = "pgn",
    private readonly host = ".",
    private readonly timeoutMs = 10_000,
  ) {}

  private runJson<T = Record<string, unknown>>(args: string[], stdinText?: string): T {
    try {
      const out = execFileSync(this.binary, args, {
        encoding: "utf-8",
        input: stdinText,
        timeout: this.timeoutMs,
      });
      return JSON.parse(out) as T;
    } catch (err: unknown) {
      const e = err as { status?: number; stdout?: string | Buffer; stderr?: string | Buffer; message?: string };
      const exitCode = typeof e.status === "number" ? e.status : 5;
      const stdout = typeof e.stdout === "string" ? e.stdout : e.stdout?.toString("utf-8") ?? "";
      if (stdout.trim().length > 0) {
        try {
          const parsed = JSON.parse(stdout) as Record<string, unknown>;
          throw mapError(exitCode, parsed);
        } catch (inner) {
          if (inner instanceof PidginError) throw inner;
        }
      }
      const stderr = typeof e.stderr === "string" ? e.stderr : e.stderr?.toString("utf-8") ?? "";
      throw new RuntimeFailureError(exitCode, stderr.trim() || e.message || "pgn execution failed");
    }
  }

  check(packetPath: string): CheckResponse {
    const res = this.runJson<CheckResponse & Record<string, unknown>>([
      "check",
      packetPath,
      "--host",
      this.host,
      "--format",
      "json",
    ]);
    if (!res.ok) throw mapError(res.exit || 1, res);
    return res;
  }

  checkText(packetText: string): CheckResponse {
    const res = this.runJson<CheckResponse & Record<string, unknown>>(
      ["check", "-", "--host", this.host, "--format", "json"],
      packetText,
    );
    if (!res.ok) throw mapError(res.exit || 1, res);
    return res;
  }

  expand(packetPath: string): ExpandResponse {
    const res = this.runJson<ExpandResponse & Record<string, unknown>>([
      "expand",
      packetPath,
      "--host",
      this.host,
      "--format",
      "json",
    ]);
    if (!res.ok || !res.expanded) throw mapError(res.exit || 5, res);
    return res;
  }

  expandText(packetText: string): ExpandResponse {
    const res = this.runJson<ExpandResponse & Record<string, unknown>>(
      ["expand", "-", "--host", this.host, "--format", "json"],
      packetText,
    );
    if (!res.ok || !res.expanded) throw mapError(res.exit || 5, res);
    return res;
  }

  resolve(packetPath: string): Record<string, unknown> {
    return this.runJson(["resolve", packetPath, "--host", this.host, "--format", "json"]);
  }

  resolveText(packetText: string): Record<string, unknown> {
    return this.runJson(["resolve", "-", "--host", this.host, "--format", "json"], packetText);
  }

  measure(packetPath: string): Record<string, unknown> {
    return this.runJson(["measure", packetPath, "--host", this.host, "--format", "json"]);
  }

  measureText(packetText: string): Record<string, unknown> {
    return this.runJson(["measure", "-", "--host", this.host, "--format", "json"], packetText);
  }

  explain(packetPath: string): ExplainResponse {
    return this.runJson(["explain", packetPath, "--host", this.host, "--format", "json"]);
  }

  explainText(packetText: string): ExplainResponse {
    return this.runJson(["explain", "-", "--host", this.host, "--format", "json"], packetText);
  }

  version(): VersionInfo {
    return this.runJson(["version", "--format", "json"]);
  }

  doctor(): Record<string, unknown> {
    return this.runJson(["doctor", "--host", this.host, "--format", "json"]);
  }

  negotiate(): Record<string, unknown> {
    return this.runJson(["negotiate", "--format", "json"]);
  }

  verifyLedger(): LedgerVerifyResponse {
    return this.runJson(["verify-ledger", "--host", this.host, "--format", "json"]);
  }
}
