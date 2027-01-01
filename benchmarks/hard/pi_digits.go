package main

import (
	"fmt"
	"os"
	"strconv"
	"strings"
)

func main() {
	n := 100
	if len(os.Args) > 1 {
		n, _ = strconv.Atoi(os.Args[1])
	}
	size := n / 4 * 14
	f := make([]int, size+1)
	for i := range f {
		f[i] = 2000
	}
	var out strings.Builder
	carry := 0
	for size > 0 {
		d, i := 0, size
		for {
			d += f[i] * 10000
			b := 2*i - 1
			f[i] = d % b
			d /= b
			i--
			if i == 0 {
				break
			}
			d *= i
		}
		fmt.Fprintf(&out, "%04d", carry+d/10000)
		carry = d % 10000
		size -= 14
	}
	fmt.Println(out.String())
}
