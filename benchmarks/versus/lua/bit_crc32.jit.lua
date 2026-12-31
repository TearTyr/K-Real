-- The same program with LuaJIT's 32-bit `bit` library.
local band, bxor, bnot, shr = bit.band, bit.bxor, bit.bnot, bit.rshift

local function build_table()
  local crc = {}
  for n = 0, 255 do
    local c = n
    for _ = 1, 8 do
      if band(c, 1) == 1 then c = bxor(shr(c, 1), 0xEDB88320) else c = shr(c, 1) end
    end
    crc[n] = c
  end
  return crc
end

local function run(n)
  local crc = build_table()
  local c = bnot(0)
  for i = 0, n - 1 do
    local b = i % 256
    local idx = band(bxor(c, b), 255)
    c = bxor(crc[idx], shr(c, 8))
  end
  return bnot(c) % 4294967296
end
print(string.format("%.0f", run(tonumber(arg[1]) or 120000)))
