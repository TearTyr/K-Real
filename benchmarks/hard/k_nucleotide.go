package main

import (
	"fmt"
	"os"
	"sort"
	"strconv"
)

func dna(n int) string {
	out := make([]byte, n)
	seed := 42
	for i := range out {
		seed = (seed*3877 + 29573) % 139968
		r := float64(seed) / 139968
		switch {
		case r < 0.302954942668:
			out[i] = 'A'
		case r < 0.5009432431601:
			out[i] = 'C'
		case r < 0.6984905497992:
			out[i] = 'G'
		default:
			out[i] = 'T'
		}
	}
	return string(out)
}

func pieces(all string, size int) map[string]int {
	counts := map[string]int{}
	for i := 0; i+size <= len(all); i++ {
		counts[all[i:i+size]]++
	}
	return counts
}

func main() {
	n := 1000
	if len(os.Args) > 1 {
		n, _ = strconv.Atoi(os.Args[1])
	}
	all := dna(n)
	for size := 1; size < 3; size++ {
		counts := pieces(all, size)
		names := []string{}
		for name := range counts {
			names = append(names, name)
		}
		sort.Slice(names, func(i, j int) bool {
			a, b := names[i], names[j]
			return counts[a] > counts[b] || counts[a] == counts[b] && a < b
		})
		for _, name := range names {
			fmt.Println(name, counts[name])
		}
	}
	for _, name := range []string{"GGT", "GGTA", "GGTATT", "GGTATTTTAATT", "GGTATTTTAATTTATAGT"} {
		fmt.Println(name, pieces(all, len(name))[name])
	}
}
