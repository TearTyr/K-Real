local function run(limit)
  local flags = {}
  for i = 0, limit - 1 do flags[i] = true end
  flags[0] = false
  flags[1] = false
  local count = 0
  local p = 2
  while p < limit do
    if flags[p] then
      count = count + 1
      local m = p * p
      while m < limit do
        flags[m] = false
        m = m + p
      end
    end
    p = p + 1
  end
  return count
end
print(run(tonumber(arg[1]) or 50000))
