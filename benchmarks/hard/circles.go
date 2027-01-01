package main

import (
	"fmt"
	"os"
	"strconv"
)

func main() {
	n := 1000
	if len(os.Args) > 1 {
		n, _ = strconv.Atoi(os.Args[1])
	}
	ways := [][]int{}
	seed := 42
	for i := 0; i < n; i++ {
		out := []int{}
		seed = seed * 16807 % 2147483647
		for k := seed / 65536 % 4; k > 0; k-- {
			seed = seed * 16807 % 2147483647
			out = append(out, seed/256%n)
		}
		ways = append(ways, out)
	}
	number, low, open := make([]int, n), make([]int, n), make([]bool, n)
	count, circles, largest := 0, 0, 0
	stack := []int{}
	for start := 0; start < n; start++ {
		if number[start] != 0 {
			continue
		}
		walk, next := []int{start}, []int{0}
		for len(walk) > 0 {
			last := len(walk) - 1
			v, at := walk[last], next[last]
			if at == 0 {
				count++
				number[v], low[v] = count, count
				stack = append(stack, v)
				open[v] = true
			}
			if at < len(ways[v]) {
				next[last] = at + 1
				w := ways[v][at]
				if number[w] == 0 {
					walk = append(walk, w)
					next = append(next, 0)
				} else if open[w] {
					low[v] = min(low[v], number[w])
				}
				continue
			}
			walk, next = walk[:last], next[:last]
			if last > 0 {
				low[walk[last-1]] = min(low[walk[last-1]], low[v])
			}
			if low[v] == number[v] {
				size := 0
				for {
					w := stack[len(stack)-1]
					stack = stack[:len(stack)-1]
					open[w] = false
					size++
					if w == v {
						break
					}
				}
				if size > 1 {
					circles++
				}
				largest = max(largest, size)
			}
		}
	}
	fmt.Println(circles, largest)
}
