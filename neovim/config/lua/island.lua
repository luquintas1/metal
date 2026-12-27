-- The status line, as the island of Metal: a pill in the middle that grows with what is happening
local metal = require('metal')
local M = {}

local modes = {
  n = { 'NORMAL', 'Normal' }, i = { 'INSERT', 'Insert' }, v = { 'VISUAL', 'Visual' }, V = { 'V-LINE', 'Visual' }, ['\22'] = { 'V-BLOCK', 'Visual' },
  s = { 'SELECT', 'Visual' }, S = { 'S-LINE', 'Visual' }, ['\19'] = { 'S-BLOCK', 'Visual' },
  R = { 'REPLACE', 'Replace' }, c = { 'COMMAND', 'Command' }, r = { 'PROMPT', 'Command' }, ['!'] = { 'SHELL', 'Command' }, t = { 'TERMINAL', 'Insert' },
}
local names = { oil = 'Pasta', NvimTree = 'Arquivos', TelescopePrompt = 'Busca', NeogitStatus = 'Git', DiffviewFiles = 'Mudanças', DiffviewFileHistory = 'Histórico', dbout = 'Resultado', checkhealth = 'Saúde' }
local circles = { '\u{f0a9e}', '\u{f0a9f}', '\u{f0aa0}', '\u{f0aa1}', '\u{f0aa2}', '\u{f0aa3}', '\u{f0aa4}', '\u{f0aa5}' } -- As the rings of the bar

local note, note_timer -- What just happened, for a moment
local busy = {} -- What each language server is doing

local function colors()
  local p = metal.now or metal.fallback
  local get = function(name, other)
    local c = vim.api.nvim_get_hl(0, { name = name, link = false }).fg
    return metal.legible(c and ('#%06x'):format(c) or other, p.raised, 4.4)
  end
  local function set(name, fg, bg, bold)
    vim.api.nvim_set_hl(0, 'Island' .. name, { fg = fg, bg = bg, bold = bold })
  end
  vim.api.nvim_set_hl(0, 'StatusLine', {})
  vim.api.nvim_set_hl(0, 'StatusLineNC', {})
  set('Edge', p.raised)
  set('Text', p.ink, p.raised, true)
  set('Soft', metal.legible(p.faint, p.raised, 4.4), p.raised)
  set('Accent', metal.legible(p.accent, p.raised, 4.4), p.raised)
  for name, from in pairs({ Error = 'DiagnosticError', Warn = 'DiagnosticWarn', Add = 'String', Change = 'Function', Delete = 'DiagnosticError' }) do
    set(name, get(from, p.ink), p.raised)
  end
  for name, color in pairs({ Normal = p.accent, Insert = get('String', p.ink), Visual = get('Statement', p.ink), Replace = get('DiagnosticError', p.ink), Command = get('DiagnosticWarn', p.ink) }) do
    local ink = metal.contrast(p.bg, color) > metal.contrast(p.ink, color) and p.bg or p.ink
    set(name .. 'Mode', ink, color, true)
    set(name .. 'Cap', color)
    set(name .. 'Join', color, p.raised)
  end
end

local function safe(text)
  return (text:gsub('[%c]', ' '):gsub('%%', '%%%%'))
end

