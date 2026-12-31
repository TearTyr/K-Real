local function run(n)
  local total = 0.0
  local sqrt = math.sqrt
  for i = 1, n - 1 do
    local x = i * 0.001
    total = total + (sqrt(x * x + 1.0) - x)
  end
  return math.floor(total * 1000.0)
end
print(string.format("%.0f", run(tonumber(arg[1]) or 300000)))
