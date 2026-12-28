-- Terminals that hide and come back with what they were running: one that floats, and the AIs at the side
local M = {}
local open = {} -- By name: buf, win
local last_ai

local ais = { -- Only the ones that are installed show up
  { name = 'Claude', cmd = 'claude', key = 'c' },
  { name = 'Codex', cmd = 'codex', key = 'x' },
  { name = 'Gemini', cmd = 'gemini', key = 'g' },
  { name = 'OpenCode', cmd = 'opencode', key = 'o' },
}

local function shell()
  if vim.fn.executable('pwsh') == 1 then
    return { 'pwsh', '-NoLogo' }
  end
  -- The one of the Microsoft Store is an alias, that Neovim doesn't see and only a shell opens
  if vim.uv.fs_lstat((vim.env.LOCALAPPDATA or '') .. '/Microsoft/WindowsApps/pwsh.exe') then
    return { 'cmd.exe', '/d', '/c', 'pwsh', '-NoLogo' }
  end
  return { 'powershell', '-NoLogo' }
end

local function root()
  local file = vim.bo.buftype == '' and vim.api.nvim_buf_get_name(0) or ''
  return file ~= '' and vim.fs.root(file, '.git') or vim.fn.getcwd()
end

local function float()
  local wide, high = math.floor(vim.o.columns * 0.86), math.floor(vim.o.lines * 0.8)
  return {
    relative = 'editor', width = wide, height = high, style = 'minimal', border = 'rounded', title = '  Terminal ', title_pos = 'center',
    col = math.floor((vim.o.columns - wide) / 2) - 1, row = math.max(0, math.floor((vim.o.lines - high) / 2) - 2),
  }
end

local function side()
  return { split = 'right', win = -1, width = math.max(50, math.floor(vim.o.columns * 0.38)) }
end

local function shown(t)
  return t and t.win and vim.api.nvim_win_is_valid(t.win) and vim.api.nvim_win_get_buf(t.win) == t.buf
end

local function show(name, cmd, place)
  local t = open[name]
  if shown(t) then
    vim.api.nvim_set_current_win(t.win)
  else
    local cwd, new = root(), not (t and vim.api.nvim_buf_is_valid(t.buf))
    if new then
      t = { buf = vim.api.nvim_create_buf(false, true) }
      open[name] = t
    end
    t.place = place
    t.win = vim.api.nvim_open_win(t.buf, true, place())
    for option, value in pairs({ number = false, relativenumber = false, signcolumn = 'no', list = false, cursorline = false, winfixwidth = place == side, winfixbuf = true }) do
      vim.api.nvim_set_option_value(option, value, { scope = 'local', win = t.win })
    end
    if new then
      vim.b[t.buf].terminal_name = name
      t.job = vim.fn.jobstart(cmd, { term = true, cwd = cwd, on_exit = function()
        open[name] = nil
        if vim.api.nvim_buf_is_valid(t.buf) then
          vim.api.nvim_buf_delete(t.buf, { force = true })
        end
        vim.cmd.checktime()
      end })
    end
  end
  vim.cmd.startinsert()
  return t
end

function M.hide(name)
  local t = open[name]
  if not shown(t) then
    return false
  end
  if #vim.api.nvim_tabpage_list_wins(0) == 1 then
    vim.wo[t.win].winfixbuf = false
    vim.cmd.enew() -- The last window can't be closed
  else
    vim.api.nvim_win_close(t.win, true)
  end
  vim.cmd.stopinsert()
  vim.cmd.checktime() -- What was changed outside comes in
  return true
end

function M.toggle()
  if not M.hide('Terminal') then
    show('Terminal', shell(), float)
  end
end

local function installed()
  return vim.tbl_filter(function(ai)
    return vim.fn.executable(ai.cmd) == 1
  end, ais)
end

function M.ai(ai)
  ai = ai or last_ai or installed()[1]
  if not ai then
    return vim.notify('Nenhuma IA de terminal encontrada (claude, codex, gemini, opencode)', vim.log.levels.WARN)
  end
  last_ai = ai
  if M.hide(ai.name) then
    return
  end
  -- Most are scripts (.cmd), which only a shell runs
  show(ai.name, { 'cmd.exe', '/d', '/c', ai.cmd }, side)
end

-- Tells the AI which file or lines are being talked about. Nothing is sent until you press Enter there
function M.mention()
  local file = vim.api.nvim_buf_get_name(0)
  if vim.bo.buftype ~= '' or file == '' then
    return
  end
  local dir = root()
  local name = vim.fs.relpath(dir, vim.fs.normalize(file)) or vim.fs.normalize(file)
  local text = '@' .. name
  if vim.fn.mode():match('[vV\22]') then
    local a, b = vim.fn.line('v'), vim.fn.line('.')
    text = ('%s linhas %d-%d'):format(text, math.min(a, b), math.max(a, b))
    vim.api.nvim_feedkeys(vim.keycode('<Esc>'), 'nx', false)
  end
  if vim.bo.modified then
    vim.cmd('silent update') -- The AI reads the file in the disk
  end
  local ai = last_ai or installed()[1]
  if not ai then
    return M.ai()
  end
  last_ai = ai
  local fresh = not open[ai.name]
  local t = show(ai.name, { 'cmd.exe', '/d', '/c', ai.cmd }, side)
  vim.defer_fn(function()
    if open[ai.name] == t then
      vim.api.nvim_chan_send(t.job, text .. ' ')
    end
  end, fresh and 2500 or 50)
end

local function map(mode, key, run, desc)
  vim.keymap.set(mode, key, run, { desc = desc })
end
map({ 'n', 't', 'i' }, "<C-'>", M.toggle, 'Abrir ou esconder o terminal')
map('n', '<leader>tt', M.toggle, 'Abrir ou esconder o terminal')
map('n', '<leader>aa', function() M.ai() end, 'IA ao lado do código')
map({ 'n', 'x' }, '<leader>as', M.mention, 'IA: citar este arquivo ou a seleção')
for _, ai in ipairs(installed()) do
  map('n', '<leader>a' .. ai.key, function() M.ai(ai) end, 'IA: ' .. ai.name)
end
-- Out of a terminal as out of any window
for _, key in ipairs({ 'h', 'j', 'k', 'l' }) do
  map('t', '<C-w>' .. key, '<C-\\><C-n><C-w>' .. key, 'Ir para a janela ao lado')
end

local group = vim.api.nvim_create_augroup('MetalTerminal', {})
vim.api.nvim_create_autocmd('BufEnter', { group = group, callback = function(ev)
  if vim.b[ev.buf].terminal_name then
    vim.cmd.startinsert()
  end
end })
vim.api.nvim_create_autocmd('VimResized', { group = group, callback = function()
  local t = open.Terminal
  if shown(t) then
    vim.api.nvim_win_set_config(t.win, float())
  end
end })
-- Files the AI changed come in by themselves
vim.o.autoread = true
vim.api.nvim_create_autocmd({ 'FocusGained', 'CursorHold', 'TermLeave' }, { group = group, callback = function()
  if vim.fn.getcmdwintype() == '' then
    vim.cmd('silent! checktime')
  end
end })

return M
