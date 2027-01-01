package main

import (
	"fmt"
	"math"
	"os"
	"strconv"
	"strings"
)

func written(n int) string {
	parts := []string{}
	seed := 42
	for i := 0; i < n; i++ {
		seed = (seed*3877 + 29573) % 139968
		a := seed % 1000
		half := fmt.Sprintf("%d.5", a)
		if a%2 == 0 {
			half = fmt.Sprintf("-%d", a)
		}
		parts = append(parts, fmt.Sprintf(`{"id": %d, "name": "user %d", "old": %t, "scores": [%d, %s, null], "at": {"x": %d, "y": {}}}`, i, seed, a%3 == 0, a, half, a))
	}
	return "[" + strings.Join(parts, ",\n ") + "]"
}

type Reader struct {
	text string
	at   int
}

func (r *Reader) skip() byte {
	for r.text[r.at] <= 32 {
		r.at++
	}
	return r.text[r.at]
}

func (r *Reader) str() string {
	r.at++
	start := r.at
	for r.text[r.at] != 34 {
		r.at++
	}
	r.at++
	return r.text[start : r.at-1]
}

func (r *Reader) word(letters int, result any) any {
	r.at += letters
	return result
}

func (r *Reader) number() any {
	start := r.at
	for b := r.text[r.at]; b == 45 || b == 46 || b >= 48 && b <= 57; b = r.text[r.at] {
		r.at++
	}
	n, _ := strconv.ParseFloat(r.text[start:r.at], 64)
	return n
}

func (r *Reader) value() any {
	switch r.skip() {
	case 34:
		return r.str()
	case 91:
		return r.list()
	case 123:
		return r.dict()
	case 116:
		return r.word(4, true)
	case 102:
		return r.word(5, false)
	case 110:
		return r.word(4, nil)
	}
	return r.number()
}

func (r *Reader) list() any {
	out := []any{}
	r.at++
	if r.skip() == 93 {
		r.at++
		return out
	}
	for {
		out = append(out, r.value())
		b := r.skip()
		r.at++
		if b == 93 {
			return out
		}
	}
}

func (r *Reader) dict() any {
	out := map[string]any{}
	r.at++
	if r.skip() == 125 {
		r.at++
		return out
	}
	for {
		r.skip()
		name := r.str()
		r.skip()
		r.at++
		out[name] = r.value()
		b := r.skip()
		r.at++
		if b == 125 {
			return out
		}
	}
}

func total(v any) float64 {
	switch v := v.(type) {
	case nil:
		return 1
	case bool:
		if v {
			return 2
		}
		return 3
	case float64:
		return v
	case string:
		return float64(len(v))
	case []any:
		sum := 1.0
		for _, x := range v {
			sum += total(x)
		}
		return sum
	case map[string]any:
		sum := 1.0
		for name, x := range v {
			sum += float64(len(name)) + total(x)
		}
		return sum
	}
	return 0
}

func main() {
	n := 100
	if len(os.Args) > 1 {
		n, _ = strconv.Atoi(os.Args[1])
	}
	all := written(n) + "\n"
	r := Reader{text: all}
	found := r.value().([]any)
	fmt.Printf("%d %d %.0f\n", len(all), len(found), math.Floor(total(found)*2))
}
