package main

import "fmt"

func collatzSteps(n int64) int64 {
	var steps int64
	for n > 1 {
		if n%2 == 0 {
			n /= 2
		} else {
			n = n*3 + 1
		}
		steps++
	}
	return steps
}

func main() {
	var total int64
	for i := int64(1); i <= 200000; i++ {
		total += collatzSteps(i)
	}
	fmt.Println(total)
}
