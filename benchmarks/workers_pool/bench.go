package main

import (
	"fmt"
	"sync"
)

func main() {
	const n = 20000
	jobs := make(chan int64, 256)
	out := make(chan int64, 256)
	var wg sync.WaitGroup
	for w := 0; w < 4; w++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			for x := range jobs {
				out <- x*2 + 1
			}
		}()
	}
	go func() {
		for i := int64(0); i < n; i++ {
			jobs <- i
		}
		close(jobs)
	}()
	var sum int64
	for i := 0; i < n; i++ {
		sum += <-out
	}
	wg.Wait()
	fmt.Println(sum)
}
