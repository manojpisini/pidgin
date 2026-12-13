package pidgin

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"os/exec"
	"strings"
	"time"
)

const DefaultTimeout = 10 * time.Second

type SafetyResult struct {
	Allowed       bool     `json:"allowed"`
	Blocked       bool     `json:"blocked"`
	FiredRules    []string `json:"fired_rules"`
	HumanRequired bool     `json:"human_required"`
	EffectiveRisk string   `json:"effective_risk"`
}

type CheckResponse struct {
	Schema       int          `json:"schema"`
	Ok           bool         `json:"ok"`
	Exit         int          `json:"exit"`
	Stage        string       `json:"stage,omitempty"`
	Rule         string       `json:"rule,omitempty"`
	Valid        bool         `json:"valid"`
	Errors       []string     `json:"errors"`
	Safety       SafetyResult `json:"safety"`
	PolicySHA256 string       `json:"policy_sha256,omitempty"`
}

type ExpandResponse struct {
	Schema   int            `json:"schema"`
	Ok       bool           `json:"ok"`
	Exit     int            `json:"exit"`
	Expanded map[string]any `json:"expanded,omitempty"`
	Route    map[string]any `json:"route,omitempty"`
}

type ExplainResponse struct {
	WouldPass    bool             `json:"would_pass"`
	PolicySHA256 string           `json:"policy_sha256"`
	Findings     []map[string]any `json:"findings"`
}

type VersionInfo struct {
	Core            string `json:"core"`
	CLI             string `json:"cli"`
	Protocol        int    `json:"protocol"`
	CoreVersion     string `json:"core_version"`
	ProtocolVersion string `json:"protocol_version"`
}

type LedgerVerifyResponse struct {
	Valid    bool   `json:"valid"`
	Entries  int    `json:"entries"`
	HeadHash string `json:"head_hash"`
}

// PidginError represents a typed failure returned by the Pidgin core runtime.
type PidginError struct {
	ExitCode int
	Stage    string
	Rule     string
	Errors   []string
	Message  string
}

func (e *PidginError) Error() string {
	if e.Rule != "" {
		return fmt.Sprintf("pidgin exit %d (%s): %s", e.ExitCode, e.Rule, e.Message)
	}
	return fmt.Sprintf("pidgin exit %d: %s", e.ExitCode, e.Message)
}

type Client struct {
	Binary  string
	Host    string
	Timeout time.Duration
}

func NewClient(host string) *Client {
	if host == "" {
		host = "."
	}
	return &Client{Binary: "pgn", Host: host, Timeout: DefaultTimeout}
}

func (c *Client) timeout() time.Duration {
	if c.Timeout <= 0 {
		return DefaultTimeout
	}
	return c.Timeout
}

func (c *Client) runRaw(ctx context.Context, stdinText string, args ...string) ([]byte, int, error) {
	ctx, cancel := context.WithTimeout(ctx, c.timeout())
	defer cancel()

	cmd := exec.CommandContext(ctx, c.Binary, args...)
	if stdinText != "" {
		cmd.Stdin = strings.NewReader(stdinText)
	}
	var stdout, stderr bytes.Buffer
	cmd.Stdout = &stdout
	cmd.Stderr = &stderr

	err := cmd.Run()
	exitCode := 0
	if err != nil {
		var exitErr *exec.ExitError
		if errors.As(err, &exitErr) {
			exitCode = exitErr.ExitCode()
		} else {
			return nil, -1, &PidginError{ExitCode: 5, Stage: "runtime", Message: err.Error()}
		}
	}
	if stdout.Len() == 0 && exitCode != 0 {
		msg := strings.TrimSpace(stderr.String())
		if msg == "" {
			msg = fmt.Sprintf("pgn failed with exit code %d", exitCode)
		}
		return nil, exitCode, &PidginError{ExitCode: exitCode, Message: msg}
	}
	return stdout.Bytes(), exitCode, nil
}

func (c *Client) runJSON(ctx context.Context, stdinText string, out any, args ...string) error {
	raw, exitCode, err := c.runRaw(ctx, stdinText, args...)
	if err != nil {
		return err
	}
	if jerr := json.Unmarshal(raw, out); jerr != nil {
		return &PidginError{ExitCode: 5, Stage: "decode", Message: jerr.Error()}
	}
	if exitCode != 0 {
		return &PidginError{ExitCode: exitCode, Message: fmt.Sprintf("pgn exited with %d", exitCode)}
	}
	return nil
}

