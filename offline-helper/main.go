// Thin, one-operation adapter to the public qrypt driver. Stdin/stdout are
// private pipes to quark-core. Never print the request, URL or raw errors.
package main

import (
	"context"
	"encoding/json"
	"errors"
	"github.com/yinzhenyu/qrypt/pkg/drive"
	"github.com/yinzhenyu/qrypt/pkg/drivers/quark"
	"io"
	"net/url"
	"os"
	"regexp"
	"strings"
	"time"
)

type request struct {
	Op         string
	Cookie     string
	Magnet     string
	Folder     string
	Task       string
	Parent     string
	Root       string
	Largest    int
	Selected   []int
	Manifest   string
	Confirm    bool
	Accelerate bool
}
type result map[string]any

var ident = regexp.MustCompile("^[a-zA-Z0-9_-]{1,160}$")
var hash = regexp.MustCompile("(?i)^urn:btih:([0-9a-f]{40}|[a-z2-7]{32})$")

func magnet(s string) string {
	if len(s) > 16384 {
		return ""
	}
	u, e := url.Parse(strings.TrimSpace(s))
	if e != nil || u.Scheme != "magnet" {
		return ""
	}
	for _, xt := range u.Query()["xt"] {
		if hash.MatchString(xt) {
			return "magnet:?xt=" + xt
		}
	}
	return ""
}
func failure(err error) result {
	if errors.Is(err, quark.ErrChangedSelection) {
		return result{"error": "selection_changed"}
	}
	var oe *drive.OfflineError
	if errors.As(err, &oe) {
		return result{"error": oe.Code, "retryable": oe.Retryable}
	}
	if errors.Is(err, drive.ErrOfflineInspectPending) {
		return result{"error": "pending", "retryable": true}
	}
	if errors.Is(err, context.DeadlineExceeded) {
		return result{"error": "timeout"}
	}
	return result{"error": "provider_failure"}
}
func run(ctx context.Context, in request) result {
	req := drive.OfflineDownloadRequest{SourceKind: drive.OfflineSourceMagnet, Source: magnet(in.Magnet), DestinationID: in.Folder, Accelerated: in.Accelerate}
	switch in.Op {
	case "inspect", "save":
		if req.Source == "" {
			return result{"error": "invalid_magnet"}
		}
		if in.Op == "save" && (!in.Confirm || !ident.MatchString(in.Folder)) {
			return result{"error": "confirmation_required"}
		}
		if in.Largest < 0 || in.Largest > 10000 {
			return result{"error": "bad_selection"}
		}
		if (in.Selected != nil || in.Manifest != "") && (len(in.Selected) == 0 || len(in.Selected) > 10000 || len(in.Manifest) != 64 || in.Largest != 0) {
			return result{"error": "bad_selection"}
		}
		if in.Largest > 0 {
			req.Selection = drive.OfflineSelection{Mode: drive.OfflineSelectionLargest, Largest: in.Largest}
		}
	case "status":
		if (in.Parent != "" && !ident.MatchString(in.Parent)) || (in.Root != "" && (!ident.MatchString(in.Root) || in.Parent == "")) {
			return result{"error": "bad_layout"}
		}
		if !ident.MatchString(in.Task) {
			return result{"error": "bad_task"}
		}
	default:
		return result{"error": "bad_action"}
	}
	if in.Cookie == "" {
		return result{"error": "login_required"}
	}
	d := quark.New(in.Cookie, quark.Options{})
	defer d.Drop(context.Background())
	if err := d.Init(ctx); err != nil {
		return result{"error": "session_rejected"}
	}
	if in.Op == "inspect" {
		preview, err := d.InspectOfflineDownload(ctx, req)
		if err != nil {
			return failure(err)
		}
		return result{"title": preview.Title, "size": preview.TotalSize, "files": preview.Files, "instant": preview.InstantSave, "manifest": quark.Manifest(preview.Files)}
	}
	var task drive.OfflineDownload
	var err error
	if in.Op == "status" {
		if in.Parent != "" {
			d.RestoreOfflineLayout(drive.OfflineLayout{TaskID: in.Task, RootID: in.Root, ParentID: in.Parent})
		}
		task, err = d.GetOfflineDownload(ctx, in.Task)
	} else {
		task, err = d.CreateExact(ctx, req, in.Manifest, in.Selected)
	}
	if err != nil {
		return failure(err)
	}
	res := result{"task": task.ID, "state": task.State, "layoutResolved": task.Available, "files": task.Files, "percent": task.Progress.Percent, "root": task.RemoteID, "parent": task.Destination, "accelerated": false}
	if in.Op == "status" {
		res["parent"] = in.Parent
		res["root"] = in.Root
	}
	if in.Op != "save" {
		return res
	}
	// Wait only for a short staging interval. Never create a second task to retry.
	for n := 0; (n == 0 || !task.Available) && n < 5 && task.ID != "" && task.State != drive.OfflineStateFailed && task.State != drive.OfflineStateCanceled; n++ {
		select {
		case <-ctx.Done():
			return res
		case <-time.After(time.Second):
		}
		t, e := d.GetOfflineDownload(ctx, task.ID)
		if e != nil {
			break
		}
		if !t.Available && task.Available && t.State != drive.OfflineStateFailed && t.State != drive.OfflineStateCanceled {
			t.Files = task.Files
			t.Available = true
		}
		task = t
		res["state"] = t.State
		res["layoutResolved"] = t.Available
		res["files"] = t.Files
		res["percent"] = t.Progress.Percent
	}
	if in.Accelerate && task.Available && len(task.Files) == 1 && task.Files[0].RemoteID != "" {
		target, e := d.OfflineDownloadURL(ctx, drive.OfflineFetchRequest{ID: task.ID, Files: task.Files, Accelerated: true})
		if e == nil && strings.HasPrefix(target.URL, "https://") {
			res["_target"] = result{"url": target.URL, "fid": task.Files[0].RemoteID, "size": task.Files[0].Size, "ua": target.Headers["User-Agent"]}
			res["accelerated"] = true
		}
	}
	return res
}
func main() {
	var in request
	if json.NewDecoder(io.LimitReader(os.Stdin, 512<<10)).Decode(&in) != nil {
		os.Exit(2)
	}
	ctx, cancel := context.WithTimeout(context.Background(), 55*time.Second)
	defer cancel()
	out := run(ctx, in)
	json.NewEncoder(os.Stdout).Encode(out)
}
