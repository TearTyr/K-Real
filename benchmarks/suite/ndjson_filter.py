import json

def run():
    raw = []
    for i in range(100):
        rec = {"id": i, "svc": f"api-{i % 4}", "ms": (i * 17) % 250, "ok": i % 5 != 0}
        raw.append(json.dumps(rec, separators=(",", ":")))
    hits = 0
    ms_sum = 0
    for _ in range(100):
        for line in raw:
            doc = json.loads(line)
            if doc["ok"] and doc["ms"] >= 100 and doc["svc"] == "api-2":
                hits += 1
                ms_sum += doc["ms"]
    return hits * 1000 + (ms_sum % 1000)
print(run())
