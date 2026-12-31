-- Answers what a Kravo program asks of a Lua file (see bridge/bridge.kv).
-- Works in Lua 5.1 to 5.4 and LuaJIT.
local asked = assert(io.open("/proc/self/fd/3", "rb"))
local told = assert(io.open("/proc/self/fd/4", "wb"))
local unpack = table.unpack or unpack
local held, holds = {}, 0

local ESCAPES = { ['"'] = '\\"', ["\\"] = "\\\\", ["\n"] = "\\n", ["\r"] = "\\r", ["\t"] = "\\t" }
local function text_of(s)
  return '"' .. s:gsub('[%c"\\]', function(c)
    return ESCAPES[c] or string.format("\\u%04x", c:byte())
  end) .. '"'
end

local whole = math.type and function(n) return math.type(n) == "integer" end
  or function(n) return n == math.floor(n) and n > -2 ^ 63 and n < 2 ^ 63 end

local write
local function write_table(v, out, depth)
  if depth > 64 then error("a table inside itself cannot be sent to Kravo", 0) end
  -- A list may have holes: nil in it is none in Kravo.
  local n, count, list = 0, 0, true
  for k in pairs(v) do
    count = count + 1
    if type(k) ~= "number" or k < 1 or k ~= math.floor(k) then list = false elseif k > n then n = k end
  end
  if list and n <= 2 * count then
    out[#out + 1] = "["
    for i = 1, n do
      if i > 1 then out[#out + 1] = "," end
      write(v[i], out, depth + 1)
    end
    out[#out + 1] = "]"
    return
  end
  local keys = {}
  for k in pairs(v) do
    if type(k) ~= "string" and type(k) ~= "number" then error("a table with a " .. type(k) .. " as key cannot be sent to Kravo", 0) end
    keys[#keys + 1] = k
  end
  -- Lua has no order of its own for them, so there is one that is always the same.
  table.sort(keys, function(a, b)
    if type(a) == type(b) then return a < b end
    return type(a) == "number"
  end)
  out[#out + 1] = "{"
  for i, k in ipairs(keys) do
    if i > 1 then out[#out + 1] = "," end
    out[#out + 1] = text_of(tostring(k)) .. ":"
    write(v[k], out, depth + 1)
  end
  out[#out + 1] = "}"
end

function write(v, out, depth)
  local kind = type(v)
  if kind == "nil" then
    out[#out + 1] = "null"
  elseif kind == "boolean" then
    out[#out + 1] = tostring(v)
  elseif kind == "string" then
    out[#out + 1] = text_of(v)
  elseif kind == "number" then
    if v ~= v or v == math.huge or v == -math.huge then error(tostring(v) .. " cannot be sent to Kravo", 0) end
    if whole(v) then
      out[#out + 1] = string.format(math.type and "%d" or "%.0f", v)
    else
      local s = string.format("%.17g", v)
      if tonumber(string.format("%.15g", v)) == v then s = string.format("%.15g", v) end
      if not s:find("[.e]") then s = s .. ".0" end
      out[#out + 1] = s
    end
  elseif kind == "table" and getmetatable(v) == nil then
    write_table(v, out, depth)
  else
    holds = holds + 1
    held[holds] = v
    out[#out + 1] = '{"__held__":' .. holds .. ',"type":"' .. kind .. '"}'
  end
end

local BACK = { b = "\b", f = "\f", n = "\n", r = "\r", t = "\t" }
local function char(code)
  if utf8 then return utf8.char(code) end
  if code < 128 then return string.char(code) end
  if code < 2048 then return string.char(192 + math.floor(code / 64), 128 + code % 64) end
  if code < 65536 then
    return string.char(224 + math.floor(code / 4096), 128 + math.floor(code / 64) % 64, 128 + code % 64)
  end
  return string.char(240 + math.floor(code / 262144), 128 + math.floor(code / 4096) % 64,
    128 + math.floor(code / 64) % 64, 128 + code % 64)
end

local read
local function read_text(s, i)
  local out = {}
  while true do
    local j = s:find('["\\]', i)
    out[#out + 1] = s:sub(i, j - 1)
    if s:byte(j) == 34 then return table.concat(out), j + 1 end
    local c = s:sub(j + 1, j + 1)
    if c == "u" then
      local code = tonumber(s:sub(j + 2, j + 5), 16)
      i = j + 6
      if code >= 0xD800 and code < 0xDC00 then
        code = 0x10000 + (code - 0xD800) * 1024 + tonumber(s:sub(i + 2, i + 5), 16) - 0xDC00
        i = i + 6
      end
      out[#out + 1] = char(code)
    else
      out[#out + 1] = BACK[c] or c
      i = j + 2
    end
  end
end

function read(s, i)
  local c = s:byte(i)
  if c == 34 then return read_text(s, i + 1) end
  if c == 91 then
    local out, n = {}, 0
    i = i + 1
    if s:byte(i) == 93 then return out, i + 1, 0 end
    while true do
      n = n + 1
      out[n], i = read(s, i)
      if s:byte(i) == 93 then return out, i + 1, n end
      i = i + 1
    end
  end
  if c == 123 then
    local out = {}
    i = i + 1
    if s:byte(i) == 125 then return out, i + 1 end
    while true do
      local k
      k, i = read_text(s, i + 1)
      out[k], i = read(s, i + 1)
      if s:byte(i) == 125 then break end
      i = i + 1
    end
    if out.__held__ then return held[out.__held__], i + 1 end
    return out, i + 1
  end
  if c == 116 then return true, i + 4 end
  if c == 102 then return false, i + 5 end
  if c == 110 then return nil, i + 4 end
  local number = s:match("^[%d%.eE+-]+", i)
  return tonumber(number), i + #number
end

local start = read(asked:read("*l") or "{}", 1)
local module, broken

local function load_file()
  local code = start.text:gsub("^#![^\n]*", "")
  local folder = start.path:match("^(.*)/") or "."
  package.path = folder .. "/?.lua;" .. folder .. "/?/init.lua;" .. package.path
  arg = { [0] = start.path }
  local chunk, why = (loadstring or load)(code, "@" .. start.file)
  if not chunk then error(why, 0) end
  local result = chunk()
  return type(result) == "table" and result or { main = result }
end

local function catch(e)
  if type(e) == "string" then return e end
  local m = getmetatable(e)
  if m and m.__tostring then return tostring(e) end
  return "error value: " .. type(e)
end

for line in asked:lines() do
  local out = {}
  local ok, why = xpcall(function()
    if broken then error(broken, 0) end
    if not module then
      local good, result = pcall(load_file)
      if not good then
        broken = catch(result)
        error(broken, 0)
      end
      module = result
    end
    local args, _, n = read(line, 1)
    local f = module[args[1]]
    if f == nil then f = _G[args[1]] end
    if type(f) ~= "function" then error("there is no function '" .. tostring(args[1]) .. "'", 0) end
    local results = { n = 0 }
    local function keep(...)
      results.n = select("#", ...)
      for i = 1, results.n do results[i] = (select(i, ...)) end
    end
    keep(f(unpack(args, 2, n)))
    out[1] = "["
    if results.n < 2 then
      write(results[1], out, 0)
    else
      -- several results are a list
      out[2] = "["
      for i = 1, results.n do
        if i > 1 then out[#out + 1] = "," end
        write(results[i], out, 0)
      end
      out[#out + 1] = "]"
    end
    out[#out + 1] = "]"
  end, catch)
  io.stdout:flush()
  if ok then
    told:write(table.concat(out), "\n")
  else
    local at, text = why:match("^(.-:%d+): (.*)$")
    told:write('{"err":', text_of(text or why), ',"at":', text_of(at or start.file), "}\n")
  end
  told:flush()
end
os.exit(true, true)
