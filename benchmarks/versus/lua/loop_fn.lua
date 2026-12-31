local function run(n)
  local acc = 0
  for i = 0, n - 1 do
    if i % 3 == 0 then acc = acc + i else acc = acc - 1 end
  end
  return acc
end
-- The size is how many times to run the million-step loop, as in the scaled K-Real program.
local total = 0
for _ = 1, tonumber(arg[1]) or 1 do total = total + run(1000000) end
print(string.format("%.0f", total))
