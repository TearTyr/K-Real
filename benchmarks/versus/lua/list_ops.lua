local next_seed = dofile((arg[0]:match("^(.*/)") or "") .. "seed.lua")

local function run(n)
  local items = {}
  local seed = 7
  for k = 1, n do
    seed = next_seed(seed)
    items[k] = seed % 100000
  end
  for i = 1, #items do items[i] = items[i] + 1 end
  table.sort(items)
  local total = 0
  for _, v in ipairs(items) do total = total + v end
  while #items > 0 do total = total + table.remove(items) % 3 end
  return total
end
print(string.format("%.0f", run(tonumber(arg[1]) or 100000)))
