import math

class Body:
    def __init__(self, x, y, vx, vy, mass):
        self.x = x
        self.y = y
        self.vx = vx
        self.vy = vy
        self.mass = mass

def run():
    bodies = [
        Body(0.0, 0.0, 0.0, 0.0, 100.0),
        Body(1.0, 0.5, -0.2, 0.4, 1.5),
        Body(-1.2, 0.3, 0.1, -0.3, 2.0),
    ]
    dt = 0.01
    n = len(bodies)
    for _ in range(15000):
        i = 0
        while i < n:
            bi = bodies[i]
            j = i + 1
            while j < n:
                bj = bodies[j]
                dx = bi.x - bj.x
                dy = bi.y - bj.y
                dsq = dx * dx + dy * dy + 0.01
                dist = math.sqrt(dsq)
                mag = dt / (dsq * dist)
                bi.vx -= dx * bj.mass * mag
                bi.vy -= dy * bj.mass * mag
                bj.vx += dx * bi.mass * mag
                bj.vy += dy * bi.mass * mag
                j += 1
            i += 1
        i = 0
        while i < n:
            b = bodies[i]
            b.x += dt * b.vx
            b.y += dt * b.vy
            i += 1
    energy = 0.0
    for b in bodies:
        energy += b.x + b.y + b.vx + b.vy
    return math.floor(energy * 1000000.0)
print(run())
