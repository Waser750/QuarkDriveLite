package main

import (
	"context"
	"strings"
	"testing"
)

func TestNormalize(t *testing.T) {
	const m = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567"
	if magnet(m+"&dn=test&tr=https://example.org") != m {
		t.Fatal("unexpected metadata")
	}
	for _, v := range []string{"", "https://example.org", m + "x", m + strings.Repeat("a", 17000), "magnet:?xt=urn:btih:abc"} {
		if magnet(v) != "" {
			t.Fatal("accepted invalid input")
		}
	}
}
func TestGuard(t *testing.T) {
	const m = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567"
	for _, tc := range []struct {
		r    request
		code string
	}{
		{request{Op: "save", Magnet: m, Folder: "0"}, "confirmation_required"},
		{request{Op: "save", Magnet: m, Confirm: true, Folder: "../"}, "confirmation_required"},
		{request{Op: "status", Task: "/"}, "bad_task"},
		{request{Op: "status", Task: "123", Parent: "../"}, "bad_layout"},
		{request{Op: "inspect", Magnet: m}, "login_required"},
		{request{Op: "save", Magnet: m, Folder: "0", Confirm: true, Largest: -1}, "bad_selection"},
		{request{Op: "remove"}, "bad_action"},
	} {
		if x := run(context.Background(), tc.r)["error"]; x != tc.code {
			t.Fatalf("got %v, wanted %v", x, tc.code)
		}
	}
}
