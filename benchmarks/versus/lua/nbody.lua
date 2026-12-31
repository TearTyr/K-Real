local function Body(x, y, vx, vy, mass) return { x = x, y = y, vx = vx, vy = vy, mass = mass } end

local function run(steps)
  local bodies = {
    Body(0.0, 0.0, 0.0, 0.0, 100.0),
    Body(1.0, 0.5, -0.2, 0.4, 1.5),
    Body(-1.2, 0.3, 0.1, -0.3, 2.0),
  }
  local dt = 0.01
  local n = #bodies
  local sqrt = math.sqrt
  for _ = 1, steps do
    for i = 1, n do
      local bi = bodies[i]
      for j = i + 1, n do
        local bj = bodies[j]
        local dx = bi.x - bj.x
        local dy = bi.y - bj.y
        local dsq = dx * dx + dy * dy + 0.01
        local dist = sqrt(dsq)
        local mag = dt / (dsq * dist)
        bi.vx = bi.vx - dx * bj.mass * mag
        bi.vy = bi.vy - dy * bj.mass * mag
        bj.vx = bj.vx + dx * bi.mass * mag
        bj.vy = bj.vy + dy * bi.mass * mag
      end
    end
    for i = 1, n do
      local b = bodies[i]
      b.x = b.x + dt * b.vx
      b.y = b.y + dt * b.vy
    end
  end
  local energy = 0.0
  for _, b in ipairs(bodies) do energy = energy + (b.x + b.y + b.vx + b.vy) end
  return math.floor(energy * 1000000.0)
end
print(string.format("%.0f", run(tonumber(arg[1]) or 15000)))
