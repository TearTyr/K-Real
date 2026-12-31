local Particle = {}
Particle.__index = Particle

local function new(x, speed) return setmetatable({ x = x, speed = speed, hits = 0 }, Particle) end

function Particle:step(limit)
  self.x = self.x + self.speed
  if self.x > limit then
    self.x = self.x - limit
    self.hits = self.hits + 1
  end
end

local function run(rounds)
  local group = {}
  for i = 0, 499 do group[#group + 1] = new(i, i % 13 + 1) end
  for _ = 1, rounds do
    for _, p in ipairs(group) do p:step(1000) end
  end
  local total = 0
  for _, p in ipairs(group) do total = total + p.x + p.hits end
  return total
end
print(string.format("%.0f", run(tonumber(arg[1]) or 400)))
