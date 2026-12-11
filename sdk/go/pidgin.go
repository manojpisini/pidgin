package pidgin

import (
	"encoding/json"
	"os/exec"
)

type SafetyResult struct {
	Allowed       bool     `json:"allowed"`
	Blocked       bool     `json:"blocked"`
	FiredRules    []string `json:"fired_rules"`
	HumanRequired bool     `json:"human_required"`
	EffectiveRisk string   `json:"effective_risk"`
}

type CheckResponse struct {
	Valid  bool         `json:"valid"`
	Errors []string     `json:"errors"`
	Safety SafetyResult `json:"safety"`
}

type Client struct {
	Binary string
	Host   string
}

func NewClient(host string) *Client {
	return &Client{Binary: "pgn", Host: host}
}

func (c *Client) Check(packetPath string) (*CheckResponse, error) {
	cmd := exec.Command(c.Binary, "check", packetPath, "--host", c.Host, "--json")
	out, err := cmd.Output()
	var resp CheckResponse
	if len(out) > 0 {
		if jerr := json.Unmarshal(out, &resp); jerr == nil {
			return &resp, err
		}
	}
	return nil, err
}

func (c *Client) Negotiate() (map[string]any, error) {
	cmd := exec.Command(c.Binary, "negotiate", "--json")
	out, err := cmd.Output()
	if err != nil {
		return nil, err
	}
	var m map[string]any
	return m, json.Unmarshal(out, &m)
}
