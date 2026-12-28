-- Images, videos, sounds and PDFs, that would open as noise. Neovide can't draw pictures yet, so here is
-- one made of blocks (chafa), the text of the PDF (pdftotext, that comes with Git), and Enter for the real thing
local kinds = {
  image = { 'png', 'jpg', 'jpeg', 'webp', 'gif', 'tif', 'tiff', 'qoi', 'bmp', 'ico', 'avif', 'heic', 'jxl' },
  video = { 'mp4', 'mkv', 'webm', 'mov', 'avi', 'm4v', 'wmv' },
  sound = { 'mp3', 'flac', 'wav', 'ogg', 'opus', 'm4a' },
  pdf = { 'pdf' },
}
local drawn = { png = true, jpg = true, jpeg = true, webp = true, gif = true, tif = true, tiff = true, qoi = true } -- By chafa itself
local M = {}

local function tool(name, ...)
  for _, path in ipairs({ ... }) do
    if vim.uv.fs_stat(path) then
      return path
    end
  end
  local found = vim.fn.exepath(name)
  return found ~= '' and found or nil
end

local home = vim.fs.normalize(vim.env.USERPROFILE or '~')
local function chafa()
  return tool('chafa')
end
local function mpv()
  return tool('mpv', require('tools').dir .. '/mpv/mpv.exe', home .. '/tools/mpv/mpv.exe')
end
local function pdftotext()
  local git = vim.fn.exepath('git')
  local root = git ~= '' and vim.fs.dirname(vim.fs.dirname(vim.fs.normalize(git))) or 'C:/Program Files/Git'
  return tool('pdftotext', root .. '/mingw64/bin/pdftotext.exe', 'C:/Program Files/Git/mingw64/bin/pdftotext.exe')
end

local function size(file)
  local n = (vim.uv.fs_stat(file) or { size = 0 }).size
  return n >= 1048576 and ('%.1f MB'):format(n / 1048576) or ('%d KB'):format(math.ceil(n / 1024))
end

-- The real thing: mpv for what it plays, or the program Windows has for it
local function open(file, kind)
  local player = kind ~= 'pdf' and mpv()
  if not player then
    return vim.ui.open(file)
  end
  local args = { player, '--force-window=yes' }
  if kind == 'image' then
    vim.list_extend(args, { '--image-display-duration=inf', '--loop-file=inf' })
  end
  vim.list_extend(args, { '--', file })
  vim.system(args, { detach = true })
end

local function keys(buf, file, kind)
  local function map(key, desc, run)
    vim.keymap.set('n', key, run, { buffer = buf, nowait = true, desc = desc })
  end
  map('<CR>', 'Abrir de verdade', function()
    open(file, kind)
  end)
  map('<2-LeftMouse>', 'Abrir de verdade', function()
    open(file, kind)
  end)
  map('gx', 'Abrir no programa do Windows', function()
    vim.ui.open(file)
  end)
end

