local n = tonumber(arg[1]) or 500000
local i = 0
local acc = 0
while i < n do
  acc = acc + i % 7
  i = i + 1
end
print(string.format("%.0f", acc))
