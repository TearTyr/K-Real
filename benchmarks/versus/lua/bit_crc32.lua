-- Lua 5.4 operators. LuaJIT cannot parse them and runs bit_crc32.jit.lua instead.
local function build_table()
  local crc = {}
  for n = 0, 255 do
    local c = n
    for _ = 1, 8 do
      if c & 1 == 1 then c = (c >> 1) ~ 3988292384 else c = c >> 1 end
    end
    crc[n] = c
  end
  return crc
end

local function run(n)
  local crc = build_table()
  local c = 4294967295
  for i = 0, n - 1 do
    local b = i % 256
    local idx = (c ~ b) & 255
    c = crc[idx] ~ (c >> 8)
  end
  return ~c & 4294967295
end
print(run(math.tointeger(tonumber(arg[1])) or 120000))
