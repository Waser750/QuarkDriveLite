package main

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"strings"
	"testing"

	"github.com/yinzhenyu/qrypt/pkg/drive"
	"github.com/yinzhenyu/qrypt/pkg/drivers/quark"
)

func TestAuditFailureMapping(t *testing.T) {
	for _, tc := range []struct {
		err  error
		code string
	}{
		{quark.ErrChangedSelection, "selection_changed"},
		{drive.ErrOfflineInspectPending, "pending"},
		{context.DeadlineExceeded, "timeout"},
		{errors.New("invalid input"), "provider_failure"},
	} {
		out := failure(fmt.Errorf("synthetic-private-marker: %w", tc.err))
		b, err := json.Marshal(out)
		if err != nil || strings.Contains(string(b), "synthetic-private-marker") || out["error"] != tc.code {
			t.Fatal("failure mapping or redaction changed")
		}
	}
}

func TestAuditMagnetMetadata(t *testing.T) {
	xt := "urn:btih:" + strings.Repeat("A", 32)
	if got := magnet("magnet:?xt=bad&xt=" + xt + "&dn=synthetic&tr=ignored"); got != "magnet:?xt="+xt {
		t.Fatal("metadata was retained or valid secondary XT discarded")
	}
	if magnet("magnet:?xt=urn:btih:"+strings.Repeat("0", 32)) != "" {
		t.Fatal("invalid base32 accepted")
	}
}

func TestAuditIncompleteSelection(t *testing.T) {
	const m = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567"
	manifest := strings.Repeat("a", 64)
	for _, in := range []request{
		{Manifest: manifest},
		{Selected: []int{2}},
		{Selected: []int{}},
		{Largest: 1, Manifest: manifest, Selected: []int{1}},
		{Selected: make([]int, 10001), Manifest: manifest},
		{Largest: 10001},
	} {
		in.Op = "save"
		in.Folder = "fake"
		in.Confirm = true
		in.Magnet = m
		if got := run(context.Background(), in)["error"]; got != "bad_selection" {
			t.Fatalf("expected validation before driver construction, got %v", got)
		}
	}
}
