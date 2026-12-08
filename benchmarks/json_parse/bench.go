package main

import (
	"encoding/json"
	"fmt"
)

type Pet struct {
	ID         string `json:"id"`
	Name       string `json:"name"`
	Category   string `json:"category"`
	PriceCents int64  `json:"price_cents"`
	Available  bool   `json:"available"`
}

func main() {
	payload := []byte(`{"id":"pet-42","name":"Luna","category":"cat","price_cents":12500,"available":true}`)
	var total int64
	for i := 0; i < 20000; i++ {
		var p Pet
		if err := json.Unmarshal(payload, &p); err == nil {
			total += p.PriceCents
		}
	}
	fmt.Println(total)
}
