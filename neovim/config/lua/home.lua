-- The first screen: the logo of Metal, the last projects and what is used the most. `:Metal` brings it back
local metal, logo = require('metal'), require('logo')
local M = {}
local ns, logo_ns = vim.api.nvim_create_namespace('metal_home'), vim.api.nvim_create_namespace('metal_logo')
local state -- Of the one that is open: buf, items by line, logo's size and place, timer

-- The folders of the last files, up to their .git
local function projects()
  local found, seen = {}, {}
  local function add(dir)
    local key = dir and vim.fs.normalize(dir):lower()
    if key and not seen[key] and #found < 5 and vim.uv.fs_stat(dir) then
      seen[key] = true
      found[#found + 1] = vim.fs.normalize(dir)
    end
  end
  for i, file in ipairs(vim.v.oldfiles) do
    if i > 60 or #found == 5 then
      break
    end
    -- Not in the network, which may be slow to answer
    if file:match('^%a:[\\/]') and vim.uv.fs_stat(file) then
      add(vim.fs.root(file, '.git'))
    end
  end
  for _, dir in ipairs({ metal.dotfiles .. '/metal', metal.dotfiles }) do
    if vim.uv.fs_stat(dir .. '/.git') then
      add(dir)
    end
  end
  return found
end

local function pick(name)
  return function()
    require('telescope.builtin')[name]()
  end
end

local function entries()
  local all = {}
  for i, dir in ipairs(projects()) do
    all[#all + 1] = { key = tostring(i), icon = '\u{f07b}', text = vim.fs.basename(dir), note = vim.fn.fnamemodify(vim.fs.dirname(dir), ':~'):gsub('\\', '/'), run = function()
      if not require('session').load(dir) then
        pick('find_files')()
      end
    end }
  end
  all[#all + 1] = false -- A space
  vim.list_extend(all, {
    { key = 'r', icon = '\u{f1da}', text = 'Arquivos recentes', run = pick('oldfiles') },
    { key = 'f', icon = '\u{f002}', text = 'Buscar arquivo', run = pick('find_files') },
    { key = 'g', icon = '\u{f0c7c}', text = 'Buscar no código', run = pick('live_grep') },
    { key = 'o', icon = '\u{f07c}', text = 'Abrir pasta', run = function() vim.cmd.Oil() end },
    { key = 'n', icon = '\u{f15b}', text = 'Arquivo novo', run = function() vim.cmd.enew() end },
    { key = '?', icon = '\u{f11c}', text = 'Comandos', run = function() require('commands').open() end },
    { key = 'c', icon = '\u{f013}', text = 'Configuração', run = function()
      local config = vim.uv.fs_realpath(vim.fn.stdpath('config'))
      vim.cmd.cd(vim.fn.fnameescape(vim.fs.root(config, '.git') or config))
      vim.cmd.edit(vim.fn.fnameescape(config .. '/init.lua'))
    end },
    { key = 'q', icon = '\u{f0a48}', text = 'Sair', run = function() vim.cmd.quitall() end },
  })
  return all
end

local function colors()
  local p = metal.now or metal.fallback
  vim.api.nvim_set_hl(0, 'MetalKey', { fg = p.accent, bold = true })
  vim.api.nvim_set_hl(0, 'MetalText', { fg = p.ink })
  vim.api.nvim_set_hl(0, 'MetalNote', { fg = p.faint })
  logo.recolor()
end

local function draw_logo(side)
  local s = state
  if not s or s.rows == 0 or not vim.api.nvim_buf_is_valid(s.buf) then
    return
  end
  for i, pieces in ipairs(logo.rows(s.cols, s.rows, side)) do
    vim.api.nvim_buf_set_extmark(s.buf, logo_ns, s.top + i - 1, 0, { id = i, virt_text = pieces, virt_text_win_col = s.left })
  end
end

local function swing()
  local s = state
  if not s or s.timer then
    return
  end
  local began, timer = vim.uv.hrtime(), assert(vim.uv.new_timer())
  s.timer = timer
  timer:start(0, 33, vim.schedule_wrap(function()
    if s.timer ~= timer then
      return
    end
    local side = state == s and logo.turn((vim.uv.hrtime() - began) / 1e9)
    if not side then
      s.timer = nil
      timer:stop()
      timer:close()
    end
    if state == s then
      draw_logo(side or logo.REST)
    end
  end))
end

local WIDTH = 46

local function draw()
  local s = state
  local win = s and vim.fn.bufwinid(s.buf) or -1
  if win == -1 then
    return
  end
  local wide, high = vim.api.nvim_win_get_width(win), vim.api.nvim_win_get_height(win)
  local under = #s.all + 2
  s.cols = math.min(78, wide - 4)
  s.rows = math.floor(s.cols * logo.RATIO + 0.999)
  if s.rows + under > high then -- A smaller one, or none
    s.rows = high - under
    s.cols = math.floor(s.rows / logo.RATIO)
    if s.rows < 6 then
      s.rows, s.cols = 0, 0
    end
  end
  s.top, s.left = math.max(0, math.floor((high - s.rows - under) / 2)), math.floor((wide - s.cols) / 2)

  local across = math.min(WIDTH, wide - 2)
  local pad = (' '):rep(math.floor((wide - across) / 2))
  local lines, marks, old = {}, {}, vim.api.nvim_win_get_cursor(win)[1]
  local at = s.items and s.items[old]
  for _ = 1, s.top + s.rows + 2 do
    lines[#lines + 1] = ''
  end
  s.items, s.col = {}, #pad
  for _, item in ipairs(s.all) do
    if item then
      lines[#lines + 1] = pad .. item.key .. '   ' .. item.icon .. '  ' .. item.text
      s.items[#lines] = item
      marks[#marks + 1] = { #lines - 1, item }
    else
      lines[#lines + 1] = ''
    end
  end
  vim.bo[s.buf].modifiable = true
  vim.api.nvim_buf_set_lines(s.buf, 0, -1, false, lines)
  vim.bo[s.buf].modifiable = false
  vim.api.nvim_buf_clear_namespace(s.buf, ns, 0, -1)
  vim.api.nvim_buf_clear_namespace(s.buf, logo_ns, 0, -1)
  local first
  for _, mark in ipairs(marks) do
    local row, item = mark[1], mark[2]
    vim.api.nvim_buf_set_extmark(s.buf, ns, row, #pad, { end_col = #pad + 1, hl_group = 'MetalKey' })
    vim.api.nvim_buf_set_extmark(s.buf, ns, row, #pad + 1, { end_col = #lines[row + 1], hl_group = 'MetalText' })
    if item.note then
      local note = item.note
      local room = across - 10 - vim.api.nvim_strwidth(item.text)
      if vim.api.nvim_strwidth(note) <= room then
        vim.api.nvim_buf_set_extmark(s.buf, ns, row, 0, { virt_text = { { note, 'MetalNote' } }, virt_text_win_col = #pad + across - vim.api.nvim_strwidth(note) })
      end
    end
    first = first or row + 1
    if item == at then
      first = row + 1
    end
  end
  s.line = first
  vim.api.nvim_win_set_cursor(win, { first, #pad })
  draw_logo(logo.REST)
end

-- The cursor only stops at the items, so that it slides from one to the other
local function follow()
  local s = state
  local line, col = unpack(vim.api.nvim_win_get_cursor(0))
  if not s.items[line] then
    local step = line >= s.line and 1 or -1
    local to = line
    while to >= 1 and to <= vim.api.nvim_buf_line_count(s.buf) and not s.items[to] do
      to = to + step
    end
    line = s.items[to] and to or s.line
  end
  s.line = line
  if line ~= vim.api.nvim_win_get_cursor(0)[1] or col ~= s.col then
    vim.api.nvim_win_set_cursor(0, { line, s.col })
  end
end

function M.open()
  if state and vim.api.nvim_buf_is_valid(state.buf) and vim.fn.bufwinid(state.buf) ~= -1 then
    vim.api.nvim_set_current_win(vim.fn.bufwinid(state.buf))
    return swing()
  end
  local buf = vim.api.nvim_create_buf(false, true)
  local win = vim.api.nvim_get_current_win()
  state = { buf = buf, all = entries() }
  vim.bo[buf].bufhidden = 'wipe'
  vim.api.nvim_win_set_buf(win, buf)
  vim.bo[buf].filetype = 'metal'
  -- Local to this buffer in this window: the next file gets its own back
  for name, value in pairs({ number = false, relativenumber = false, signcolumn = 'no', list = false, cursorline = false, wrap = false, foldcolumn = '0', scrolloff = 0 }) do
    vim.api.nvim_set_option_value(name, value, { scope = 'local', win = win })
  end

  local function map(key, run)
    vim.keymap.set('n', key, run, { buffer = buf, nowait = true, silent = true })
  end
  for _, item in ipairs(state.all) do
    if item then
      map(item.key, item.run)
    end
  end
  local function here()
    local item = state.items[vim.api.nvim_win_get_cursor(0)[1]]
    if item then
      item.run()
    end
  end
  map('<CR>', here)
  map('<2-LeftMouse>', here)
  map('m', swing)

  local group = vim.api.nvim_create_augroup('MetalHome', {})
  vim.api.nvim_create_autocmd('CursorMoved', { group = group, buffer = buf, callback = follow })
  vim.api.nvim_create_autocmd({ 'VimResized', 'WinResized' }, { group = group, callback = draw })
  vim.api.nvim_create_autocmd('ColorScheme', { group = group, callback = function()
    colors()
    draw()
    swing()
  end })
  vim.api.nvim_create_autocmd('BufWipeout', { group = group, buffer = buf, callback = function()
    state = nil
    vim.api.nvim_del_augroup_by_id(group)
  end })
  colors()
  draw()
  swing()
end

vim.api.nvim_create_user_command('Metal', M.open, { desc = 'The first screen' })

-- Only when nothing else was asked for
local piped = false
vim.api.nvim_create_autocmd('StdinReadPre', { callback = function()
  piped = true
end })
vim.api.nvim_create_autocmd('VimEnter', { callback = function()
  local empty = vim.api.nvim_buf_line_count(0) == 1 and vim.api.nvim_buf_get_lines(0, 0, 1, false)[1] == ''
  if vim.fn.argc() == 0 and not piped and empty and vim.api.nvim_buf_get_name(0) == '' and vim.bo.filetype == '' and #vim.api.nvim_list_uis() > 0 then
    M.open()
    -- From `/nvim project`, in the spotlight of Metal
    if vim.env.METAL_PROJECT then
      vim.env.METAL_PROJECT = nil
      vim.schedule(function()
        if not require('session').load() then
          pick('find_files')()
        end
      end)
    end
  end
end })

return M
