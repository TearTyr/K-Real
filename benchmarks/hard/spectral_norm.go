package main

import (
	"fmt"
	"math"
	"os"
	"strconv"
)

func a(i, j int) float64 { return 1.0 / float64((i+j)*(i+j+1)/2+i+1) }

func multiply(v []float64, turned bool) []float64 {
	out := []float64{}
	for i := range v {
		sum := 0.0
		for j := range v {
			if turned {
				sum += float64(a(j, i) * v[j])
			} else {
				sum += float64(a(i, j) * v[j])
			}
		}
		out = append(out, sum)
	}
	return out
}

func main() {
	n := 100
	if len(os.Args) > 1 {
		n, _ = strconv.Atoi(os.Args[1])
	}
	u, v := make([]float64, n), []float64{}
	for i := range u {
		u[i] = 1.0
	}
	for i := 0; i < 10; i++ {
		v = multiply(multiply(u, false), true)
		u = multiply(multiply(v, false), true)
	}
	above, below := 0.0, 0.0
	for i := range u {
		above += float64(u[i] * v[i])
		below += float64(v[i] * v[i])
	}
	fmt.Printf("%.0f\n", math.Floor(math.Sqrt(above/below)*1000000000+0.5))
}
