customers = []
next_ticket = 1

def issue(owner):
    global next_ticket
    ticket = {"id": next_ticket, "owner": owner, "status": "open"}
    customers.append(ticket)
    next_ticket += 1
    return ticket

for _ in range(60000):
    issue("Kai")
print(len(customers))
