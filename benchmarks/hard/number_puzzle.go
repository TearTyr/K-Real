package main

import (
	"fmt"
	"os"
	"strconv"
)

var want = 10
var cells = make([]int, 81)
var rows, columns, boxes = make([]int, 9), make([]int, 9), make([]int, 9)
var found, mark, tried int

func put(at, number int) {
	b, row, column := 1<<number, at/9, at%9
	rows[row] ^= b
	columns[column] ^= b
	boxes[row/3*3+column/3] ^= b
}

func many(mask int) int {
	n := 0
	for mask != 0 {
		mask &= mask - 1
		n++
	}
	return n
}

func solve() {
	best, fewest, choices := -1, 10, 0
	for at := 0; at < 81; at++ {
		if cells[at] == 0 {
			row, column := at/9, at%9
			free := (rows[row] | columns[column] | boxes[row/3*3+column/3]) ^ 1022
			if n := many(free); n < fewest {
				fewest, best, choices = n, at, free
			}
		}
	}
	if best == -1 {
		found++
		for _, c := range cells {
			mark = (mark*10 + c) % 1000003
		}
		return
	}
	for number := 1; number < 10; number++ {
		if choices&(1<<number) != 0 {
			tried++
			cells[best] = number
			put(best, number)
			solve()
			put(best, number)
			cells[best] = 0
			if found >= want {
				return
			}
		}
	}
}

func main() {
	if len(os.Args) > 1 {
		want, _ = strconv.Atoi(os.Args[1])
	}
	for i := 0; i < 9; i++ {
		cells[i] = i*2%9 + 1
		put(i, cells[i])
	}
	solve()
	fmt.Println(found, tried, mark)
}
