package main

import (
	"fmt"
	"strconv"
)

func main() {
	m := make(map[string]int64)
	for i := int64(0); i < 100000; i++ {
		m["k_"+strconv.FormatInt(i, 10)] = i
	}
	var sum int64
	for j := int64(0); j < 100000; j++ {
		sum += m["k_"+strconv.FormatInt(j, 10)]
	}
	fmt.Println(sum)
}
