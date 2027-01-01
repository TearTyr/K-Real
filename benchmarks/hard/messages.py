import sys


class Packet:
    def __init__(self, data):
        self.data = data
        self.hops = 0


class Worker:
    def __init__(self):
        self.seed = 42
        self.done = 0

    def step(self, p):
        for i in range(4):
            self.seed = (self.seed * 3877 + 29573) % 139968
            p.data[i] = self.seed % 26
        self.done += 1
        return 1 if self.seed // 8 % 2 == 0 else 2


class Handler:
    def __init__(self, device):
        self.device = device
        self.seen = 0

    def step(self, p):
        self.seen += 1
        p.hops += 1
        return 5 if self.seen % 5 == 0 else self.device


class Disk:
    def __init__(self):
        self.sum = 0

    def step(self, p):
        for letter in p.data:
            self.sum = (self.sum * 31 + letter) % 1000003
        return 0


class Network:
    def __init__(self):
        self.sent = 0

    def step(self, p):
        self.sent += p.data[0] + p.hops % 3
        p.data.reverse()
        return 3 if p.data[0] > 12 else 0


class Clock:
    def __init__(self):
        self.ticks = 0

    def step(self, p):
        self.ticks += 1
        return 4 if self.ticks % 2 == 0 else 3


n = int(sys.argv[1]) if len(sys.argv) > 1 else 1000
worker = Worker()
tasks = [worker, Handler(3), Handler(4), Disk(), Network(), Clock()]
queues = [[] for task in tasks]
for _ in range(8):
    queues[0].append(Packet([0, 0, 0, 0]))
steps = 0
while worker.done < n:
    at = 5
    while not queues[at]:
        at -= 1
    p = queues[at].pop(0)
    queues[tasks[at].step(p)].append(p)
    steps += 1
print(steps, tasks[1].seen, tasks[2].seen, tasks[3].sum, tasks[4].sent, tasks[5].ticks)
