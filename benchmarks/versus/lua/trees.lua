local function build(depth)
  if depth == 0 then return { left = nil, right = nil } end
  return { left = build(depth - 1), right = build(depth - 1) }
end

local function count(node)
  if node.left == nil then return 1 end
  return 1 + count(node.left) + count(node.right)
end

local function run(rounds)
  local total = 0
  for _ = 1, rounds do total = total + count(build(10)) end
  return total
end
print(string.format("%.0f", run(tonumber(arg[1]) or 60)))
