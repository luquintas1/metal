-- "metal." as in the bar of Metal (metal/src/logo.wgsl): letters of light in 3D, with a trail behind
-- them and a small gyroscope for the dot. Here each cell is two pixels, one over the other.
local metal = require('metal')
local M = {}

local WIDE, ROUND, DEEP, LAYERS, TILT = 0.125, 0.3, 1.15, 14, -0.32
local ROOM = { 7.75, 2.24 }
local REST, FAR, SWING = 0.05, 0.75, 1.3
local LEVELS = 24 -- How many colors there are from the background to the light

local min, max, abs, sqrt, exp, floor = math.min, math.max, math.abs, math.sqrt, math.exp, math.floor

local function clamp(x)
  return x < 0 and 0 or x > 1 and 1 or x
end

local function line(x, y, ax, ay, bx, by)
  local vx, vy = bx - ax, by - ay
  local t = clamp(((x - ax) * vx + (y - ay) * vy) / (vx * vx + vy * vy))
  local dx, dy = x - ax - vx * t, y - ay - vy * t
  return sqrt(dx * dx + dy * dy)
end

-- The edge of a box with round corners, from the line up
local function frame(x, y, w, h)
  local qx, qy = abs(x - w / 2) - w / 2 + ROUND, abs(y - h / 2) - h / 2 + ROUND
  local ox, oy = max(qx, 0), max(qy, 0)
  return abs(min(max(qx, qy), 0) + sqrt(ox * ox + oy * oy) - ROUND)
end

local function m(x, y)
  local d = line(x, y, 0.75, 0, 0.75, 1)
  if y > 1 - ROUND then
    return min(d, frame(x, y, 1.5, 1))
  end
  return min(d, line(x, y, 0, 0, 0, 1 - ROUND), line(x, y, 1.5, 0, 1.5, 1 - ROUND))
end

-- Upside down it is also the a
local function e(x, y)
  local d = min(line(x, y, 0, 0.5, 1, 0.5), line(x, y, 0.5, 0, 1, 0))
  if x > 0.5 and y < 0.5 then
    return d
  end
  return min(d, frame(x, y, 1, 1))
end

-- A stem that turns to the right on the line
local function stem(x, y, long)
  local d = min(line(x, y, 0, ROUND, 0, 1.45), line(x, y, ROUND, 0, long, 0))
  if x > ROUND or y > ROUND then
    return d
  end
  return min(d, abs(sqrt((x - ROUND) ^ 2 + (y - ROUND) ^ 2) - ROUND))
end

local function word(x, y)
  return min(
    m(x, y),
    e(x - 2.02, y),
    stem(x - 3.54, y, 0.5),
    line(x, y, 3.54, 1, 4.04, 1),
    e(5.52 - x, 1 - y),
    stem(x - 6.04, y, 0.34)
  ) - WIDE
end

-- From the one who looks to the letters
local function enter(x, y, z, side)
  local c, s = math.cos(side), math.sin(side)
  local ax, az = c * x - s * z, s * x + c * z
  c, s = math.cos(TILT), math.sin(TILT)
  return ax, c * y - s * az, s * y + c * az
end

-- How much light each pixel has: 0 is none, 0.55 is all of the accent and 1 is white
function M.pixels(cols, rows, side)
  local high = rows * 2
  local one = max(ROOM[1] / cols, ROOM[2] / high)
  local dx, dy, dz = enter(0, 0, -1, side)
  local n = 1 / sqrt(0.75 ^ 2 + 0.3 ^ 2 + 0.75 ^ 2)
  local nx, ny, nz = 0.75 * n, 0.3 * n, 0.75 * n
  local facing = dx * nx + dy * ny + dz * nz
  local seen = clamp((abs(facing) - 0.15) / 0.25)
  local out = {}
  for j = 1, high do
    local row = {}
    for i = 1, cols do
      local fx, fy, fz = enter((i - 0.5 - cols / 2) * one, (high / 2 - j + 0.5) * one, 0, side)
      fx, fy = fx + 3.68, fy + 0.66
      local v = 0
      for k = LAYERS, 1, -1 do -- The trail, from its end
        local far = k / LAYERS
        local t = (-DEEP * far - fz) / dz
        local a = clamp(0.5 - word(fx + dx * t, fy + dy * t) / one) * 0.3 * (1 - far) ^ 2
        v = v + (0.55 - v) * a
      end
      local t = -fz / dz
      local x, y = fx + dx * t, fy + dy * t
      local sheen = exp(-((x - 3.7 + 0.7 * y - 9 * (side - 0.05)) / 0.9) ^ 2)
      local a = clamp(0.5 - word(x, y) / one)
      v = v + (min(1, 0.72 + 0.18 * clamp(y / 1.2) + 0.25 * sheen) - v) * a
      -- The ring around the dot is turned against the letters
      local to = abs(facing) < 0.01 and -0.01 or facing
      t = ((7.02 - fx) * nx + (0.16 - fy) * ny - fz * nz) / to
      local qx, qy, qz = fx + dx * t - 7.02, fy + dy * t - 0.16, fz + dz * t
      v = v + (0.55 - v) * clamp(0.5 - (abs(sqrt(qx * qx + qy * qy + qz * qz) - 0.44) - 0.075) / one) * 0.8 * seen
      t = (7.02 - fx) * dx + (0.16 - fy) * dy - fz * dz
      v = v + (1 - v) * clamp(0.5 - (sqrt((fx + dx * t - 7.02) ^ 2 + (fy + dy * t - 0.16) ^ 2) - 0.17) / one)
      row[i] = floor(clamp(v) * LEVELS + 0.5)
    end
    out[j] = row
  end
  return out
end

-- The color of each amount of light, for the look of now
local ramp, made = nil, {}
function M.recolor()
  ramp, made = nil, {}
end

local function group(top, bottom)
  local name = ('MetalLogo%d_%d'):format(top, bottom)
  if not made[name] then
    if not ramp then
      local p = metal.now or metal.fallback
      ramp = {}
      for i = 0, LEVELS do
        local v = i / LEVELS
        ramp[i] = v < 0.55 and metal.mix(p.bg, p.accent, v / 0.55) or metal.mix(p.accent, p.ink, (v - 0.55) / 0.45)
      end
    end
    vim.api.nvim_set_hl(0, name, { fg = ramp[top > 0 and top or bottom], bg = top > 0 and bottom > 0 and ramp[bottom] or nil })
    made[name] = true
  end
  return name
end

-- Each row as pieces of virtual text
function M.rows(cols, rows, side)
  local px, out = M.pixels(cols, rows, side), {}
  for r = 1, rows do
    local pieces, last, text = {}, nil, ''
    for i = 1, cols do
      local top, bottom = px[r * 2 - 1][i], px[r * 2][i]
      local char = top > 0 and '▀' or bottom > 0 and '▄' or ' '
      local hl = char == ' ' and 'Normal' or group(top, bottom)
      if hl ~= last and last then
        pieces[#pieces + 1] = { text, last }
        text = ''
      end
      last, text = hl, text .. char
    end
    pieces[#pieces + 1] = { text, last }
    out[r] = pieces
  end
  return out
end

-- How far it is turned, some seconds after it began to swing. Nothing when it rests
function M.turn(seconds)
  local k = seconds / SWING
  return k < 1 and REST - FAR * math.sin(k * 2 * math.pi * 1.5) * (1 - k) ^ 2 or nil
end
M.REST, M.RATIO = REST, ROOM[2] / ROOM[1] / 2

return M
