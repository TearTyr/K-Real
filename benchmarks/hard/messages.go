package main

import (
	"fmt"
	"os"
	"slices"
	"strconv"
)

type Packet struct {
	data []int
	hops int
}

type Task interface{ step(p *Packet) int }

type Worker struct{ seed, done int }
type Handler struct{ device, seen int }
type Disk struct{ sum int }
type Network struct{ sent int }
type Clock struct{ ticks int }

func (t *Worker) step(p *Packet) int {
	for i := 0; i < 4; i++ {
		t.seed = (t.seed*3877 + 29573) % 139968
		p.data[i] = t.seed % 26
	}
	t.done++
	if t.seed/8%2 == 0 {
		return 1
	}
	return 2
}

func (t *Handler) step(p *Packet) int {
	t.seen++
	p.hops++
	if t.seen%5 == 0 {
		return 5
	}
	return t.device
}

func (t *Disk) step(p *Packet) int {
	for _, letter := range p.data {
		t.sum = (t.sum*31 + letter) % 1000003
	}
	return 0
}

func (t *Network) step(p *Packet) int {
	t.sent += p.data[0] + p.hops%3
	slices.Reverse(p.data)
	if p.data[0] > 12 {
		return 3
	}
	return 0
}

func (t *Clock) step(p *Packet) int {
	t.ticks++
	if t.ticks%2 == 0 {
		return 4
	}
	return 3
}

func main() {
	n := 1000
	if len(os.Args) > 1 {
		n, _ = strconv.Atoi(os.Args[1])
	}
	worker, a, b := &Worker{seed: 42}, &Handler{device: 3}, &Handler{device: 4}
	disk, network, clock := &Disk{}, &Network{}, &Clock{}
	tasks := []Task{worker, a, b, disk, network, clock}
	queues := make([][]*Packet, len(tasks))
	for i := 0; i < 8; i++ {
		queues[0] = append(queues[0], &Packet{data: make([]int, 4)})
	}
	steps := 0
	for worker.done < n {
		at := 5
		for len(queues[at]) == 0 {
			at--
		}
		p := queues[at][0]
		queues[at] = slices.Delete(queues[at], 0, 1)
		to := tasks[at].step(p)
		queues[to] = append(queues[to], p)
		steps++
	}
	fmt.Println(steps, a.seen, b.seen, disk.sum, network.sent, clock.ticks)
}
