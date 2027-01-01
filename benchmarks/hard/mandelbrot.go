package main

import (
	"fmt"
	"os"
	"strconv"
)

func main() {
	n := 100
	if len(os.Args) > 1 {
		n, _ = strconv.Atoi(os.Args[1])
	}
	inside, mark := 0, 0
	for y := 0; y < n; y++ {
		b := 2.0*float64(y)/float64(n) - 1.0
		for x := 0; x < n; x++ {
			a := 2.0*float64(x)/float64(n) - 1.5
			r, i, steps := 0.0, 0.0, 0
			for steps < 50 && float64(r*r)+float64(i*i) <= 4.0 {
				t := float64(float64(r*r)-float64(i*i)) + a
				i = float64(2.0*r*i) + b
				r = t
				steps++
			}
			if steps == 50 {
				inside++
			}
			mark = (mark*31 + steps) % 1000003
		}
	}
	fmt.Println(inside, mark)
}
