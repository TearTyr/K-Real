class AddOp:
    def __init__(self, k):
        self.k = k
    def apply(self, x):
        return x + self.k

class SubOp:
    def __init__(self, k):
        self.k = k
    def apply(self, x):
        return x - self.k

class MulOp:
    def __init__(self, k):
        self.k = k
    def apply(self, x):
        return x * self.k

def run():
    ops = [AddOp(3), SubOp(1), MulOp(2)]
    val = 1
    for _ in range(40000):
        for op in ops:
            val = op.apply(val) % 1000003
    return val
print(run())
