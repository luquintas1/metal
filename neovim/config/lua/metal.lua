-- The look of Metal, the desktop shell, in Neovim and tmux. It comes from the files that
-- `/config` writes, metal.json and appearance.json, and changes as soon as they do.
local M = {}

local here = vim.uv.fs_realpath(debug.getinfo(1, 'S').source:sub(2)) or debug.getinfo(1, 'S').source:sub(2)
M.dotfiles = vim.fs.normalize(vim.fs.dirname(vim.fs.dirname(vim.fs.dirname(here))))

-- Where Metal keeps its settings, looked for as it does
local places = { vim.env.DOTFILES, (vim.env.USERPROFILE or '~') .. '/dotfiles', M.dotfiles }
for i = 1, 3 do
  if not M.folder and places[i] and vim.uv.fs_stat(places[i] .. '/metal.json') then
    M.folder = vim.fs.normalize(places[i])
  end
end
M.folder = M.folder or vim.fs.normalize(vim.env.LOCALAPPDATA or '~') .. '/Metal'

-- The same as in metal/src/themes.rs: bg, panel, raised, line, ink, muted, faint
local themes = {
  ['OpenCode'] = { '#0a0a0a', '#161616', '#242424', '#282828', '#fafafa', '#aeaeae', '#808080' },
  ['Frosted'] = { '#11151b', '#171c23', '#262c35', '#2a313a', '#f4f7fb', '#c0cad6', '#97a3b2' },
  ['Preto'] = { '#000000', '#0c0c0c', '#1c1c1c', '#222222', '#ffffff', '#a8a8a8', '#7c7c7c' },
  ['Tokyo Night'] = { '#1a1b26', '#16161e', '#292e42', '#2f3549', '#c0caf5', '#a9b1d6', '#7f87ad' },
  ['Catppuccin'] = { '#1e1e2e', '#181825', '#313244', '#363a4f', '#cdd6f4', '#a6adc8', '#868ba3' },
  ['Rosé Pine'] = { '#191724', '#1f1d2e', '#2a273f', '#302d41', '#e0def4', '#aaa6c3', '#827e9f' },
  ['Gruvbox'] = { '#1d2021', '#282828', '#3c3836', '#3c3836', '#ebdbb2', '#bdae93', '#928374' },
  ['Nord'] = { '#2e3440', '#292e39', '#3b4252', '#434c5e', '#eceff4', '#cbd2de', '#9ca7bb' },
  ['Rosa'] = { '#1c1017', '#24141d', '#3a1f2e', '#42253a', '#ffe6f1', '#dfb3c8', '#b0839a' },
  ['Cereja'] = { '#2b0a18', '#330d1d', '#4c152c', '#541a32', '#ffe3ec', '#e8aebf', '#c78c9d' },
  ['Algodão-doce'] = { '#ffe3ef', '#ffd6e7', '#ffc4dc', '#f2b3ce', '#3a1026', '#6f3450', '#8c4b6a' },
  ['Claro'] = { '#fafafa', '#f0f0f0', '#e2e2e2', '#d6d6d6', '#111111', '#4a4a4a', '#6b6b6b' },
}

local function parts(c)
  local n = tonumber(c:sub(2), 16)
  return { math.floor(n / 65536), math.floor(n / 256) % 256, n % 256 }
end

function M.mix(a, b, t)
  local x, y = parts(a), parts(b)
  local function of(i)
    return math.floor(x[i] + (y[i] - x[i]) * t + 0.5)
  end
  return ('#%02x%02x%02x'):format(of(1), of(2), of(3))
end

local function light(c)
  local p = vim.tbl_map(function(v)
    v = v / 255
    return v <= 0.04045 and v / 12.92 or ((v + 0.055) / 1.055) ^ 2.4
  end, parts(c))
  return 0.2126 * p[1] + 0.7152 * p[2] + 0.0722 * p[3] + 0.05
end

function M.contrast(a, b)
  local x, y = light(a), light(b)
  return math.max(x / y, y / x)
end

-- This color, only as much lighter or darker as it takes to be read over `bg`
function M.legible(color, bg, least)
  local to = M.contrast('#ffffff', bg) > M.contrast('#000000', bg) and '#ffffff' or '#000000'
  for i = 0, 25 do
    local c = M.mix(color, to, i / 25)
    if M.contrast(c, bg) >= least then
      return c
    end
  end
  return to
end

local function read(name)
  if not vim.uv.fs_stat(M.folder .. '/' .. name) then
    return {} -- Nothing was changed yet: it is as Metal comes
  end
  local ok, value = pcall(function()
    local text = table.concat(vim.fn.readfile(M.folder .. '/' .. name), '\n')
    return vim.json.decode((text:gsub('^\239\187\191', ''))) -- PowerShell may start it with a mark
  end)
  return ok and type(value) == 'table' and value or nil
end

-- Nothing when a file was caught half written
function M.load()
  local own, look = read('metal.json'), read('appearance.json')
  if not own or not look then
    return nil
  end
  local t = themes[own.theme] or themes['OpenCode']
  local p = { bg = t[1], panel = t[2], raised = t[3], line = t[4], ink = t[5], muted = t[6], faint = t[7] }
  local accent = type(look.accent) == 'string' and look.accent:match('^#%x%x%x%x%x%x$') or '#ff9e64'
  p.accent = M.legible(accent, p.bg, 4.4)
  p.light = M.contrast('#000000', p.bg) > 10
  p.font = type(own.font) == 'string' and own.font or 'IBM Plex Mono'
  p.text = type(own.text) == 'number' and own.text or 100
  p.radius = type(look.radius) == 'number' and look.radius or 16
  return p
end

-- tmux reads this file. It is written only when something in it changes
function M.tmux(p)
  if not vim.uv.fs_stat(M.dotfiles .. '/tmux') then
    return false
  end
  local file = M.dotfiles .. '/tmux/metal.conf'
  local text = table.concat({
    '# Written by nvim/lua/metal.lua with the colors of Metal. Changes made here are lost',
    ('set -g pane-border-style fg=%s'):format(p.line),
    ('set -g pane-active-border-style fg=%s'):format(p.accent),
    ('set -g message-style fg=%s,bg=%s'):format(p.ink, p.raised),
    ('set -g mode-style fg=%s,bg=%s'):format(p.bg, p.accent),
    ('set -g status-style fg=%s,bg=%s'):format(p.faint, p.bg),
    ('set -g status-left "#[fg=%s,bold] #S  "'):format(p.accent),
    ('set -g status-right "#[fg=%s]%%H:%%M "'):format(p.accent),
    ('set -g window-status-format "#[fg=%s] #I #W "'):format(p.faint),
    ('set -g window-status-current-format "#[fg=%s,bg=%s,bold] #I #W "'):format(p.bg, p.accent),
    '',
  }, '\n')
  local old = io.open(file, 'rb')
  local same = old and old:read('*a') == text
  if old then
    old:close()
  end
  if same then
    return false
  end
  local new = assert(io.open(file, 'wb'))
  new:write(text)
  new:close()
  return true
end

-- Runs `changed` with the new look, a moment after the files stop changing
function M.watch(changed)
  local event, timer = assert(vim.uv.new_fs_event()), assert(vim.uv.new_timer())
  vim.fn.mkdir(M.folder, 'p')
  event:start(M.folder, {}, function(_, name)
    if name and name ~= 'metal.json' and name ~= 'appearance.json' then
      return
    end
    timer:start(150, 0, vim.schedule_wrap(function()
      local p = M.load()
      if p and not vim.deep_equal(p, M.now) then
        M.now = p
        changed(p)
      end
    end))
  end)
end

return M
