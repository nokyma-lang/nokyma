package main

import (
	"context"
	"encoding/json"
	"fmt"
	"net"
	"net/http"
	"os"
	"sync"
	"time"
)

type BenchOrder struct {
	SKU       string `json:"sku"`
	Qty       int    `json:"qty"`
	UnitCents int    `json:"unit_cents"`
}

type BenchOrderResp struct {
	OK         bool   `json:"ok"`
	Seq        int    `json:"seq"`
	TotalCents int    `json:"total_cents"`
	Backend    string `json:"backend"`
}

func main() {
	port := os.Getenv("BENCH_PORT")
	if port == "" {
		port = "18996"
	}
	addr := "127.0.0.1:" + port

	var mu sync.Mutex
	store := make(map[string]string, 256)
	count := 0

	var srv *http.Server
	mux := http.NewServeMux()
	mux.HandleFunc("/", func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		if r.URL.Path == "/__stop" {
			mu.Lock()
			seq := count
			mu.Unlock()
			w.WriteHeader(http.StatusOK)
			_ = json.NewEncoder(w).Encode(BenchOrderResp{
				OK:         true,
				Seq:        seq,
				TotalCents: 0,
				Backend:    "kv_tx",
			})
			go func() {
				time.Sleep(10 * time.Millisecond)
				_ = srv.Shutdown(context.Background())
			}()
			return
		}

		var ord BenchOrder
		if err := json.NewDecoder(r.Body).Decode(&ord); err != nil || ord.SKU == "" {
			mu.Lock()
			seq := count
			mu.Unlock()
			w.WriteHeader(http.StatusBadRequest)
			_ = json.NewEncoder(w).Encode(BenchOrderResp{
				OK:         false,
				Seq:        seq,
				TotalCents: 0,
				Backend:    "kv_tx",
			})
			return
		}

		total := ord.Qty * ord.UnitCents
		mu.Lock()
		count++
		seq := count
		store[fmt.Sprintf("ord:%d", seq)] = fmt.Sprintf("%s:%d", ord.SKU, total)
		mu.Unlock()

		w.WriteHeader(http.StatusCreated)
		_ = json.NewEncoder(w).Encode(BenchOrderResp{
			OK:         true,
			Seq:        seq,
			TotalCents: total,
			Backend:    "kv_tx",
		})
	})

	srv = &http.Server{Handler: mux}
	ln, err := net.Listen("tcp", addr)
	if err != nil {
		fmt.Fprintf(os.Stderr, "listen error: %v\n", err)
		os.Exit(1)
	}
	fmt.Println("READY")
	_ = srv.Serve(ln)
}
