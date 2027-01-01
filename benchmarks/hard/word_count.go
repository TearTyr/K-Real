package main

import (
	"fmt"
	"os"
	"sort"
	"strconv"
	"strings"
)

func story(n int) string {
	sounds := []string{"ka", "ro", "mi", "tel", "su", "van", "o", "li"}
	lines, words, seed := []string{}, []string{}, 42
	for i := 0; i < n; i++ {
		word := ""
		for k := 1 + seed%3; k > 0; k-- {
			seed = (seed*3877 + 29573) % 139968
			word += sounds[seed/100%8]
		}
		if seed%5 == 0 {
			word = strings.ToUpper(word)
		}
		if seed%7 == 0 {
			word += ","
		}
		words = append(words, word)
		if len(words) == 12 {
			lines = append(lines, strings.Join(words, " "))
			words = words[:0]
		}
	}
	lines = append(lines, strings.Join(words, " "))
	return strings.Join(lines, "\n")
}

func main() {
	n := 1000
	if len(os.Args) > 1 {
		n, _ = strconv.Atoi(os.Args[1])
	}
	counts := map[string]int{}
	for _, line := range strings.Split(story(n), "\n") {
		for _, word := range strings.Split(line, " ") {
			word = strings.ToLower(strings.ReplaceAll(strings.TrimSpace(word), ",", ""))
			if word != "" {
				counts[word]++
			}
		}
	}
	words := []string{}
	for word := range counts {
		words = append(words, word)
	}
	sort.Strings(words)
	sort.SliceStable(words, func(i, j int) bool { return counts[words[i]] > counts[words[j]] })
	fmt.Println(len(words))
	for _, word := range words[:min(10, len(words))] {
		fmt.Println(counts[word], word)
	}
}
