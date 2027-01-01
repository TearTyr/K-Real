package main

import (
	"fmt"
	"os"
	"strconv"
)

type Plane struct{ x, y, dx, dy float64 }

var seed = 42

func next() float64 {
	seed = (seed*3877 + 29573) % 139968
	return float64(seed) / 139968
}

func main() {
	frames := 10
	if len(os.Args) > 1 {
		frames, _ = strconv.Atoi(os.Args[1])
	}
	planes := []*Plane{}
	for i := 0; i < 2000; i++ {
		p := &Plane{}
		p.x = float64(next() * 1000)
		p.y = float64(next() * 1000)
		p.dx = float64(next()*8) - 4
		p.dy = float64(next()*8) - 4
		planes = append(planes, p)
	}
	close, mark := 0, 0
	for frame := 0; frame < frames; frame++ {
		grid := make([][]*Plane, 10000)
		for _, p := range planes {
			p.x += p.dx
			p.y += p.dy
			if p.x < 0 || p.x >= 1000 {
				p.dx = -p.dx
				p.x += float64(2 * p.dx)
			}
			if p.y < 0 || p.y >= 1000 {
				p.dy = -p.dy
				p.y += float64(2 * p.dy)
			}
			column, row := int(p.x/10), int(p.y/10)
			for r := max(row-1, 0); r < min(row+2, 100); r++ {
				for c := max(column-1, 0); c < min(column+2, 100); c++ {
					for _, o := range grid[r*100+c] {
						a, b := p.x-o.x, p.y-o.y
						d := float64(a*a) + float64(b*b)
						if d < 100 {
							close++
							mark = (mark + int(d*1000)) % 1000003
						}
					}
				}
			}
			at := row*100 + column
			grid[at] = append(grid[at], p)
		}
	}
	fmt.Println(close, mark)
}
