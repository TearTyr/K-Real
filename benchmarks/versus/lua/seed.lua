-- (seed * 1103515245 + 12345) % 2147483648. The product needs up to 61 bits. Lua 5.4 has 64-bit
-- integers. LuaJIT numbers are doubles (exact to 53 bits), so it multiplies in two halves.
if math.type then
  return function(seed) return (seed * 1103515245 + 12345) % 2147483648 end
end
return function(seed)
  local low = seed % 65536
  local high = (seed - low) / 65536
  return ((high * 1103515245 % 2147483648) * 65536 + low * 1103515245 + 12345) % 2147483648
end
