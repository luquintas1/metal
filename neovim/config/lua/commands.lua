-- Every key and command there is, to look up: the ones of this config, of the plugins and of Neovim.
-- Enter opens the line of the config that makes it, to change it
local M = {}
local config = vim.fs.normalize(vim.fn.stdpath('config'))

-- What Neovim does by itself, and is worth knowing: keys, what they do, page of the :help
local basics = {
  { 'i  a', 'Escrever antes ou depois do cursor', 'i' }, { 'o  O', 'Linha nova embaixo ou em cima', 'o' }, { 'Esc', 'Voltar ao modo normal', 'i_<Esc>' },
  { 'h j k l', 'Esquerda, baixo, cima, direita', 'left-right-motions' }, { 'w  b  e', 'Próxima palavra, anterior, fim dela', 'word-motions' }, { '0  ^  $', 'Começo da linha, primeiro texto, fim', '0' },
  { 'gg  G', 'Começo ou fim do arquivo', 'gg' }, { '{  }', 'Parágrafo anterior ou próximo', '}' }, { '%', 'Ir ao par do parêntese ou chave', '%' },
  { 'f  t', 'Até a próxima letra tal na linha; ; repete', 'f' }, { 'Ctrl-d  Ctrl-u', 'Descer ou subir meia tela', 'CTRL-D' }, { 'Ctrl-o  Ctrl-i', 'Voltar ou avançar por onde passou', 'CTRL-O' },
  { 'zz', 'Pôr esta linha no meio da tela', 'zz' }, { 'd  c  y', 'Apagar, trocar, copiar + movimento (dw, c$, yy)', 'operator' }, { 'ciw  ci"  ci(', 'Trocar a palavra, ou o que está entre aspas ou parênteses', 'text-objects' },
  { 'dd  yy  p  P', 'Recortar linha, copiar linha, colar depois ou antes', 'dd' }, { 'x  r', 'Apagar ou trocar uma letra', 'x' }, { 'u  Ctrl-r', 'Desfazer e refazer', 'undo' }, { '.', 'Repetir a última mudança', '.' },
  { 'v  V  Ctrl-v', 'Selecionar letras, linhas ou um bloco', 'visual-mode' }, { '>  <  =', 'Recuar, voltar ou alinhar', '>' }, { 'gc  gcc', 'Comentar a seleção ou a linha', 'gc' }, { '~  gu  gU', 'Trocar maiúsculas e minúsculas', '~' },
  { '/  ?', 'Buscar para frente ou para trás', '/' }, { ':%s/a/b/gc', 'Trocar a por b no arquivo, perguntando', ':s' }, { 'qa … q  @a', 'Gravar em a e repetir a gravação', 'recording' }, { 'ma  `a', 'Marcar um lugar e voltar a ele', 'mark-motions' },
  { ':w  :q  :wq  :q!', 'Salvar, sair, os dois, sair sem salvar', ':w' }, { ':e arquivo', 'Abrir um arquivo', ':e' }, { ':sp  :vs', 'Dividir a janela embaixo ou ao lado', ':vs' }, { 'Ctrl-w h j k l', 'Ir para outra janela', 'CTRL-W_h' }, { 'Ctrl-w =  o  q', 'Igualar, deixar só esta, fechar', 'CTRL-W_=' },
  { 'gt  gT', 'Próxima aba ou anterior', 'gt' }, { ':checkhealth', 'Ver se está tudo certo com o Neovim', ':checkhealth' }, { ':help assunto', 'O manual', ':help' }, { ':messages', 'Os últimos avisos', ':messages' },
}
-- The ones Neovim already comes with, that describe themselves by the name of a function
local natives = {
  grn = 'Renomear em todo o projeto', gra = 'Ações do código (consertar, importar...)', grr = 'Onde é usado', gri = 'Ir para a implementação', grt = 'Ir para o tipo', grx = 'Rodar o que há nesta linha', gO = 'Partes deste arquivo',
  K = 'Explicação do que está sob o cursor', [']d'] = 'Próximo erro', ['[d'] = 'Erro anterior', [']D'] = 'Último erro', ['[D'] = 'Primeiro erro', ['<C-W>d'] = 'Ver o erro desta linha', gx = 'Abrir o link', gcc = 'Comentar a linha', gc = 'Comentar',
  [']b'] = 'Próximo arquivo aberto', ['[b'] = 'Arquivo aberto anterior', [']q'] = 'Próximo da lista (quickfix)', ['[q'] = 'Anterior da lista (quickfix)', ['[ '] = 'Linha vazia em cima', ['] '] = 'Linha vazia embaixo',
}
local places = {
  terminal = 'Terminal e IA', git = 'Git', session = 'Projeto', mermaid = 'Mermaid', database = 'Banco', debugger = 'Depurador', lsp = 'Código', rust = 'Rust', extras = 'Edição', snippets = 'Edição',
  keymaps = 'Geral', home = 'Início', plugins = 'Plugins', neovide = 'Neovide', media = 'Arquivos', commands = 'Geral',
}
local modes = { n = '', x = 'seleção', v = 'seleção', i = 'escrevendo', t = 'terminal' }

