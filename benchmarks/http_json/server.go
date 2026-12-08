package main

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"sync/atomic"
)

func main() {
	var seq atomic.Int64
	mux := http.NewServeMux()
	srv := &http.Server{Addr: "127.0.0.1:18992", Handler: mux}
	mux.HandleFunc("/__stop", func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "seq": seq.Load()})
		go func() { _ = srv.Shutdown(context.Background()) }()
	})
	mux.HandleFunc("/", func(w http.ResponseWriter, r *http.Request) {
		n := seq.Add(1)
		w.Header().Set("Content-Type", "application/json")
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "seq": n})
	})
	fmt.Println("READY")
	_ = srv.ListenAndServe()
}
