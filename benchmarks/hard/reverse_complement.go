package main

import (
	"fmt"
	"os"
	"strconv"
)

var other = map[byte]byte{'A': 'T', 'C': 'G', 'G': 'C', 'T': 'A'}

func linesOf(n int) []string {
	lines, line, seed := []string{}, []byte{}, 42
	for i := 0; i < n; i++ {
		seed = (seed*3877 + 29573) % 139968
		line = append(line, "ACGT"[seed/7%4])
		if len(line) == 60 {
			lines = append(lines, string(line))
			line = line[:0]
		}
	}
	if len(line) > 0 {
		lines = append(lines, string(line))
	}
	return lines
}

func main() {
	n := 1000
	if len(os.Args) > 1 {
		n, _ = strconv.Atoi(os.Args[1])
	}
	letters := []byte{}
	for _, line := range linesOf(n) {
		for i := 0; i < len(line); i++ {
			letters = append(letters, other[line[i]])
		}
	}
	for i, j := 0, len(letters)-1; i < j; i, j = i+1, j-1 {
		letters[i], letters[j] = letters[j], letters[i]
	}
	strand := string(letters)
	mark := 0
	for at := 0; at < len(strand); at += 60 {
		line := strand[at:min(at+60, len(strand))]
		if at == 0 {
			fmt.Println(line)
		}
		for i := 0; i < len(line); i++ {
			mark = (mark*31 + int(line[i])) % 1000000007
		}
		mark = (mark*31 + 10) % 1000000007
	}
	fmt.Println(mark)
}
