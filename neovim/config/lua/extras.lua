-- Small helpers for the everyday
local metal = require('metal')
local function map(mode, key, run, desc)
  vim.keymap.set(mode, key, run, { desc = desc })
end

-- TreeSJ: a list or an object in one line, or in many
require('treesj').setup({ use_default_keymaps = false, max_join_length = 400 })
map('n', '<leader>j', function() require('treesj').toggle() end, 'Juntar ou abrir em várias linhas')

-- Tabout: Tab leaves the brackets and the quotes. Snippets come first
require('tabout').setup({ tabkey = '', backwards_tabkey = '', act_as_tab = true, enable_backwards = true, completion = false })
vim.keymap.set('i', '<Tab>', function()
  if vim.snippet.active({ direction = 1 }) then
    return '<Cmd>lua vim.snippet.jump(1)<CR>'
  end
  return '<Plug>(TaboutMulti)'
end, { expr = true, remap = true, desc = 'Sair dos parênteses ou aspas' })
vim.keymap.set('i', '<S-Tab>', function()
  if vim.snippet.active({ direction = -1 }) then
    return '<Cmd>lua vim.snippet.jump(-1)<CR>'
  end
  return '<Plug>(TaboutBackMulti)'
end, { expr = true, remap = true, desc = 'Voltar para dentro dos parênteses ou aspas' })

-- Modicator: the number of the line has the color of the mode, the same as in the island
vim.o.number, vim.o.cursorline = true, true
local function modes()
  local function color(name)
    return { fg = vim.api.nvim_get_hl(0, { name = 'Island' .. name .. 'Cap', link = false }).fg, bold = true }
  end
  for mode, from in pairs({ Normal = 'Normal', Insert = 'Insert', Visual = 'Visual', Select = 'Visual', Command = 'Command', Replace = 'Replace', Terminal = 'Insert', TerminalNormal = 'Normal' }) do
    vim.api.nvim_set_hl(0, mode .. 'Mode', color(from))
  end
  local p = metal.now or metal.fallback
  vim.api.nvim_set_hl(0, 'CursorLine', { bg = metal.mix(p.bg, p.ink, 0.05) })
end
modes()
vim.api.nvim_create_autocmd('ColorScheme', { callback = modes }) -- After the one of the island, and before Modicator's
require('modicator').setup({ show_warnings = false })

-- Tiny-cmdline: the command line in the middle, as the spotlight of Metal
vim.o.cmdheight = 0
require('vim._core.ui2').enable({ msg = { targets = 'msg' } }) -- Messages in the corner: under the line, they would pull it down
require('tiny-cmdline').setup({ width = { value = '50%', min = 40, max = 90 }, position = { x = '50%', y = '28%' }, border = 'rounded' })

-- Hlslens: how many were found, and which one this is, beside each one
require('hlslens').setup({ calm_down = true, nearest_only = true })
for key, desc in pairs({ n = 'Próximo resultado da busca', N = 'Resultado anterior da busca' }) do
  map('n', key, function()
    pcall(vim.cmd, 'normal! ' .. vim.v.count1 .. key .. 'zz')
    require('hlslens').start()
  end, desc)
end
for _, key in ipairs({ '*', '#' }) do
  map('n', key, key .. "<Cmd>lua require('hlslens').start()<CR>", 'Buscar a palavra sob o cursor')
end

-- Chainsaw: logs to find a bug, that all go away at once
require('chainsaw').setup()
for key, log in pairs({
  l = { 'variableLog', 'Log: esta variável' }, o = { 'objectLog', 'Log: este objeto inteiro' }, t = { 'typeLog', 'Log: o tipo desta variável' },
  m = { 'messageLog', 'Log: uma mensagem' }, e = { 'emojiLog', 'Log: passou por aqui' }, c = { 'timeLog', 'Log: cronômetro (uma vez começa, outra termina)' },
  s = { 'stacktraceLog', 'Log: quem chamou' }, x = { 'removeLogs', 'Log: tirar todos' },
}) do
  map((key == 'l' or key == 'o' or key == 't' or key == 'x') and { 'n', 'x' } or 'n', '<leader>l' .. key, function() require('chainsaw')[log[1]]() end, log[2])
end