-- A picture chafa can read: the file, or a frame of it that mpv takes out
local function picture(file, kind, done)
  local ext = vim.fn.fnamemodify(file, ':e'):lower()
  if kind == 'image' and drawn[ext] then
    return done(file)
  end
  local player = mpv()
  if not player then
    return done(nil)
  end
  local out = vim.fn.tempname() .. '.png'
  local args = { player, '--no-config', '--no-audio', '--frames=1', '--of=image2', '--ovc=png', '--o=' .. out }
  if kind == 'video' then
    args[#args + 1] = '--start=10%' -- The first frame is often black
  end
  vim.list_extend(args, { '--', file })
  vim.system(args, { timeout = 10000 }, vim.schedule_wrap(function()
    done(vim.uv.fs_stat(out) and out or nil)
  end))
end

local function draw(s)
  local win = vim.fn.bufwinid(s.buf)
  if win == -1 or not s.ready then
    return
  end
  local wide, high = vim.api.nvim_win_get_width(win), vim.api.nvim_win_get_height(win)
  if s.wide == wide and s.high == high then
    return
  end
  s.wide, s.high = wide, high
  local function show(text)
    if not vim.api.nvim_buf_is_valid(s.buf) or s.wide ~= wide or s.high ~= high then
      return
    end
    local lines = text ~= '' and vim.split(vim.trim(text:gsub('\r', '')), '\n') or {}
    local what = { image = 'abre a imagem', video = 'assiste', sound = 'toca' }
    local hint = ('%s  ·  %s  ·  Enter %s'):format(vim.fs.basename(s.file), size(s.file), what[s.kind])
    local top = math.max(1, math.floor((high - #lines - 2) / 2) + 1)
    local out = { '\27[0m\27[2J\27[3J\27[?25l' }
    for i, line in ipairs(lines) do
      out[#out + 1] = ('\27[%d;1H%s\27[0m'):format(top + i - 1, line)
    end
    local left = math.max(1, math.floor((wide - vim.api.nvim_strwidth(hint)) / 2) + 1)
    out[#out + 1] = ('\27[%d;%dH\27[2m%s\27[0m\27[1;1H'):format(math.min(high, top + #lines + 1), left, hint)
    vim.api.nvim_chan_send(s.chan, table.concat(out))
  end
  local program = chafa()
  if not s.picture or not program then
    return show('')
  end
  vim.system({
    program, '--format=symbols', '--symbols=space+solid+half+quad', '--colors=full', '--animate=off', '--polite=on', '--probe=off',
    '--font-ratio=0.46', '--align=center', '--scale=max', ('--size=%dx%d'):format(wide, math.max(1, high - 2)), s.picture,
  }, { text = true, timeout = 10000 }, vim.schedule_wrap(function(r)
    show(r.code == 0 and r.stdout or '')
  end))
end

local shown = {} -- By buffer

local function show_media(buf, file, kind)
  local s = shown[buf]
  if not s then
    s = { buf = buf, file = file, kind = kind, chan = vim.api.nvim_open_term(buf, {}) }
    shown[buf] = s
  end
  s.wide, s.ready = nil, false
  picture(file, kind, function(path)
    s.picture, s.ready = path, true
    if vim.api.nvim_buf_is_valid(buf) then
      draw(s)
    end
  end)
end

local function show_pdf(buf, file)
  local function put(lines)
    if not vim.api.nvim_buf_is_valid(buf) then
      return
    end
    vim.bo[buf].modifiable = true
    vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
    vim.bo[buf].modifiable, vim.bo[buf].modified = false, false
  end
  vim.bo[buf].buftype, vim.bo[buf].swapfile, vim.bo[buf].undofile = 'nowrite', false, false -- The PDF is never written over
  local head = ('%s  ·  %s  ·  Enter abre o PDF'):format(vim.fs.basename(file), size(file))
  local program = pdftotext()
  if not program then
    return put({ head })
  end
  put({ head, '', 'lendo...' })
  vim.system({ program, '-layout', '-enc', 'UTF-8', file, '-' }, { timeout = 20000 }, vim.schedule_wrap(function(r)
    local text = (r.stdout or ''):gsub('\r', '')
    if vim.trim(text:gsub('\f', '')) == '' then
      return put({ head, '', r.code == 0 and 'Este PDF não tem texto: deve ser uma imagem digitalizada.' or 'Não deu para ler este PDF.' })
    end
    local lines, page = { head, '' }, 1
    for part in (text:gsub('\f$', '') .. '\f'):gmatch('(.-)\f') do
      if page > 1 then
        vim.list_extend(lines, { '', ('── %d ──'):format(page), '' })
      end
      vim.list_extend(lines, vim.split(part:gsub('%s+$', ''), '\n'))
      page = page + 1
    end
    put(lines)
  end))
end

local group = vim.api.nvim_create_augroup('Media', {})
for kind, endings in pairs(kinds) do
  local pattern = {}
  for _, e in ipairs(endings) do
    -- Without regard to case
    pattern[#pattern + 1] = '*.' .. e:gsub('%a', function(c)
      return '[' .. c .. c:upper() .. ']'
    end)
  end
  vim.api.nvim_create_autocmd('BufReadCmd', { group = group, pattern = pattern, callback = function(ev)
    local file = vim.fs.normalize(vim.fn.fnamemodify(ev.match, ':p'))
    vim.b[ev.buf].media = kind
    if not vim.uv.fs_stat(file) then
      return
    end
    keys(ev.buf, file, kind)
    if kind == 'pdf' then
      show_pdf(ev.buf, file)
    else
      show_media(ev.buf, file, kind)
    end
  end })
end

-- These come after the window has its place
vim.api.nvim_create_autocmd({ 'WinResized', 'VimResized', 'BufWinEnter' }, { group = group, callback = function()
  vim.schedule(function()
    for _, s in pairs(shown) do
      draw(s)
    end
  end)
end })
vim.api.nvim_create_autocmd('BufWipeout', { group = group, callback = function(ev)
  shown[ev.buf] = nil
end })
-- The window's own options, which go back when another file comes to it
vim.api.nvim_create_autocmd('BufWinEnter', { group = group, callback = function(ev)
  if vim.b[ev.buf].media and vim.b[ev.buf].media ~= 'pdf' then
    for name, value in pairs({ signcolumn = 'no', list = false, number = false, relativenumber = false, wrap = false }) do
      vim.api.nvim_set_option_value(name, value, { scope = 'local' })
    end
  end
end })

return M
