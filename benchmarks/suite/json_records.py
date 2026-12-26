import json

def run():
    total = 0
    for i in range(12000):
        record = {"id": i, "name": f"user{i}", "score": i % 100, "tags": ["a", "b"]}
        copy = json.loads(json.dumps(record))
        if copy["score"] >= 50:
            total += copy["score"] + len(copy["tags"]) + len(copy["name"])
    return total
print(run())
