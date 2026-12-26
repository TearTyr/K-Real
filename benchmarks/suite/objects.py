class Particle:
    def __init__(self, x, speed, hits=0):
        self.x = x
        self.speed = speed
        self.hits = hits

    def step(self, limit):
        self.x += self.speed
        if self.x > limit:
            self.x -= limit
            self.hits += 1

def run():
    group = []
    for i in range(500):
        group.append(Particle(x=i, speed=i % 13 + 1))
    for _ in range(400):
        for p in group:
            p.step(1000)
    total = 0
    for p in group:
        total += p.x + p.hits
    return total
print(run())
