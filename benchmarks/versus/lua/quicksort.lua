local next_seed = dofile((arg[0]:match("^(.*/)") or "") .. "seed.lua")

local function qsort(items, lo, hi)
  if lo >= hi then return end
  local pivot = items[hi]
  local i = lo
  local j = lo
  while j < hi do
    if items[j] <= pivot then
      local tmp = items[i]
      items[i] = items[j]
      items[j] = tmp
      i = i + 1
    end
    j = j + 1
  end
  local tmp = items[i]
  items[i] = items[hi]
  items[hi] = tmp
  qsort(items, lo, i - 1)
  qsort(items, i + 1, hi)
end

local function run(n)
  local items = {}
  local seed = 42
  for k = 1, n do
    seed = next_seed(seed)
    items[k] = seed % 100000
  end
  qsort(items, 1, #items)
  return items[1] + items[math.floor(n / 2) + 1] + items[n]
end
print(string.format("%.0f", run(tonumber(arg[1]) or 8000)))
