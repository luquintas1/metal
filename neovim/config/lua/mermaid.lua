-- Mermaid diagrams drawn inside the markdown, in the place of their source, which comes back with the cursor.
-- <leader>vd opens one alone, to move around in, and <leader>vb takes it to the browser
local servers, metal = require('servers'), require('metal')
local M = {}
local ns = vim.api.nvim_create_namespace('metal_mermaid')
local drawn, waiting = {}, {} -- By source: { text } or { error }
local on = true
local script = vim.fs.normalize(vim.fn.stdpath('config')) .. '/servers/mermaid.mjs'

local function blocks(buf)
  local lines, out = vim.api.nvim_buf_get_lines(buf, 0, -1, false), {}
  if vim.bo[buf].filetype == 'mermaid' then
    return { { from = 0, to = #lines - 1, source = table.concat(lines, '\n'), whole = true } }
  end
  local from, fence, pad
  for i, line in ipairs(lines) do
    if not from then
      local space, ticks = line:match('^(%s*)(```+)%s*mermaid%s*$')
      if ticks then
        from, fence, pad = i, ticks, #space
      end
    elseif vim.startswith(vim.trim(line), fence) then
      local source = {}
      for j = from + 1, i - 1 do
        source[#source + 1] = lines[j]:sub(math.min(pad, #lines[j]:match('^%s*')) + 1)
      end
      out[#out + 1] = { from = from - 1, to = i - 1, source = table.concat(source, '\n') }
      from = nil
    end
  end
  return out
end

-- Lines and corners in one color, what is written in another
local function pieces(line)
  local out, kind, text = {}, nil, {}
  for _, c in ipairs(vim.fn.split(line, '\\zs')) do
    local n = vim.fn.char2nr(c)
    local k = (n >= 0x2500 and n <= 0x259f) and 'MermaidLine' or (n >= 0x25a0 and n <= 0x25ff) and 'MermaidTip' or 'MermaidText'
    if c == ' ' then
      k = kind or k
    end
    if k ~= kind and #text > 0 then
      out[#out + 1] = { table.concat(text), kind }
      text = {}
    end
    kind = k
    text[#text + 1] = c
  end
  out[#out + 1] = { table.concat(text), kind }
  return out
end

local function split(text)
  local lines = vim.split((text:gsub('%s+$', '')), '\n')
  for i, l in ipairs(lines) do
    lines[i] = l:gsub('%s+$', '')
  end
  return lines
end

local function colors()
  local p = metal.now or metal.fallback
  vim.api.nvim_set_hl(0, 'MermaidLine', { fg = metal.legible(p.faint, p.bg, 3) })
  vim.api.nvim_set_hl(0, 'MermaidTip', { fg = metal.legible(p.accent, p.bg, 3) })
  vim.api.nvim_set_hl(0, 'MermaidText', { fg = p.ink })
end

local draw

local function ask(list)
  local need = {}
  for _, b in ipairs(list) do
    if not drawn[b.source] and not waiting[b.source] and vim.trim(b.source) ~= '' then
      waiting[b.source] = true
      need[#need + 1] = b.source
    end
  end
  if #need == 0 then
    return
  end
  local cmd = { servers.node('')[1], script, servers.dir }
  vim.system(cmd, { stdin = vim.json.encode(need), text = true, timeout = 15000 }, vim.schedule_wrap(function(r)
    local ok, out = pcall(vim.json.decode, r.stdout or '')
    for i, source in ipairs(need) do
      waiting[source] = nil
      drawn[source] = ok and out[i] or { error = 'não deu para desenhar' }
    end
    for _, win in ipairs(vim.api.nvim_list_wins()) do
      draw(vim.api.nvim_win_get_buf(win))
    end
  end))
end

draw = function(buf)
  if not vim.api.nvim_buf_is_valid(buf) or not vim.b[buf].mermaid then
    return
  end
  vim.api.nvim_buf_clear_namespace(buf, ns, 0, -1)
  if not on then
    return
  end
  local win = vim.fn.bufwinid(buf)
  local line = win ~= -1 and vim.api.nvim_win_get_cursor(win)[1] - 1 or -1
  local list = blocks(buf)
  for _, b in ipairs(list) do
    local d = drawn[b.source]
    local inside = b.whole or (line >= b.from and line <= b.to)
    if d and d.text then
      local lines, wide = { { { '', 'MermaidText' } } }, 0
      for _, l in ipairs(split(d.text)) do
        wide = math.max(wide, vim.api.nvim_strwidth(l))
        lines[#lines + 1] = vim.list_extend({ { '  ', 'MermaidText' } }, pieces(l))
      end
      local room = win ~= -1 and vim.api.nvim_win_get_width(win) - 6 or 200
      if wide > room then
        lines[#lines + 1] = { { '  maior que a janela: Espaço v d abre inteiro', 'Comment' } }
      end
      lines[#lines + 1] = { { '', 'MermaidText' } }
      -- On the line after the block, since the ones of the block are hidden
      local last = vim.api.nvim_buf_line_count(buf) - 1
      local at, above = b.to + 1, true
      if b.to >= last then
        at, above, inside = b.to, false, true -- Nothing after it to hold the drawing
      end
      vim.api.nvim_buf_set_extmark(buf, ns, at, 0, { virt_lines = lines, virt_lines_above = above })
      if not inside then
        vim.api.nvim_buf_set_extmark(buf, ns, b.from, 0, { end_row = b.to, end_col = 0, conceal_lines = '' })
      end
    elseif d and d.error then
      vim.api.nvim_buf_set_extmark(buf, ns, b.to, 0, { virt_lines = { { { '  este tipo só aparece no navegador: Espaço v b', 'DiagnosticWarn' } } } })
    end
  end
  ask(list)
end

local function here()
  local line = vim.api.nvim_win_get_cursor(0)[1] - 1
  local best
  for _, b in ipairs(blocks(0)) do
    if not best or b.from <= line + 1 then
      best = b
    end
  end
  return best
end

function M.alone()
  local b = here()
  local d = b and drawn[b.source]
  if not d or not d.text then
    return vim.notify(d and d.error or 'Nenhum diagrama aqui', vim.log.levels.WARN)
  end
  vim.cmd.tabnew()
  local buf = vim.api.nvim_get_current_buf()
  local lines = split(d.text)
  vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  for i, l in ipairs(lines) do
    local col = 0
    for _, piece in ipairs(pieces(l)) do
      vim.api.nvim_buf_set_extmark(buf, ns, i - 1, col, { end_col = col + #piece[1], hl_group = piece[2] })
      col = col + #piece[1]
    end
  end
  vim.bo[buf].buftype, vim.bo[buf].bufhidden, vim.bo[buf].modifiable = 'nofile', 'wipe', false
  vim.b[buf].no_session = true
  for name, value in pairs({ wrap = false, number = false, relativenumber = false, signcolumn = 'no', list = false, sidescrolloff = 8 }) do
    vim.api.nvim_set_option_value(name, value, { scope = 'local' })
  end
  vim.keymap.set('n', 'q', '<cmd>tabclose<CR>', { buffer = buf })
end

function M.browser()
  local b = here()
  if not b then
    return vim.notify('Nenhum diagrama aqui', vim.log.levels.WARN)
  end
  local p = metal.now or metal.fallback
  local vars = { background = p.bg, primaryColor = p.raised, primaryTextColor = p.ink, primaryBorderColor = p.accent, lineColor = p.faint, textColor = p.ink, fontFamily = 'IBM Plex Mono, monospace' }
  local config = vim.json.encode({ startOnLoad = true, securityLevel = 'strict', theme = 'base', themeVariables = vars })
  local text = b.source:gsub('&', '&amp;'):gsub('<', '&lt;')
  local html = ([[<!doctype html><meta charset="utf-8"><title>mermaid</title>
<style>body{margin:0;min-height:100vh;display:grid;place-items:center;background:%s;color:%s}.mermaid{padding:32px}</style>
<pre class="mermaid">%s</pre><script src="%s"></script><script>mermaid.initialize(%s)</script>]]):format(p.bg, p.ink, text, vim.uri_from_fname(servers.dir .. 'mermaid/dist/mermaid.min.js'), config)
  local out = vim.fs.normalize(vim.fn.stdpath('cache')) .. '/mermaid.html'
  local file = assert(io.open(out, 'w'))
  file:write(html)
  file:close()
  vim.ui.open(out)
  return out
end

colors()
local group = vim.api.nvim_create_augroup('MetalMermaid', {})
vim.api.nvim_create_autocmd('ColorScheme', { group = group, callback = colors })
vim.api.nvim_create_autocmd('FileType', { group = group, pattern = { 'markdown', 'mermaid' }, callback = function(ev)
  if vim.b[ev.buf].mermaid or vim.bo[ev.buf].buftype ~= '' then
    return
  end
  vim.b[ev.buf].mermaid = true
  local timer
  local function later(ms)
    return function()
      if timer then
        timer:stop()
      end
      timer = vim.defer_fn(function()
        draw(ev.buf)
      end, ms)
    end
  end
  vim.api.nvim_create_autocmd({ 'TextChanged', 'TextChangedI' }, { group = group, buffer = ev.buf, callback = later(400) })
  vim.api.nvim_create_autocmd({ 'CursorMoved', 'BufWinEnter', 'InsertLeave' }, { group = group, buffer = ev.buf, callback = later(20) })
  later(20)()
end })
vim.keymap.set('n', '<leader>vd', M.alone, { desc = 'Mermaid: só este diagrama, inteiro' })
vim.keymap.set('n', '<leader>vb', M.browser, { desc = 'Mermaid: abrir no navegador' })
vim.keymap.set('n', '<leader>vt', function()
  on = not on
  draw(vim.api.nvim_get_current_buf())
end, { desc = 'Mermaid: desenho ou código' })

return M
