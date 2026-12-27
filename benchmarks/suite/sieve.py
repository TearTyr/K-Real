def run():
    limit = 50000
    flags = [True] * limit
    flags[0] = False
    flags[1] = False
    count = 0
    p = 2
    while p < limit:
        if flags[p]:
            count += 1
            m = p * p
            while m < limit:
                flags[m] = False
                m += p
        p += 1
    return count
print(run())
