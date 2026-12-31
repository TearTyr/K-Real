local function run(n)
  local counts = {}
  for i = 0, n - 1 do
    local key = "k" .. i % 500
    counts[key] = (counts[key] or 0) + 1
  end
  local total = 0
  local len = 0
  for k in pairs(counts) do
    len = len + 1
    if counts[k] ~= nil then total = total + counts[k] end
  end
  return total + len
end
print(string.format("%.0f", run(tonumber(arg[1]) or 200000)))
