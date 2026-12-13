package pidgin

import (
	"errors"
	"testing"
)

func TestNewClientDefaults(t *testing.T) {
	c := NewClient("")
	if c.Binary != "pgn" {
		t.Fatalf("expected binary pgn, got %q", c.Binary)
	}
	if c.Host != "." {
		t.Fatalf("expected host ., got %q", c.Host)
	}
}

func TestPidginErrorFormatting(t *testing.T) {
	err := &PidginError{ExitCode: 2, Rule: "SG-4", Message: "private path"}
	var pe *PidginError
	if !errors.As(err, &pe) {
		t.Fatal("expected errors.As to match *PidginError")
	}
	if pe.Error() != "pidgin exit 2 (SG-4): private path" {
		t.Fatalf("unexpected error string: %q", pe.Error())
	}
}
