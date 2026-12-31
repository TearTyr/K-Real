-- function not_me(a) end
--[[ function nor_me(a) end
]]
local counter = 0
local text = [[function in_a_text(x) end]]

function add(a, b) return a + (b or 10) end
function half(x) return x / 2 end
function greet(name)
  return "Hello, " .. (name or "stranger") .. "!"
end
function total(numbers)
  local sum = 0
  for _, n in ipairs(numbers) do sum = sum + n end
  return sum
end
function double_all(numbers)
  local out = {}
  for i, n in ipairs(numbers) do out[i] = 2 * n end
  return out
end
function describe(p) return p.name .. " is " .. p.age end
function person(name, age) return { name = name, age = age, tags = { "a", "b" } } end
function is_even(n) return n % 2 == 0 end
function nothing() end
function say(t) print(t) end
function count() counter = counter + 1 return counter end
function fail(t)
  error(t)
end
function crash() os.exit(9, false) end
function echo(...) return ... end
function join(...) return table.concat({ ... }, "-") end
local function hidden() return text end