-- Finds the line of the config that has a text
local function index()
  local lines = {}
  for _, path in ipairs(vim.fn.glob(config .. '/lua/*.lua', true, true)) do
    local own, n = vim.fn.fnamemodify(path, ':t') == 'commands.lua', 0
    for line in io.lines(path) do
      n = n + 1
      if not own or line:find('desc = ', 1, true) then -- The tables of this file would answer for everything
        lines[#lines + 1] = { text = line, path = vim.fs.normalize(path), line = n }
      end
    end
  end
  return setmetatable({}, { __index = function(at, text)
    local found = false
    for _, l in ipairs(lines) do
      if l.text:find("'" .. text .. "'", 1, true) or l.text:find('"' .. text .. '"', 1, true) then
        found = { path = l.path, line = l.line }
        break
      end
    end
    rawset(at, text, found)
    return found
  end })
end

local function pretty(lhs)
  local out = lhs:gsub('^ ', 'Espaço '):gsub('^<Space>', 'Espaço '):gsub('<C%-(.-)>', 'Ctrl-%1'):gsub('<S%-(.-)>', 'Shift-%1'):gsub('<M%-(.-)>', 'Alt-%1'):gsub('<lt>', '<')
  return (out:gsub('^Espaço (.+)$', function(rest)
    return 'Espaço ' .. table.concat(vim.fn.split(rest, '\\zs'), ' ')
  end))
end

function M.all()
  local at, out, seen = index(), {}, {}
  local function add(item)
    local key = item.keys .. '\0' .. item.what
    if not seen[key] then
      seen[key] = true
      out[#out + 1] = item
    elseif item.mode ~= '' then
      return
    end
  end
  for _, mode in ipairs({ 'n', 'x', 'i', 't' }) do
    local maps = vim.list_extend(vim.api.nvim_buf_get_keymap(0, mode), vim.api.nvim_get_keymap(mode))
    for _, m in ipairs(maps) do
      if not m.lhs:match('^<Plug>') and not m.lhs:match('^<SNR>') and m.lhs ~= '' then
        local place = m.desc and (at[m.desc] or m.desc:match('^IA: ') and at['IA: ']) or nil
        local own = natives[m.lhs]
        local what = own or m.desc or (type(m.rhs) == 'string' and m.rhs) or ''
        if what ~= '' and not what:match('^:help') and not what:match('^autopairs') and not what:match('^which%-key') and (own or place or m.desc) then
          local name = place and vim.fn.fnamemodify(place.path, ':t:r')
          add({ keys = pretty(m.lhs), raw = m.lhs, mode = modes[mode], what = what, group = place and (places[name] or name) or 'Neovim', place = place, help = not place and m.lhs or nil })
        end
      end
    end
  end
  for _, b in ipairs(basics) do
    add({ keys = b[1], mode = '', what = b[2], group = 'Vim', help = b[3] })
  end
  for _, buffer in ipairs({ false, true }) do
    local list = buffer and vim.api.nvim_buf_get_commands(0, {}) or vim.api.nvim_get_commands({})
    for name, c in pairs(list) do
      if type(name) == 'string' then
        local what = c.desc or c.definition or ''
        what = what:match('^<Lua') and '' or what:gsub('%s+', ' ')
        -- The plugin's own setup, when the config names it
        local place = at[name] or nil
        for _, plugin in ipairs({ { 'Diffview', 'diffview' }, { 'Neogit', 'neogit' }, { 'NvimTree', 'nvim-tree' }, { 'Telescope', 'telescope.builtin' }, { 'Dap', 'dap-view' }, { 'RenderMarkdown', 'render-markdown' }, { 'TSJ', 'treesj' }, { 'Tabout', 'tabout' }, { 'Hlslens', 'hlslens' }, { 'Chainsaw', 'chainsaw' }, { 'Gitsigns', 'gitsigns' }, { 'WhichKey', 'which-key' }, { 'Oil', 'oil' } }) do
          if not place and vim.startswith(name, plugin[1]) then
            place = at[plugin[2]] or nil
          end
        end
        add({ keys = ':' .. name, command = name, mode = '', what = what ~= '' and what or 'Comando', group = 'Comando', place = place, help = ':' .. name })
      end
    end
  end
  local order = { ['Vim'] = 3, ['Neovim'] = 2, ['Comando'] = 4 }
  table.sort(out, function(a, b)
    local x, y = order[a.group] or 1, order[b.group] or 1
    if x ~= y then
      return x < y
    end
    if a.group ~= b.group then
      return a.group < b.group
    end
    return a.keys < b.keys
  end)
  return out
end

local function read_help(item)
  local ok = pcall(vim.cmd.help, item.help)
  if not ok then
    vim.notify('O manual não tem uma página para isto')
  end
end

function M.open()
  local list = M.all()
  local actions, state = require('telescope.actions'), require('telescope.actions.state')
  local show = require('telescope.pickers.entry_display').create({ separator = '  ', items = { { width = 20 }, { width = 14 }, { remaining = true } } })
  require('telescope.pickers').new({}, {
    prompt_title = 'Comandos', results_title = 'Enter muda na config  ·  Ctrl-O usa  ·  Ctrl-T manual',
    layout_strategy = 'horizontal', layout_config = { width = 0.92, height = 0.85, preview_width = 0.42, preview_cutoff = 110 },
    finder = require('telescope.finders').new_table({ results = list, entry_maker = function(item)
      return {
        value = item, ordinal = table.concat({ item.keys, item.what, item.group, item.mode }, ' '), filename = item.place and item.place.path, lnum = item.place and item.place.line,
        display = function()
          return show({ { item.keys, 'TelescopeMatching' }, { item.group, 'Comment' }, item.what .. (item.mode ~= '' and '  (' .. item.mode .. ')' or '') })
        end,
      }
    end }),
    sorter = require('telescope.sorters').get_substr_matcher(), -- The words as they are typed, in any order
    previewer = require('telescope.previewers').new_buffer_previewer({ title = 'Onde está', define_preview = function(self, entry)
      local item, buf, win = entry.value, self.state.bufnr, self.state.winid
      if not item.place then
        vim.wo[win].wrap = true
        vim.api.nvim_buf_set_lines(buf, 0, -1, false, { item.keys, '', item.what, '', 'Vem com o Neovim ou com um plugin, não está na sua config.', 'Ctrl-T abre a página do manual.' })
        return
      end
      vim.api.nvim_buf_set_lines(buf, 0, -1, false, vim.fn.readfile(item.place.path))
      vim.bo[buf].filetype = 'lua'
      vim.wo[win].number, vim.wo[win].cursorline = true, true
      vim.schedule(function()
        if vim.api.nvim_win_is_valid(win) and vim.api.nvim_win_get_buf(win) == buf then
          pcall(vim.api.nvim_win_set_cursor, win, { item.place.line, 0 })
          vim.api.nvim_win_call(win, function() vim.cmd('normal! zz') end)
        end
      end)
    end }),
    attach_mappings = function(prompt, map)
      local function with(run)
        return function()
          local entry = state.get_selected_entry()
          actions.close(prompt)
          if entry then
            run(entry.value)
          end
        end
      end
      actions.select_default:replace(with(function(item)
        if item.place then
          vim.cmd.edit(vim.fn.fnameescape(item.place.path))
          vim.api.nvim_win_set_cursor(0, { item.place.line, 0 })
          vim.cmd('normal! zz')
        else
          read_help(item)
        end
      end))
      map({ 'i', 'n' }, '<C-t>', with(function(item)
        if item.help then
          read_help(item)
        else
          vim.notify('Isto é da sua config: Enter abre onde está')
        end
      end))
      map({ 'i', 'n' }, '<C-o>', with(function(item)
        if item.command then
          vim.api.nvim_feedkeys(':' .. item.command .. ' ', 'n', false)
        elseif item.raw and item.mode == '' then
          vim.api.nvim_feedkeys(vim.keycode((item.raw:gsub('^ ', '<Space>'))), 'm', false)
        else
          vim.notify(item.keys .. ': ' .. item.what)
        end
      end))
      return true
    end,
  }):find()
end

vim.keymap.set('n', '<leader>?', M.open, { desc = 'Todos os comandos' })
vim.keymap.set({ 'n', 'i' }, '<F1>', function()
  vim.cmd.stopinsert()
  M.open()
end, { desc = 'Todos os comandos' })
vim.api.nvim_create_user_command('Comandos', M.open, { desc = 'Todos os atalhos e comandos, para consultar e mudar' })

return M