func (c *Client) Check(packetPath string) (*CheckResponse, error) {
	return c.checkInternal(context.Background(), "", packetPath)
}

func (c *Client) CheckText(packetText string) (*CheckResponse, error) {
	return c.checkInternal(context.Background(), packetText, "-")
}

func (c *Client) checkInternal(ctx context.Context, stdinText, target string) (*CheckResponse, error) {
	raw, exitCode, err := c.runRaw(ctx, stdinText, "check", target, "--host", c.Host, "--format", "json")
	if err != nil && len(raw) == 0 {
		return nil, err
	}
	var resp CheckResponse
	if jerr := json.Unmarshal(raw, &resp); jerr != nil {
		return nil, &PidginError{ExitCode: 5, Stage: "decode", Message: jerr.Error()}
	}
	if exitCode != 0 || !resp.Ok {
		msg := strings.Join(resp.Errors, "; ")
		if msg == "" && resp.Rule != "" {
			msg = "blocked by " + resp.Rule
		}
		return &resp, &PidginError{
			ExitCode: exitCode,
			Stage:    resp.Stage,
			Rule:     resp.Rule,
			Errors:   resp.Errors,
			Message:  msg,
		}
	}
	return &resp, nil
}

func (c *Client) Expand(packetPath string) (*ExpandResponse, error) {
	return c.expandInternal(context.Background(), "", packetPath)
}

func (c *Client) ExpandText(packetText string) (*ExpandResponse, error) {
	return c.expandInternal(context.Background(), packetText, "-")
}

func (c *Client) expandInternal(ctx context.Context, stdinText, target string) (*ExpandResponse, error) {
	var resp ExpandResponse
	if err := c.runJSON(ctx, stdinText, &resp, "expand", target, "--host", c.Host, "--format", "json"); err != nil {
		return nil, err
	}
	if !resp.Ok || resp.Expanded == nil {
		return nil, &PidginError{ExitCode: 5, Stage: "expand", Message: "missing expanded payload"}
	}
	return &resp, nil
}

func (c *Client) Resolve(packetPath string) (map[string]any, error) {
	var m map[string]any
	return m, c.runJSON(context.Background(), "", &m, "resolve", packetPath, "--host", c.Host, "--format", "json")
}

func (c *Client) ResolveText(packetText string) (map[string]any, error) {
	var m map[string]any
	return m, c.runJSON(context.Background(), packetText, &m, "resolve", "-", "--host", c.Host, "--format", "json")
}

func (c *Client) Measure(packetPath string) (map[string]any, error) {
	var m map[string]any
	return m, c.runJSON(context.Background(), "", &m, "measure", packetPath, "--host", c.Host, "--format", "json")
}

func (c *Client) MeasureText(packetText string) (map[string]any, error) {
	var m map[string]any
	return m, c.runJSON(context.Background(), packetText, &m, "measure", "-", "--host", c.Host, "--format", "json")
}

func (c *Client) Explain(packetPath string) (*ExplainResponse, error) {
	var resp ExplainResponse
	return &resp, c.runJSON(context.Background(), "", &resp, "explain", packetPath, "--host", c.Host, "--format", "json")
}

func (c *Client) ExplainText(packetText string) (*ExplainResponse, error) {
	var resp ExplainResponse
	return &resp, c.runJSON(context.Background(), packetText, &resp, "explain", "-", "--host", c.Host, "--format", "json")
}

func (c *Client) Version() (*VersionInfo, error) {
	var v VersionInfo
	return &v, c.runJSON(context.Background(), "", &v, "version", "--format", "json")
}

func (c *Client) Doctor() (map[string]any, error) {
	var m map[string]any
	return m, c.runJSON(context.Background(), "", &m, "doctor", "--host", c.Host, "--format", "json")
}

func (c *Client) Negotiate() (map[string]any, error) {
	var m map[string]any
	return m, c.runJSON(context.Background(), "", &m, "negotiate", "--format", "json")
}

func (c *Client) VerifyLedger() (*LedgerVerifyResponse, error) {
	var resp LedgerVerifyResponse
	return &resp, c.runJSON(context.Background(), "", &resp, "verify-ledger", "--host", c.Host, "--format", "json")
}