local function file(buf)
  local type, name = vim.bo[buf].filetype, vim.api.nvim_buf_get_name(buf)
  if names[type] then
    return { { 'Text', names[type] } }
  end
  if vim.bo[buf].buftype == 'terminal' and not vim.b[buf].media then
    return { { 'Accent', '\u{f120} ' }, { 'Text', vim.b[buf].terminal_name or 'Terminal' } }
  end
  local short = name == '' and 'Sem nome' or vim.fn.fnamemodify(name, ':t')
  local ok, icons = pcall(require, 'nvim-web-devicons')
  local out = { { 'Accent', (ok and icons.get_icon(short, nil, { default = true }) or '') .. ' ' }, { 'Text', short } }
  if vim.bo[buf].modified then
    out[#out + 1] = { 'Accent', ' ●' }
  end
  if (vim.bo[buf].readonly or not vim.bo[buf].modifiable) and not vim.b[buf].media then
    out[#out + 1] = { 'Soft', ' \u{f023}' }
  end
  return out
end

-- The pieces, and how soon each one goes when there is no room: the biggest number first
local function parts(buf)
  local out = {}
  local function add(order, pieces)
    if #pieces > 0 then
      out[#out + 1] = { order = order, pieces = pieces }
    end
  end
  add(0, file(buf))

  local git, changes = vim.b[buf].gitsigns_status_dict, {}
  if git and git.head and git.head ~= '' then
    add(4, { { 'Soft', '\u{e0a0} ' .. git.head } })
    for _, c in ipairs({ { 'added', '+', 'Add' }, { 'changed', '~', 'Change' }, { 'removed', '-', 'Delete' } }) do
      if (git[c[1]] or 0) > 0 then
        changes[#changes + 1] = { c[3], (#changes > 0 and ' ' or '') .. c[2] .. git[c[1]] }
      end
    end
    add(5, changes)
  end

  local count, found = vim.diagnostic.count(buf), {}
  for _, c in ipairs({ { 1, '\u{f057}', 'Error' }, { 2, '\u{f071}', 'Warn' } }) do
    if (count[c[1]] or 0) > 0 then
      found[#found + 1] = { c[3], (#found > 0 and ' ' or '') .. c[2] .. ' ' .. count[c[1]] }
    end
  end
  add(2, found)

  local macro = vim.fn.reg_recording()
  if macro ~= '' then
    add(1, { { 'Error', '● ' }, { 'Text', 'gravando @' .. macro } })
  end
  if vim.v.hlsearch == 1 and vim.fn.mode() ~= 'c' then
    local ok, s = pcall(vim.fn.searchcount, { maxcount = 999, timeout = 20 })
    if ok and s.total and s.total > 0 then
      add(3, { { 'Accent', '\u{f002} ' }, { 'Text', ('%d/%d'):format(s.current, s.total) } })
    end
  end
  local _, work = next(busy)
  if work then
    add(6, { { 'Accent', '\u{f0453} ' }, { 'Soft', work } })
  end
  if note then
    add(1, { { 'Add', '\u{f00c} ' }, { 'Text', note } })
  end

  local line, last = vim.fn.line('.'), math.max(1, vim.fn.line('$'))
  if vim.bo[buf].buftype == '' then
    add(3, { { 'Accent', circles[math.max(1, math.ceil(line / last * 8))] .. ' ' }, { 'Soft', ('%d:%d'):format(line, vim.fn.charcol('.')) } })
  end
  return out
end

function M.draw()
  local buf = vim.api.nvim_get_current_buf()
  if vim.bo[buf].filetype == 'metal' then
    return ' '
  end
  local code = vim.api.nvim_get_mode().mode
  local mode = modes[code] or modes[code:sub(1, 1)] or modes.n
  local all = parts(buf)
  local function width()
    local n = vim.api.nvim_strwidth(mode[1]) + 7
    for i, part in ipairs(all) do
      n = n + (i > 1 and 3 or 0)
      for _, piece in ipairs(part.pieces) do
        n = n + vim.api.nvim_strwidth(piece[2])
      end
    end
    return n
  end
  while #all > 1 and width() > vim.o.columns - 2 do
    local worst = 1
    for i, part in ipairs(all) do
      worst = part.order >= all[worst].order and i or worst
    end
    table.remove(all, worst)
  end

  local out = { '%=', ('%%#Island%sCap#\u{e0b6}'):format(mode[2]), ('%%#Island%sMode#%s '):format(mode[2], mode[1]), ('%%#Island%sJoin#\u{e0b4}%%#IslandText# '):format(mode[2]) }
  for i, part in ipairs(all) do
    out[#out + 1] = i > 1 and '%#IslandSoft# · ' or ''
    for _, piece in ipairs(part.pieces) do
      out[#out + 1] = ('%%#Island%s#%s'):format(piece[1], safe(piece[2]))
    end
  end
  out[#out + 1] = '%#IslandText# %#IslandEdge#\u{e0b4}%#StatusLine#%='
  return table.concat(out)
end

local function redraw()
  vim.cmd.redrawstatus()
end

local function tell(text)
  note = text
  if note_timer then
    note_timer:stop()
    note_timer:close()
  end
  note_timer = vim.defer_fn(function()
    note, note_timer = nil, nil
    redraw()
  end, 1500)
  redraw()
end

vim.o.laststatus = 3 -- One for all the windows
vim.o.showmode = false
vim.o.ruler = false
vim.opt.shortmess:append('S') -- The island counts what was found
vim.o.statusline = "%!v:lua.require'island'.draw()"
colors()

local group = vim.api.nvim_create_augroup('MetalIsland', {})
local function on(events, run)
  vim.api.nvim_create_autocmd(events, { group = group, callback = run })
end
on('ColorScheme', colors)
on('BufWritePost', function()
  tell('salvo')
end)
on('TextYankPost', function()
  if vim.v.event.operator == 'y' then
    local n = #vim.v.event.regcontents
    tell(n == 1 and 'copiado' or n .. ' linhas copiadas')
  end
end)
on({ 'DiagnosticChanged', 'RecordingEnter', 'ModeChanged' }, redraw)
on('RecordingLeave', function()
  vim.schedule(redraw) -- It is still on until this ends
end)
on('User', function(ev)
  if ev.match == 'GitSignsUpdate' then
    redraw()
  end
end)
on('LspProgress', function(ev)
  local value = ev.data.params.value
  if type(value) ~= 'table' then
    return
  end
  local client = vim.lsp.get_client_by_id(ev.data.client_id)
  busy[ev.data.client_id] = value.kind ~= 'end' and ((client and client.name or 'LSP') .. (value.percentage and (' %d%%'):format(value.percentage) or '')) or nil
  redraw()
end)
on('LspDetach', function(ev)
  busy[ev.data.client_id] = nil
end)

return M
