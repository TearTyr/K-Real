package main

import (
	"fmt"
	"os"
	"strconv"
)

type Node struct{ left, right *Node }

func grow(depth int) *Node {
	if depth == 0 {
		return &Node{}
	}
	return &Node{grow(depth - 1), grow(depth - 1)}
}

func count(node *Node) int {
	if node.left == nil {
		return 1
	}
	return 1 + count(node.left) + count(node.right)
}

func main() {
	n := 10
	if len(os.Args) > 1 {
		n, _ = strconv.Atoi(os.Args[1])
	}
	fmt.Println("stretch", count(grow(n+1)))
	long := grow(n)
	for depth := 4; depth <= n; depth += 2 {
		rounds := 1 << (n - depth + 4)
		check := 0
		for i := 0; i < rounds; i++ {
			check += count(grow(depth))
		}
		fmt.Printf("%d trees of depth %d: %d\n", rounds, depth, check)
	}
	fmt.Println("long", count(long))
}
