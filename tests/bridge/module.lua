local M = {}
function M.plus(a, b) return a + b end
M.minus = function(a, b) return a - b end
local function private() return 1 end
M.shout = function(t) return t:upper() .. private() end
return M
